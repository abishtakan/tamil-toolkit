"""Supply-chain invariants for .github/workflows."""
import json
import re
import subprocess
import sys
import textwrap
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = {p.name: p.read_text(encoding="utf-8") for p in sorted((ROOT / ".github/workflows").glob("*.yml"))}
RELEASE = [name for name in WORKFLOWS if name != "ci.yml"]


def jobs(text):
    body = text.split("\njobs:\n", 1)[1]
    parts = re.split(r"(?m)^  ([A-Za-z0-9_-]+):\n", body)
    return dict(zip(parts[1::2], parts[2::2]))


def steps_using(text, action):
    return [step for step in re.split(r"(?m)^      - ", text) if f"uses: {action}@" in step]


@pytest.mark.parametrize("name", WORKFLOWS)
def test_actions_are_pinned_to_commits(name):
    for line in re.findall(r"(?m)^\s*(?:- )?uses:\s*(.+)$", WORKFLOWS[name]):
        assert re.fullmatch(r"[\w./-]+@[0-9a-f]{40} # \S.*", line), line


@pytest.mark.parametrize("name", WORKFLOWS)
def test_jobs_are_bounded_and_checkouts_drop_credentials(name):
    for job, body in jobs(WORKFLOWS[name]).items():
        assert re.search(r"(?m)^    timeout-minutes: \d+$", body), job
    for step in steps_using(WORKFLOWS[name], "actions/checkout"):
        assert "persist-credentials: false" in step


@pytest.mark.parametrize("name", RELEASE)
def test_release_builds_do_not_restore_shared_caches(name):
    text = WORKFLOWS[name]
    assert "rust-cache@" not in text
    assert not re.search(r"(?m)^\s+cache:", text)
    for step in steps_using(text, "astral-sh/setup-uv"):
        assert "enable-cache: false" in step


def test_only_the_lexicon_release_job_can_write_contents():
    for name, text in WORKFLOWS.items():
        writers = [job for job, body in jobs(text).items() if "contents: write" in body]
        assert writers == (["release"] if name == "publish-lexicon-packs.yml" else [])
        assert "contents: write" not in text.split("\njobs:\n", 1)[0]


def test_alpha_artifacts_refuses_unmerged_source_before_checking_it_out():
    source = jobs(WORKFLOWS["alpha-artifacts.yml"])["source"]
    assert "require_merged" in source
    assert "[0-9a-f]{40}" in source
    assert source.index("require_merged") < source.index("ref: ${{ inputs.source_ref }}")


def test_ci_runs_every_runtime_and_front_end():
    ci = WORKFLOWS["ci.yml"]
    for command in ("just test-harness", "just test-parity", "just test-dart", "toolchain: 1.85.0",
                    "tamil-toolkit-playground", "tamil-browser-extension", "tamil-word-addin"):
        assert command in ci, command


@pytest.mark.parametrize("job, prepare, first_use", [
    ("harness", "just bootstrap", "just test-harness"),
    ("parity", "just bootstrap", "just test-parity"),
    ("dart", "just sync-release-files", "just test-dart"),
    ("integrations", "just bootstrap", "pnpm --filter"),
    ("playground", "just bootstrap", "just lexicon-build"),
])
def test_ci_jobs_create_gitignored_inputs_before_using_them(job, prepare, first_use):
    """Without them a clean checkout has no native module or licence texts, and builds without its dictionary."""
    steps = jobs(WORKFLOWS["ci.yml"])[job]
    assert steps.index(f"- run: {prepare}\n") < steps.index(first_use)
    if prepare == "just sync-release-files":
        assert steps.index("maturin develop") < steps.index(prepare)


@pytest.mark.parametrize("name", ["ci.yml", "alpha-artifacts.yml"])
def test_msrv_check_is_not_overridden_by_the_toolchain_file(name):
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    msrv = cargo["workspace"]["package"]["rust-version"]
    assert f"cargo +{msrv}.0 check --locked -p tamil-toolkit --lib" in WORKFLOWS[name]


def test_lexicon_dump_is_verified_before_extraction():
    text = WORKFLOWS["publish-lexicon-packs.yml"]
    assert text.index("sha256sum --check --strict") < text.index("tools/lexicon_tawiktionary_bulk.py")
    assert "dump_sha256" in text
    assert "cf r2" not in text


def test_published_manifest_names_the_flat_release_assets(tmp_path):
    script = re.search(r"# flat-manifest\n\s*python - <<'PY'\n(.*?)\n\s*PY\n",
                       WORKFLOWS["publish-lexicon-packs.yml"], re.S)
    assert script, "flat manifest step is missing"
    packs = tmp_path / "dist/lexicon-packs"
    assets = tmp_path / "dist/release-assets"
    packs.mkdir(parents=True)
    assets.mkdir()
    entries = [{"file": "open/core.tlpack"}, {"file": "local/local_core.tlpack"}]
    for entry in entries:
        (assets / Path(entry["file"]).name).write_bytes(b"x")
    (packs / "MANIFEST.json").write_text(json.dumps({"pack_count": 2, "packs": entries}), encoding="utf-8")
    subprocess.run([sys.executable, "-c", textwrap.dedent(script[1])], cwd=tmp_path, check=True)
    published = json.loads((assets / "MANIFEST.json").read_text(encoding="utf-8"))
    assert [p["file"] for p in published["packs"]] == ["core.tlpack", "local_core.tlpack"]
    assert all((assets / p["file"]).is_file() for p in published["packs"])
    # The tarballs keep their directory layout, so their manifest must stay unchanged.
    assert json.loads((packs / "MANIFEST.json").read_text(encoding="utf-8"))["packs"] == entries


def test_repository_security_files_exist_without_personal_addresses():
    policy = (ROOT / "SECURITY.md").read_text(encoding="utf-8")
    assert "security/advisories/new" in policy
    assert not re.search(r"[\w.+-]+@[\w-]+\.\w+", policy)
    assert "@abishtakan" in (ROOT / ".github/CODEOWNERS").read_text(encoding="utf-8")
    updates = (ROOT / ".github/dependabot.yml").read_text(encoding="utf-8")
    for ecosystem in ("github-actions", "cargo", "npm", "uv", "pub"):
        assert f"package-ecosystem: {ecosystem}\n" in updates


def test_ci_triggers_are_lean_and_skip_docs_only_changes():
    ci = WORKFLOWS["ci.yml"]
    header = ci.split("\npermissions:\n", 1)[0]
    push_block = re.search(r"(?ms)^  push:\n(.*?)(?=^  \w+:|\Z)", header)
    pr_block = re.search(r"(?ms)^  pull_request:\n(.*?)(?=^  \w+:|\Z)", header)
    assert push_block and pr_block
    for block in (push_block[1], pr_block[1]):
        assert "    branches: [master]\n" in block
        assert "    paths-ignore:\n" in block
        assert "      - 'docs/**'\n" in block
    ci_jobs = jobs(ci)
    assert "changes" in ci_jobs
    for name in ("core", "msrv", "harness", "parity", "dart", "integrations", "playground"):
        body = ci_jobs[name]
        assert "    needs: changes\n" in body, name
        assert f"    if: needs.changes.outputs.{name} == 'true'\n" in body, name


def test_dependabot_schedule_and_limits_are_lean():
    text = (ROOT / ".github/dependabot.yml").read_text(encoding="utf-8")
    assert "interval: weekly" not in text
    entries = re.split(r"(?m)^  - package-ecosystem: ", text)[1:]
    assert len(entries) == 6
    for entry in entries:
        assert "      interval: monthly\n" in entry, entry
        assert "    open-pull-requests-limit: 1\n" in entry, entry
        assert '        update-types: ["version-update:semver-major"]\n' in entry, entry
        if entry.startswith("cargo\n"):
            assert '      - dependency-name: "unicode-segmentation"\n' in entry, entry
