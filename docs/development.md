# Development workflow

Start with `AGENTS.md`, `docs/status.md`, the relevant module specification,
and `tests/golden/manifest.json`. Check the working tree before editing so
another contributor's changes stay intact. `docs/status.md` is the concise
handoff; module specifications own behavior and the release record owns
publication evidence.

## Feature lifecycle

1. Define the feature's bounded inputs, outputs, errors, regional scope,
   source/licensing evidence, and observable acceptance criteria in a module
   specification. Inspect Tamil scalars through the oracle or escapes.
2. Write sourced golden cases and declarative rules before Rust algorithms.
   Keep unresolved suites planned. Implement behavior in Rust, then expose
   identical calls through Python, WASM, and Dart. Reuse the Rust dispatcher.
3. Run focused regression checks while editing and `just agent-post-edit`
   before integration. Canonical lexicon/license changes need
   `just sync-release-files` before checks; generated copies are never edited
   directly. A changed public operation also needs binding declarations.
4. Run `just agent-pre-stop-gate` at integration completion. When Dart or shared
   behavior is affected, run `just test-dart`. Treat fixture
   activation and a public release allowlist change as separate reviewed steps.
5. Record the outcome under Unreleased in `CHANGELOG.md`, update the module's
   acceptance evidence and `docs/status.md`, and report actual checks and
   remaining limits. Preserve current session authorization for commit/push;
   publishing follows the separate [publishing policy](releases/policy.md).

## Keeping work fast

Every GitHub push and pull request runs the Rust, Unicode, release-policy and
workflow-lint gate, the oldest supported Rust, the harness, Python/WASM/Dart
parity, the Playground, the browser extension and the Word add-in on Ubuntu.
A newer run cancels an obsolete CI run.
The expensive cross-platform archive matrix is an explicit release dispatch.
A passing CI run does not replace the local gate.

A fresh clone needs `just bootstrap` once before the gate: it creates the
gitignored release copies, licence notices, and bindings. Harness tests that need
a local input no fresh clone has (the Wiktionary bulk entries, the private
curation workspace) skip, and the gate prints each reason.

Daily `just agent-post-edit`, `just test-parity`, and
`just agent-pre-stop-gate` select one lexicon profile (currently `core` when
its suite is active). Use `tools/tasks.py ... --lexicon-profile default|core|full`
to select another profile. `just lexicon-acceptance` runs the final runtime
matrix; `just release-check` runs all three profiles in isolated archive
consumers, including private Dart archives. Neither command publishes.

`just test-harness` uses pytest-xdist with `-n auto --dist=loadgroup`.
Set `TAMIL_HARNESS_WORKERS=4` to bound workers, or `0` for sequential execution.
Real-pack fixtures are shared once per session across workers, fingerprinted
against their inputs, and checked for mutation at teardown. Tamper tests use
separate small packs. Shared Cargo commands also hold a process lock, so safety
does not depend on the chosen xdist scheduler.

Binding synchronization builds independent targets in separate Cargo target
directories with bounded concurrency and a disk-space preflight. Reuse requires
matching source/toolchain/profile hashes and output hashes; parity tests still
execute after a cache hit. `tools/tasks.py sync-bindings --force` forces builds;
`--targets python` selects a target, and `--include-dart` includes the host C ABI.
A cross-process lease protects canonical outputs throughout builds and consumers.
Isolated archive builds retain their separate build and verification paths.

Use locked dependencies and warm caches. Rebuild bindings before parity; a
stale native extension can otherwise hide Rust changes. Specification-only
handoffs can finish with schema/Unicode evidence while implementation is
pending; the integrating agent owns the final full gate. Delegate specialist
roles only when requested. These role files and hooks are tool guardrails,
not filesystem permissions.

Pytest uses numbered directories beneath `target/pytest-temp` through the
documented `PYTEST_DEBUG_TEMPROOT` setting in `conftest.py`. This avoids the
account's inaccessible system temp base and deleting the previous active test
run on Windows. Explicit user `--basetemp` or environment settings are honored.

## Playground development

The interactive web playground lives in `playground/` and is powered by React 19, Vite 8, Tailwind CSS v4, and the WebAssembly bindings.
- Dev server: `pnpm playground:dev` or `just playground-dev` (serves on `http://localhost:5173`)
- Production build: `pnpm playground:build` or `just playground-build` (builds to `playground/dist/`)
- Unit tests: `pnpm --filter tamil-toolkit-playground test`

## Handoff before ending or losing context

Update `docs/status.md` with the objective, branch/commit and uncommitted work,
completed acceptance criteria, exact checks and outcomes, pending issues, and
the next concrete action. Keep evidence paths and registry workflow filenames;
omit secrets and large logs. Durable facts belong in their specifications or
release records; link to them instead of copying them into every handoff.

On resumption, read that status, check `git status`, and continue the unfinished
acceptance criteria. Do not repeat completed checks without changed inputs,
new failures, or unresolved concerns. Do not describe an unpublished module
or a planned suite as completed support.


## Large dictionary text storage

Use readable NFC UTF-8 Tamil in canonical `lexicon/*.toml` rule tables (keeping
detached Tamil marks, Braille, Tamil Supplement, and control/special characters
escaped via `tools/toml_utf8.py`) and in large lexicon CSV tables under the
declared `json-string-utf8-v1` reversible cell codec. Preserve escaped golden
JSONL and exact scalar diagnostics.
exact scalar/control diagnostics. Do not infer composition from rendered words,
normalize during serialization, or strip controls. Follow the
[storage decision](decisions/lexicon-text-storage.md) for the user-directed clean UTF-8 rebuild,
exact source-content/ID proofs, equivalent-row byte measurements and required gates.
Runtime output format is independently measured and compiled by Rust.
