"""Claude command hook adapter. Exit 2 makes command failures block completion."""

import json
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ROLES = {
    "linguist-spec": ("tests/golden", "lexicon", "docs/specs"),
    "rust-core-dev": ("crates",),
    "bindings-sync": ("bindings/python", "bindings/js-wasm", "bindings/dart-flutter"),
}
VERIFY = {"just " + task for task in (
    "check-unicode", "test-harness", "test-rust", "sync-bindings", "test-parity", "test-dart",
)}
# Internal deadlines, below the hook timeouts in .claude/settings.json. A hook the
# client times out renders no decision, so the adapter must fail first itself.
DEADLINES = {"post-edit": 170, "stop": 3000}
READ_TOOLS = {"Read", "Glob", "Grep", "WebSearch", "WebFetch", "ToolSearch"}


def role_violation(event):
    roots = ROLES.get(event.get("agent_type"))
    if roots is None:
        return None
    tool = event.get("tool_name", "")
    inputs = event.get("tool_input", {})
    if tool in READ_TOOLS or tool.startswith("mcp__tamil-oracle__") or tool.startswith("mcp__tamil_oracle__"):
        return None
    if tool == "Bash":
        if inputs.get("command", "").strip() in VERIFY:
            return None
        return "This role may run only exact approved just verification commands; use scoped Write/Edit tools for changes."
    if tool in {"Write", "Edit"}:
        raw = inputs.get("file_path", "")
        if raw:
            path = Path(raw)
            path = (ROOT / path).resolve() if not path.is_absolute() else path.resolve()
            if any(path.is_relative_to((ROOT / root).resolve()) for root in roots):
                return None
        return f"{event['agent_type']} may write only: {', '.join(roots)}"
    return f"Tool {tool} is outside this role's approved tool surface."


def gate_command(task):
    return ["uv", "run", "--locked", "python", "tools/tasks.py", task]


def kill_tree(process):
    """Stop the gate and everything it started, so no child outlives the hook."""
    if os.name == "nt":
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(process.pid)], capture_output=True)
    else:
        os.killpg(process.pid, signal.SIGKILL)
    process.wait()


def run_gate(task, deadline):
    """Return `(exit_code, output)`; exit_code is None when the deadline passed."""
    # A file, not a pipe: a surviving grandchild could otherwise hold the read open.
    with tempfile.TemporaryFile() as output:
        process = subprocess.Popen(
            gate_command(task), cwd=ROOT, stdout=output, stderr=subprocess.STDOUT,
            start_new_session=os.name != "nt",
        )
        try:
            code = process.wait(timeout=deadline)
        except subprocess.TimeoutExpired:
            kill_tree(process)
            code = None
        output.seek(0)
        return code, output.read().decode("utf-8", errors="replace")


def main():
    mode = sys.argv[1]
    event = json.load(sys.stdin)
    if mode == "pre-tool":
        violation = role_violation(event)
        if violation:
            print(json.dumps({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": violation,
            }}))
        return 0
    task = {"post-edit": "agent-post-edit", "stop": "agent-pre-stop-gate"}[mode]
    code, output = run_gate(task, DEADLINES[mode])
    if code is None:
        print(output[-4000:], file=sys.stderr)
        print(f"Gate 'just {task}' did not finish within {DEADLINES[mode]} seconds, so it has NOT passed. "
              "Run it in a terminal and fix what is slow or stuck.", file=sys.stderr)
        return 2
    if code:
        print(output, file=sys.stderr)
        return 2
    skipped = [line for line in output.splitlines() if line.startswith("SKIPPED")]
    if skipped:
        print(json.dumps({"systemMessage": f"'just {task}' passed with skipped tests:\n" + "\n".join(skipped)}))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, KeyError, OSError) as error:
        print(f"Agent hook failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
