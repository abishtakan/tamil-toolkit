"""Autonomous release pipeline orchestrating testing, version bumping, remote matrix builds, and publishing."""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPOSITORY = "abishtakan/tamil-toolkit"

# Import release policy primitives
sys.path.insert(0, str(ROOT / "tools"))
from release_policy import check, is_published, load, parse_version, prepare, release_record

PACKAGE = "tamil-toolkit"
# Everything release_policy.prepare (including release_files.sync) may rewrite.
PREPARED_PATHS = (
    "release-policy.toml", "Cargo.toml", "Cargo.lock", "CHANGELOG.md", "README.md",
    "THIRD_PARTY_NOTICES.md", "crates/", "bindings/", "docs/releases/",
)

cargo_bin = Path.home() / ".cargo" / "bin"
if cargo_bin.exists() and str(cargo_bin) not in os.environ.get("PATH", "").split(os.pathsep):
    os.environ["PATH"] = f"{cargo_bin}{os.pathsep}{os.environ.get('PATH', '')}"


def run_command(*args, cwd=ROOT, capture=False, check=True):
    executable = shutil.which(str(args[0]))
    if executable is None:
        # Check ~/.cargo/bin on Windows
        cargo_bin = Path.home() / ".cargo" / "bin" / (f"{args[0]}.exe" if sys.platform == "win32" else str(args[0]))
        if cargo_bin.exists():
            executable = str(cargo_bin)
    if executable is None:
        raise RuntimeError(f"Missing required tool: {args[0]}")
    cmd = [executable, *map(str, args[1:])]
    result = subprocess.run(cmd, cwd=cwd, capture_output=capture, text=True, check=check, encoding="utf-8")
    return result.stdout if capture else ""


def check_git_clean(root=ROOT):
    """Verifies that the git working tree has no uncommitted or untracked changes."""
    status = run_command("git", "status", "--porcelain", cwd=root, capture=True).strip()
    if status:
        lines = status.splitlines()
        raise RuntimeError(f"Git working tree is dirty ({len(lines)} uncommitted file(s)):\n" + "\n".join(lines[:10]))


def check_git_branch(expected="master", root=ROOT):
    """Verifies that the current git branch matches the expected release branch."""
    branch = run_command("git", "branch", "--show-current", cwd=root, capture=True).strip()
    if branch != expected:
        raise RuntimeError(f"Current git branch '{branch}' is not release branch '{expected}'")


def check_git_remote_synced(branch="master", remote="origin", root=ROOT):
    """Verifies that the local branch is synchronized with the remote branch."""
    run_command("git", "fetch", remote, branch, cwd=root)
    local_sha = run_command("git", "rev-parse", branch, cwd=root, capture=True).strip()
    remote_sha = run_command("git", "rev-parse", f"{remote}/{branch}", cwd=root, capture=True).strip()
    if local_sha != remote_sha:
        raise RuntimeError(
            f"Local branch '{branch}' ({local_sha[:10]}) differs from '{remote}/{branch}' ({remote_sha[:10]})"
        )


def check_gh_authenticated():
    """Verifies that GitHub CLI (gh) is installed and authenticated."""
    if shutil.which("gh") is None:
        raise RuntimeError("GitHub CLI ('gh') is required for autonomous release orchestration. Please install gh.")
    try:
        run_command("gh", "auth", "status", capture=True)
    except subprocess.CalledProcessError as e:
        raise RuntimeError(f"GitHub CLI is not authenticated: {e}") from e


def head_commit(root=ROOT) -> str:
    return run_command("git", "rev-parse", "HEAD", cwd=root, capture=True).strip()


def run_pre_release_tests(root=ROOT):
    """Executes the complete test matrix across all runtimes prior to release."""
    if not shutil.which("dart"):
        raise RuntimeError("The release gate requires 'dart' on PATH for the Dart binding tests")
    print("=== Executing Pre-Release Test Gate ===", flush=True)
    tasks_script = root / "tools" / "tasks.py"
    # 1. agent-pre-stop-gate (checks unicode, release policy, formatting, clippy, unit tests, golden parity)
    run_command(sys.executable, str(tasks_script), "agent-pre-stop-gate", cwd=root)
    # 2. test-dart
    run_command(sys.executable, str(tasks_script), "test-dart", cwd=root)
    # 3. release-check (smoke tests on actual repackaged archives)
    release_script = root / "tools" / "release.py"
    run_command(sys.executable, str(release_script), "all", "--lexicon-profile", "default", cwd=root)
    print("=== Pre-Release Test Gate Passed ===", flush=True)


def bump_version_and_push(version: str, root=ROOT) -> str:
    """Bumps versions in a clean tree, commits only those files, and pushes."""
    print(f"=== Bumping Version to {version} ===", flush=True)
    prepare(version, root=root, lockfile=True, changelog=True)
    status = run_command("git", "status", "--porcelain", "-z", "--no-renames", "--untracked-files=all",
                         cwd=root, capture=True)
    changed = [entry[3:] for entry in status.split("\0") if entry]
    unexpected = [path for path in changed if not path.startswith(PREPARED_PATHS)]
    if unexpected:
        raise RuntimeError("Files changed that version preparation does not own: " + ", ".join(unexpected))
    run_command("git", "add", "--", *changed, cwd=root)
    commit_msg = f"release: {version}"
    run_command("git", "commit", "-m", commit_msg, cwd=root)
    run_command("git", "push", "origin", "master", cwd=root)
    head_sha = head_commit(root)
    print(f"Committed and pushed version bump: {head_sha} ({commit_msg})", flush=True)
    return head_sha


def latest_run_id(workflow_file: str) -> int:
    """Newest existing run of a workflow. Listing errors propagate: guessing could reuse an old run."""
    raw = run_command("gh", "run", "list", f"--workflow={workflow_file}", "--branch=master", "--limit=1",
                      "--json", "databaseId", capture=True)
    runs = json.loads(raw)
    return int(runs[0]["databaseId"]) if runs else 0


def wait_for_new_run(workflow_file: str, previous_id: int, head_sha: str | None = None) -> int:
    print(f"Waiting for {workflow_file} run to register on GitHub...", flush=True)
    for _ in range(12):
        time.sleep(5)
        raw = run_command("gh", "run", "list", f"--workflow={workflow_file}", "--branch=master", "--limit=5",
                          "--json", "databaseId,headSha", capture=True)
        for entry in json.loads(raw):
            if int(entry["databaseId"]) > previous_id and (head_sha is None or entry.get("headSha") == head_sha):
                return int(entry["databaseId"])
    raise RuntimeError(f"Could not locate the new {workflow_file} run on GitHub Actions.")


def run_url(run_id) -> str:
    return f"https://github.com/{REPOSITORY}/actions/runs/{run_id}"


def watch_run(run_id: int, label: str) -> int:
    print(f"{label} run {run_id}: {run_url(run_id)}", flush=True)
    print("If it waits for environment approval, a required reviewer must approve it at that URL.", flush=True)
    try:
        run_command("gh", "run", "watch", str(run_id), "--exit-status")
    except subprocess.CalledProcessError as e:
        raise RuntimeError(f"{label} workflow run {run_id} failed: {run_url(run_id)}") from e
    print(f"{label} workflow run {run_id} succeeded!", flush=True)
    return run_id


def dispatch_artifact_matrix(source_sha: str) -> int:
    """Triggers alpha-artifacts.yml for one pushed commit and watches it until success."""
    print(f"=== Dispatching Artifact Matrix Workflow for commit {source_sha[:10]} ===", flush=True)
    previous = latest_run_id("alpha-artifacts.yml")
    run_command("gh", "workflow", "run", "alpha-artifacts.yml", "-f", f"source_ref={source_sha}")
    run_id = wait_for_new_run("alpha-artifacts.yml", previous, head_sha=source_sha)
    return watch_run(run_id, "Artifact matrix")


def dispatch_and_watch(workflow_file: str, inputs: dict, label: str) -> int:
    """Dispatches a publisher workflow and watches it until success."""
    print(f"\n=== Dispatching {label} ({workflow_file}) ===", flush=True)
    previous = latest_run_id(workflow_file)
    args = ["gh", "workflow", "run", workflow_file]
    for k, v in inputs.items():
        args.extend(["-f", f"{k}={v}"])
    dispatch_out = run_command(*args, capture=True)
    match = re.search(r"/actions/runs/(\d+)", dispatch_out or "")
    run_id = int(match.group(1)) if match else wait_for_new_run(workflow_file, previous)
    return watch_run(run_id, label)


def unpublished_registries(version: str, root=ROOT) -> list[str]:
    missing = []
    if not all(is_published("crates.io", name, version, root) for name in load(root)["public_crates"]):
        missing.append("crates.io")
    missing += [registry for registry in ("npm", "pypi") if not is_published(registry, PACKAGE, version, root)]
    return missing


def confirm_published(version: str, root=ROOT):
    """A green workflow is not proof of upload; wait for every registry to serve the version."""
    missing = ["crates.io", "npm", "pypi"]
    for _ in range(12):
        try:
            missing = unpublished_registries(version, root)
        except OSError as error:
            print(f"Registry query failed, retrying: {error}", flush=True)
        if not missing:
            return
        time.sleep(5)
    raise RuntimeError(f"Version {version} is not visible on: {', '.join(missing)}")


def dispatch_publish_workflows(artifact_run_id: int, source_sha: str, registries: list[str]) -> None:
    """Runs the publisher of each listed registry, stopping at the first failure."""
    common = {"artifact_run_id": str(artifact_run_id), "source_sha": source_sha, "confirm_publish": "publish"}
    publishers = {
        "crates.io": ("publish-crate.yml", {**common, "package": "all"}, "Publish Crates to crates.io"),
        "npm": ("publish-npm.yml", common, "Publish npm package to npmjs.com"),
        "pypi": ("publish-pypi.yml", common, "Publish Python package to PyPI"),
    }
    for registry in registries:
        dispatch_and_watch(*publishers[registry])


def finalize_release(artifact_run_id: int, version: str, source_sha: str, root=ROOT):
    """Commits the release record, tags the published source commit, and pushes both."""
    print(f"=== Finalizing Release Record for {version} ===", flush=True)
    record_path = root / f"docs/releases/{parse_version(version)['record_name']}.md"
    original = record_path.read_bytes() if record_path.exists() else None
    target_record = release_record(run_id=str(artifact_run_id), root=root)
    if "`pending`" in target_record.read_text(encoding="utf-8"):
        if original is None:
            target_record.unlink()
        else:
            target_record.write_bytes(original)
        raise RuntimeError("Release record has unresolved 'pending' values; registry or GitHub queries failed")
    if run_command("git", "status", "--porcelain", "--", str(target_record), cwd=root, capture=True).strip():
        run_command("git", "add", "--", str(target_record), cwd=root)
        run_command("git", "commit", "-m", f"docs: record release {version}", cwd=root)
    git_tag = f"v{version}"
    tagged = run_command("git", "rev-parse", "-q", "--verify", f"refs/tags/{git_tag}^{{commit}}",
                         cwd=root, capture=True, check=False).strip()
    if tagged and tagged != source_sha:
        raise RuntimeError(f"Tag {git_tag} already points at {tagged}, not the published source {source_sha}")
    if not tagged:
        run_command("git", "tag", "-a", git_tag, source_sha, "-m", f"Release {version}", cwd=root)
    run_command("git", "push", "origin", "master", cwd=root)
    run_command("git", "push", "origin", git_tag, cwd=root)
    print(f"Release {version} finalized, tagged as {git_tag} at {source_sha}, and pushed.", flush=True)


def publish_and_finalize(artifact_run_id: int, source_sha: str, version: str, root=ROOT):
    """Publishes whatever is missing, confirms all registries, then records and tags."""
    try:
        dispatch_publish_workflows(artifact_run_id, source_sha, unpublished_registries(version, root))
        confirm_published(version, root)
        finalize_release(artifact_run_id, version, source_sha, root)
    except Exception as error:
        raise RuntimeError(
            f"{error}\nRelease {version} is incomplete. After fixing the cause, run: "
            f"just release-resume {artifact_run_id} {source_sha}"
        ) from error
    print(f"\nSuccessfully published and recorded release {version}!", flush=True)


def preflight(root=ROOT):
    check_gh_authenticated()
    check_git_clean(root)
    check_git_branch("master", root)
    check_git_remote_synced("master", "origin", root)
    check(root)


def release(version: str, dry_run=False, skip_tests=False, root=ROOT):
    """Executes the release pipeline. A dry run never commits, tags, pushes, or publishes."""
    parsed = parse_version(version)
    print(f"Initiating autonomous release for: {parsed['label']} ({version})", flush=True)

    # 1. Pre-flight checks
    preflight(root)
    if not dry_run and load(root)["version"] == version:
        raise RuntimeError(
            f"Cargo.toml is already {version}; use 'just release-resume <artifact_run_id> <source_sha>'"
        )

    # 2. Pre-release tests, on a tree and HEAD that must not move underneath them
    tested_sha = head_commit(root)
    if not skip_tests:
        run_pre_release_tests(root)
        check_git_clean(root)
        if head_commit(root) != tested_sha:
            raise RuntimeError(f"HEAD moved away from the tested commit {tested_sha}")
    else:
        check_git_clean(root)

    if dry_run:
        run_id = dispatch_artifact_matrix(tested_sha)
        print(f"\n[DRY-RUN COMPLETE] Artifact run {run_id} verified the current commit {tested_sha}.", flush=True)
        print(f"Review artifacts at: {run_url(run_id)}", flush=True)
        print("Nothing was bumped, committed, pushed, or published.", flush=True)
        return

    # 3. Version bump and push
    source_sha = bump_version_and_push(version, root)

    # 4. Build artifacts for exactly that commit
    artifact_run_id = dispatch_artifact_matrix(source_sha)

    # 5. Publish, confirm, record, and tag
    publish_and_finalize(artifact_run_id, source_sha, version, root)


def resume(artifact_run_id: str, source_sha: str, root=ROOT):
    """Completes a partial release from its reviewed artifact run without bumping versions."""
    if not re.fullmatch(r"[0-9]+", str(artifact_run_id)):
        raise RuntimeError("The artifact run ID must be numeric")
    if not re.fullmatch(r"[0-9a-f]{40}", source_sha):
        raise RuntimeError("Supply the full 40-character source SHA")
    preflight(root)
    run_command("git", "merge-base", "--is-ancestor", source_sha, "HEAD", cwd=root)
    manifest = run_command("git", "show", f"{source_sha}:Cargo.toml", cwd=root, capture=True)
    version = tomllib.loads(manifest)["workspace"]["package"]["version"]
    if version != load(root)["version"]:
        raise RuntimeError(f"Source commit is version {version}, but the checkout is {load(root)['version']}")
    info = json.loads(run_command("gh", "api", f"repos/{REPOSITORY}/actions/runs/{artifact_run_id}", capture=True))
    expected = ("Alpha distribution artifacts", "success", source_sha)
    if (info.get("name"), info.get("conclusion"), info.get("head_sha")) != expected:
        raise RuntimeError(f"Run {artifact_run_id} is not a successful artifact run of {source_sha}")
    publish_and_finalize(int(artifact_run_id), source_sha, version, root)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="subcommand", required=True)

    rel_parser = subparsers.add_parser("release", help="Execute autonomous release")
    rel_parser.add_argument("version", help="Semantic version to release (e.g. 0.1.0-alpha.6)")
    rel_parser.add_argument("--dry-run", action="store_true",
                            help="Verify an artifact build of the pushed HEAD; no bump, commit, push, or publish")
    rel_parser.add_argument("--skip-tests", action="store_true", help="Skip pre-release test execution")

    resume_parser = subparsers.add_parser("resume", help="Finish a partial release without bumping")
    resume_parser.add_argument("artifact_run_id", help="Successful alpha-artifacts.yml run ID")
    resume_parser.add_argument("source_sha", help="Full SHA that run built")

    check_parser = subparsers.add_parser("check-preflight", help="Verify pre-flight readiness for release")

    args = parser.parse_args()
    if args.subcommand == "release":
        release(args.version, dry_run=args.dry_run, skip_tests=args.skip_tests)
    elif args.subcommand == "resume":
        resume(args.artifact_run_id, args.source_sha)
    elif args.subcommand == "check-preflight":
        check_gh_authenticated()
        check_git_clean(ROOT)
        check_git_branch("master", ROOT)
        check(ROOT)
        print("Release pre-flight checks passed.")


if __name__ == "__main__":
    main()
