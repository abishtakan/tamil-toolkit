import json
import subprocess
import sys

import pytest

from tools.agent_hook import ROOT, role_violation


@pytest.mark.parametrize("role,path,allowed", [
    ("rust-core-dev", "crates/tamil-core/src/lib.rs", True),
    ("rust-core-dev", "tests/golden/core_graphemes.jsonl", False),
    ("rust-core-dev", "crates/../../outside.rs", False),
    ("linguist-spec", "lexicon/core.toml", True),
    ("linguist-spec", "crates/tamil-core/src/lib.rs", False),
    ("bindings-sync", "bindings/js-wasm/src/api.ts", True),
    ("bindings-sync", "tests/golden/core_graphemes.jsonl", False),
])
def test_role_write_boundaries(role, path, allowed):
    event = {"agent_type": role, "tool_name": "Edit", "tool_input": {"file_path": path}}
    assert (role_violation(event) is None) == allowed


@pytest.mark.parametrize("command,allowed", [
    ("just test-rust", True),
    ("just test-rust; echo bypass", False),
    ("python -c 'write()'", False),
    ("just test-rust\njust sync-bindings", False),
])
def test_shell_write_bypass_is_rejected(command, allowed):
    event = {"agent_type": "rust-core-dev", "tool_name": "Bash", "tool_input": {"command": command}}
    assert (role_violation(event) is None) == allowed


def test_pre_tool_uses_claude_deny_contract():
    event = {"agent_type": "rust-core-dev", "tool_name": "Write", "tool_input": {"file_path": "tests/golden/x.jsonl"}}
    result = subprocess.run([sys.executable, str(ROOT / "tools/agent_hook.py"), "pre-tool"], input=json.dumps(event), capture_output=True, text=True, check=True)
    output = json.loads(result.stdout)["hookSpecificOutput"]
    assert output["hookEventName"] == "PreToolUse"
    assert output["permissionDecision"] == "deny"


def test_stop_failure_maps_to_blocking_exit(monkeypatch, capsys):
    import tools.agent_hook as hook
    monkeypatch.setattr(sys, "argv", ["agent_hook.py", "stop"])
    import io
    monkeypatch.setattr(sys, "stdin", io.StringIO('{"stop_hook_active": true}'))
    monkeypatch.setattr(hook, "run_gate", lambda *args, **kwargs: (1, "failed gate"))
    assert hook.main() == 2
    assert "failed gate" in capsys.readouterr().err


def run_hook(monkeypatch, mode):
    import io

    import tools.agent_hook as hook
    monkeypatch.setattr(sys, "argv", ["agent_hook.py", mode])
    monkeypatch.setattr(sys, "stdin", io.StringIO("{}"))
    return hook.main()


def test_stop_deadline_blocks_and_kills_the_whole_gate(monkeypatch, capsys):
    import time

    import tools.agent_hook as hook
    # A gate whose grandchild outlives it unless the process tree is killed.
    child = "import subprocess,sys; subprocess.run([sys.executable,'-c','import time; time.sleep(60)'])"
    monkeypatch.setattr(hook, "gate_command", lambda task: [sys.executable, "-c", child])
    monkeypatch.setitem(hook.DEADLINES, "stop", 2)
    started = time.monotonic()
    assert run_hook(monkeypatch, "stop") == 2
    assert time.monotonic() - started < 30
    assert "did not finish within 2 seconds" in capsys.readouterr().err


def test_stop_timeout_leaves_room_for_the_slowest_recorded_gate():
    import tools.agent_hook as hook
    settings = json.loads((ROOT / ".claude/settings.json").read_text(encoding="utf-8"))
    for event, mode in (("Stop", "stop"), ("PostToolUse", "post-edit")):
        timeout = settings["hooks"][event][0]["hooks"][0]["timeout"]
        assert hook.DEADLINES[mode] < timeout
    assert hook.DEADLINES["stop"] >= 1718 * 1.5


def test_passing_gate_still_reports_skipped_tests(monkeypatch, capsys):
    import tools.agent_hook as hook
    monkeypatch.setattr(hook, "run_gate", lambda *args: (0, "ok\nSKIPPED [1] t.py:1: missing x.gz\n3 passed\n"))
    assert run_hook(monkeypatch, "stop") == 0
    assert "missing x.gz" in json.loads(capsys.readouterr().out)["systemMessage"]
