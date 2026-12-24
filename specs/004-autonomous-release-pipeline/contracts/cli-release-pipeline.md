# CLI Contract: Autonomous Release Pipeline

## 1. Unified Test Gate Command

### Syntax
```bash
just release-test
# or
uv run --locked python tools/tasks.py release-test
```

### Behavior
- Executes:
  1. `agent-pre-stop-gate` (formatting, clippy, unit tests, golden parity).
  2. `test-dart` (Dart FFI bindings & tests).
  3. `tools/release.py all` (repackages real crates, wheels, npm tarballs, and runs isolated smoke tests).
- Exit Codes:
  - `0`: All test suites, linters, and package packaging checks passed cleanly.
  - `1`: Any test, lint, or packaging check failed (with stderr/stdout logs).

---

## 2. Autonomous Release Orchestrator

### Syntax
```bash
just release <version> [--dry-run]
# or
uv run --locked python tools/release_pipeline.py release <version> [--dry-run]
```

### Arguments
- `<version>`: Required semantic version string adhering to release policy (e.g. `0.1.0-alpha.6`).
- `--dry-run`: Optional flag. Runs the pre-flight checks and test gate, verifies a remote artifact build (`alpha-artifacts.yml`) of the current pushed `HEAD`, then stops. It never bumps, commits, tags, pushes, or publishes, so the artifacts carry the current version, not `<version>`.
- A real release refuses a `<version>` equal to the one already in `Cargo.toml`.

### Resume a partial release
```bash
just release-resume <artifact_run_id> <source_sha>
```
Skips the version bump, publishes only the registries that do not yet serve the version, then records and tags `<source_sha>`. The run must be a successful artifact build of that SHA. If the artifact build itself failed, rebuild the same SHA first (or dry-run at that `HEAD`) and resume with the new run ID.

### Exit Codes
- `0`: All three registries confirm the version, the release record is committed, and the tag points at the published source SHA; or a dry run finished.
- `1`: Failure at any stage (dirty git tree, moved `HEAD`, missing `dart`, unauthenticated `gh`, matrix build failure, failed or unapproved publish). No release record or tag is written for an incomplete publish.

---

## 3. npm Dist-Tag Synchronization

### Syntax
```bash
just npm-sync-tags [<version>]
# or
uv run --locked python tools/release_npm_tags.py [--version <version>]
```

### Behavior
- Points npm's `latest` dist-tag for `tamil-toolkit` to the specified version (defaulting to the active workspace version in `Cargo.toml`).
- Ensures the default package page on npmjs.com matches the newest active release.
