# Quickstart & Validation Guide: Autonomous Release Pipeline

This guide demonstrates how an engineer or AI agent validates and runs the release pipeline end-to-end.

---

## 1. Prerequisites

1. Working directory clean (`git status --porcelain` is empty).
2. GitHub CLI `gh` installed and authenticated:
   ```bash
   gh auth status
   ```
3. Network connectivity to GitHub, crates.io, npm, and PyPI.

---

## 2. Step 1: Execute Complete Pre-Release Test Gate

Run the unified test command to verify all runtimes and smoke package builds locally:

```bash
just release-test
```

**Expected Result**:
- Formatting, Unicode, Clippy pass.
- 35,848 golden vectors pass across Rust, Python, and Vitest.
- Dart tests pass.
- Isolated package archives and smoke consumers build cleanly.
- Command exits with code 0 in `< 2 minutes`.

---

## 3. Step 2: Immediate Reconciliation of npm `latest` Tag

To immediately fix the npm package landing page for the currently published version (`0.1.0-alpha.5`):

```bash
just npm-sync-tags
```

**Expected Result**:
- `npm view tamil-toolkit dist-tags` shows:
  ```json
  {
    "alpha": "0.1.0-alpha.5",
    "latest": "0.1.0-alpha.5"
  }
  ```
- Visiting `https://www.npmjs.com/package/tamil-toolkit` displays `0.1.0-alpha.5`.

---

## 4. Step 3: Trigger Autonomous Release

To release a new version (e.g. `0.1.0-alpha.6`) completely unattended:

```bash
just release 0.1.0-alpha.6
```

The `pypi` environment waits for a required reviewer; approve it at the URL the command prints.

### Dry-Run Mode (Safe Test):
To verify an artifact build of the current pushed `HEAD` without changing or publishing anything:
```bash
just release 0.1.0-alpha.6 --dry-run
```

**Expected Result (dry run)**:
1. Verifies git cleanliness, sync with `origin/master`, and the test gate.
2. Triggers `alpha-artifacts.yml` for the current `HEAD`, streams it, prints the run URL, and stops.
3. Makes no version bump, commit, tag, push, or publish.

**Expected Result (real release)**:
1. Runs the same checks, then confirms the tree and `HEAD` did not change during tests.
2. Bumps versions, commits only the files that step changed, and pushes `master`.
3. Builds artifacts for that commit and publishes crates.io, npm, then PyPI, stopping at the first failure.
4. Confirms all three registries serve the version.
5. Generates `docs/releases/alpha-6.md`, tags the published source commit `v0.1.0-alpha.6`, and pushes both.

If it stops after the bump, run `just release-resume <artifact_run_id> <source_sha>` as printed.
