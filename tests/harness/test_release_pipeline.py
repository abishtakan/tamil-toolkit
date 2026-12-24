"""Tests for autonomous release pipeline and npm dist-tag utilities."""

import json
import subprocess

import pytest

import tools.release_pipeline as pipeline
from tools.release_pipeline import (
    check_git_branch,
    check_git_clean,
    check_gh_authenticated,
)
from tools.release_policy import parse_version, update_changelog
from tools.release_npm_tags import get_current_dist_tags


def test_parse_version_valid_and_invalid():
    # Valid alpha version
    parsed = parse_version("0.1.0-alpha.6")
    assert parsed["version"] == "0.1.0-alpha.6"
    assert parsed["base"] == "0.1.0"
    assert parsed["stage"] == "alpha"
    assert parsed["number"] == "6"
    assert parsed["python_version"] == "0.1.0a6"
    assert parsed["npm_tag"] == "alpha"
    assert parsed["record_name"] == "alpha-6"

    # Valid stable version
    stable = parse_version("1.0.0")
    assert stable["channel"] == "stable"
    assert stable["python_version"] == "1.0.0"
    assert stable["npm_tag"] == "latest"

    # Invalid version
    with pytest.raises(ValueError, match="Unsupported release version"):
        parse_version("invalid-version")


def test_check_git_branch_validation(monkeypatch):
    monkeypatch.setattr(
        "tools.release_pipeline.run_command",
        lambda *args, **kwargs: "feature-branch\n",
    )
    with pytest.raises(RuntimeError, match="not release branch 'master'"):
        check_git_branch("master")


def test_check_git_clean_rejection(monkeypatch):
    monkeypatch.setattr(
        "tools.release_pipeline.run_command",
        lambda *args, **kwargs: " M some_file.py\n?? untracked.txt\n",
    )
    with pytest.raises(RuntimeError, match="Git working tree is dirty"):
        check_git_clean()


def test_get_current_dist_tags_works_offline(monkeypatch):
    import tools.release_npm_tags as npm_tags

    monkeypatch.setattr(npm_tags.shutil, "which", lambda _name: "npm")
    monkeypatch.setattr(
        npm_tags.subprocess,
        "check_output",
        lambda *args, **kwargs: '{"alpha": "0.1.0-alpha.9", "latest": "0.4.0"}',
    )
    assert npm_tags.get_current_dist_tags() == {"alpha": "0.1.0-alpha.9", "latest": "0.4.0"}


SHA = "a" * 40
BUMP = "b" * 40


class FakeRepo:
    """Every git/gh call and registry lookup of the pipeline, with no external effect."""

    def __init__(self, monkeypatch, tmp_path, *, published=(), fail_workflow=None,
                 dirty_after_tests=False, prepared=("Cargo.toml", "CHANGELOG.md"), list_error=False):
        self.calls = []
        self.head = SHA
        self.published = set(published)
        self.fail_workflow = fail_workflow
        self.dirty_after_tests = dirty_after_tests
        self.prepared = prepared
        self.list_error = list_error
        self.is_prepared = False
        self.committed = False
        self.tested = False
        self.run_ids = {}
        self.last_run = 100
        self.record = tmp_path / "record.md"
        monkeypatch.setattr(pipeline, "run_command", self.run)
        monkeypatch.setattr(pipeline, "check", lambda root: None)
        monkeypatch.setattr(pipeline, "load", lambda root: {"version": "0.4.0", "public_crates": ["tamil-core"]})
        monkeypatch.setattr(pipeline, "prepare", self.prepare)
        monkeypatch.setattr(pipeline, "release_record", self.release_record)
        monkeypatch.setattr(pipeline, "is_published", self.is_published, raising=False)
        monkeypatch.setattr(pipeline, "run_pre_release_tests", self.run_tests)
        monkeypatch.setattr(pipeline.time, "sleep", lambda _seconds: None)
        monkeypatch.setattr(pipeline.shutil, "which", lambda name: name)

    def run_tests(self, root):
        self.tested = True

    def prepare(self, *args, **kwargs):
        self.is_prepared = True

    def release_record(self, **kwargs):
        self.record.write_text("record\n", encoding="utf-8")
        return self.record

    def is_published(self, registry, package, version=None, root=None):
        return registry in self.published

    def run(self, *args, cwd=None, capture=False, check=True):
        args = [str(arg) for arg in args]
        self.calls.append(args)
        if args[:2] == ["git", "branch"]:
            return "master\n"
        if args[:2] == ["git", "status"]:
            if self.dirty_after_tests and self.tested:
                return " M stray.py\n"
            if self.is_prepared and not self.committed:
                return "".join(f" M {name}\0" for name in self.prepared)
            if "--" in args:
                return " M record.md\n"
            return ""
        if args[:2] == ["git", "rev-parse"]:
            if any("refs/tags/" in arg for arg in args):
                return ""
            return self.head + "\n"
        if args[:2] == ["git", "commit"]:
            self.committed = True
            self.head = BUMP
        if args[:2] == ["git", "show"]:
            return '[workspace.package]\nversion = "0.4.0"\n'
        if args[:3] == ["gh", "run", "list"]:
            if self.list_error:
                raise subprocess.CalledProcessError(1, args)
            workflow = args[3].split("=")[1]
            run_id = self.run_ids.get(workflow, 5)
            return json.dumps([{"databaseId": run_id, "headSha": self.head}])
        if args[:3] == ["gh", "workflow", "run"]:
            self.last_run += 1
            self.run_ids[args[3]] = self.last_run
        if args[:3] == ["gh", "run", "watch"]:
            workflow = next(name for name, run_id in self.run_ids.items() if str(run_id) == args[3])
            if workflow == self.fail_workflow:
                raise subprocess.CalledProcessError(1, args)
            registry = {"publish-crate.yml": "crates.io", "publish-npm.yml": "npm",
                        "publish-pypi.yml": "pypi"}.get(workflow)
            if registry:
                self.published.add(registry)
        if args[:2] == ["gh", "api"]:
            return json.dumps({"name": "Alpha distribution artifacts", "status": "completed",
                               "conclusion": "success", "head_sha": SHA})
        return ""

    def matching(self, *prefix):
        return [call for call in self.calls if call[: len(prefix)] == list(prefix)]

    def dispatched(self):
        return [call[3] for call in self.matching("gh", "workflow", "run")]


def test_dry_run_never_commits_or_pushes(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path)
    pipeline.release("0.5.0", dry_run=True)
    for verb in ("add", "commit", "push", "tag"):
        assert not fake.matching("git", verb)
    assert not fake.is_prepared
    assert fake.dispatched() == ["alpha-artifacts.yml"]
    assert f"source_ref={SHA}" in fake.matching("gh", "workflow", "run")[0]


def test_release_publishes_all_and_tags_the_published_source(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path)
    pipeline.release("0.5.0")
    assert fake.matching("git", "add") == [["git", "add", "--", "Cargo.toml", "CHANGELOG.md"],
                                           ["git", "add", "--", str(fake.record)]]
    assert fake.dispatched() == ["alpha-artifacts.yml", "publish-crate.yml",
                                 "publish-npm.yml", "publish-pypi.yml"]
    assert fake.matching("git", "tag")[0][:5] == ["git", "tag", "-a", "v0.5.0", BUMP]
    assert ["git", "push", "origin", "v0.5.0"] in fake.calls
    assert not any("--tags" in call for call in fake.calls)


@pytest.mark.parametrize("workflow", ["publish-crate.yml", "publish-npm.yml", "publish-pypi.yml"])
def test_failed_publish_leaves_no_record_or_tag(monkeypatch, tmp_path, workflow):
    fake = FakeRepo(monkeypatch, tmp_path, fail_workflow=workflow)
    with pytest.raises(RuntimeError, match=f"release-resume [0-9]+ {BUMP}"):
        pipeline.release("0.5.0")
    assert not fake.record.exists()
    assert not fake.matching("git", "tag")


def test_green_workflow_without_registry_confirmation_is_a_failure(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path)
    monkeypatch.setattr(pipeline, "is_published", lambda *args, **kwargs: False, raising=False)
    with pytest.raises(RuntimeError, match="not visible"):
        pipeline.release("0.5.0")
    assert not fake.matching("git", "tag")


def test_environment_approval_is_left_to_the_reviewer(monkeypatch, tmp_path, capsys):
    fake = FakeRepo(monkeypatch, tmp_path)
    pipeline.release("0.5.0")
    assert not any("pending_deployments" in " ".join(call) for call in fake.calls)
    assert "approval" in capsys.readouterr().out


def test_release_output_is_printable_on_a_cp1252_console(monkeypatch, tmp_path, capsys):
    FakeRepo(monkeypatch, tmp_path)
    pipeline.release("0.5.0")
    capsys.readouterr().out.encode("cp1252")


def test_release_refuses_the_current_version(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path)
    with pytest.raises(RuntimeError, match="already 0.4.0"):
        pipeline.release("0.4.0")
    assert not fake.is_prepared and not fake.tested


def test_release_stops_when_the_tree_changes_during_tests(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path, dirty_after_tests=True)
    with pytest.raises(RuntimeError, match="dirty"):
        pipeline.release("0.5.0")
    assert not fake.is_prepared


def test_release_refuses_to_stage_files_prepare_does_not_own(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path, prepared=("Cargo.toml", "tools/stray.py"))
    with pytest.raises(RuntimeError, match="tools/stray.py"):
        pipeline.release("0.5.0")
    assert not fake.matching("git", "commit")


def test_resume_publishes_only_missing_registries_without_bumping(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path, published={"crates.io"})
    pipeline.resume("77", SHA)
    assert not fake.is_prepared
    assert fake.dispatched() == ["publish-npm.yml", "publish-pypi.yml"]
    assert all(f"source_sha={SHA}" in call for call in fake.matching("gh", "workflow", "run"))
    assert fake.matching("git", "tag")[0][:5] == ["git", "tag", "-a", "v0.4.0", SHA]


def test_dispatch_aborts_when_existing_runs_cannot_be_listed(monkeypatch, tmp_path):
    fake = FakeRepo(monkeypatch, tmp_path, list_error=True)
    with pytest.raises(subprocess.CalledProcessError):
        pipeline.dispatch_and_watch("publish-npm.yml", {}, "npm")
    assert not fake.dispatched()


def test_release_gate_requires_dart(monkeypatch):
    monkeypatch.setattr(pipeline, "run_command", lambda *args, **kwargs: "")
    monkeypatch.setattr(pipeline.shutil, "which", lambda _name: None)
    with pytest.raises(RuntimeError, match="dart"):
        pipeline.run_pre_release_tests()


def test_release_test_task_requires_dart(monkeypatch):
    from tools import tasks

    monkeypatch.setattr(tasks.shutil, "which", lambda _name: None)
    monkeypatch.setattr(tasks, "pre_stop", lambda **kwargs: pytest.fail("gate ran without dart"))
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: pytest.fail("ran without dart"))
    with pytest.raises(RuntimeError, match="dart"):
        tasks.release_test()


def test_preparing_the_same_version_twice_adds_one_changelog_heading():
    text = "# C\n\n## Unreleased\n\n- new\n\n## 0.4.0\n\n- old\n"
    once = update_changelog(text, "0.5.0", "0.5.0", today="D", force=True)
    assert update_changelog(once, "0.5.0", "0.5.0", today="E", force=True) == once
