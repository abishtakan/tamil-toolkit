# Publishing policy

`release-policy.toml` defines release scope and dependency order.
`Cargo.toml`'s workspace version defines the release number. Use
`just release-status` to inspect these values and `just check-release-policy`
to detect drift. The checker is also part of `just check-unicode` and CI.

## What can ship

Only the crates in `public_crates` may reach crates.io. Their approved behavior
is exposed through the Python and npm umbrella packages. A new module needs
sourced specifications, active golden suites, Rust and binding parity, license
evidence, standalone archive verification, and release review before joining
the list and the umbrella dependencies. Active suites and specifications are
necessary evidence; their existence alone does not prove linguistic completion.

The workspace defaults to `publish = false`. FFI support crates, planned
modules, root npm workspace, Dart/Pub.dev, and PostgreSQL stay private
or deferred. A module can develop locally without becoming publishable.

Publication is an explicit release action using the session's existing user
authorization. Do not ask again when authorization already covers the action.
Normal edits, commits, pushes, tags, and passing CI do not trigger uploads.
Every publisher is manual, defaults to `confirm_publish=no`, runs on `master`,
and serializes uploads for its registry without cancelling an active publish.

## Pipeline behaviour

`just release <version>` automates the steps below. It refuses the version
already in `Cargo.toml`, never approves a GitHub environment itself, stops at
the first failed publisher, and records and tags the published source commit
only after all three registries serve the version. `--dry-run` only builds the
current pushed `HEAD`. After a partial upload use
`just release-resume <artifact_run_id> <source_sha>`.

The publishers' `verify-run` step, run from the `master` copy of the script,
also rejects a source SHA that is not an ancestor of `origin/master`.

PyPI counts as published only when the sdist and every wheel are present. A
retry uploads only the missing files, after checking that those already there
match the reviewed build byte for byte; `skip-existing` stays off.

## Versioning

Develop against the current version until a release batch is prepared. Do not
bump versions or publish after each feature or documentation commit. Record
changes under `CHANGELOG.md`'s Unreleased section.

The public SDK uses one synchronized release number. For an alpha release,
Rust/npm `X.Y.Z-alpha.N` corresponds to Python `X.Y.ZaN`; beta and rc use `bN`
and `rcN`. Stable versions use `X.Y.Z` everywhere. The policy's channel must
match the version: alpha/beta/rc use their named npm tag; stable uses `latest`.
The initial npm alpha currently also has a `latest` tag; that historical state
is recorded in the release runbook. Prerelease workflows explicitly select
their channel and do not request promotion to `latest`.

When preparing a release:

1. Choose the next version and run `just release-prepare <version>` (e.g.
   `just release-prepare 0.1.0-alpha.4` or `just release-prepare 0.1.0-beta.1`).
   This command deterministically updates `release-policy.toml`, root `Cargo.toml`,
   internal crate pins, public crate docs.rs URLs, Python's `pyproject.toml`,
   npm's `package.json`, synchronizes root and binding README install snippets,
   regenerates crate READMEs via `tools/release_files.py`, updates `Cargo.lock`,
   rolls `CHANGELOG.md`'s Unreleased section into a dated release heading, and
   scaffolds `docs/releases/<record_name>.md`.
2. Review the changes, `Cargo.lock`, and write any additional bounded changes or
   compatibility notes in `docs/releases/<record_name>.md`. Returned errors,
   operation names, key formats, and Unicode behavior are public contracts.
   Explain any breaking change even during alpha.
3. Run `just check-release-policy` and `just check-unicode`. Finish local gates,
   commit the reviewed source on `master`, and record its full SHA. Published
   versions and existing release tags must never be reused or moved.

## Development and release checks

| Stage | Required evidence |
| --- | --- |
| During edits | `just agent-post-edit`; focused checks for affected behavior |
| Feature integration | `just agent-pre-stop-gate`; Dart checks when affected |
| Release preparation | `just release-prepare <version>`, full integration gate, `just test-dart`, `just release-check` |
| Normal GitHub CI | Ubuntu Rust/Unicode checks, release-policy regression tests, workflow lint |
| Explicit distribution build | Rust archive/MSRV, Node 22/24, three wheel platforms, CPython consumers |
| After publication | `just release-record <artifact_run_id>`, fresh public installs, active golden consumers, links and digests in release record |

Local `just release-check` builds archives and real isolated consumers. It can
inspect a dirty working tree for preparation; those files are not release
evidence for publishing. The remote artifact run packages the committed source
selected below. Required metadata/digests are generated there for every target.
Node execution of the browser WASM target does not establish browser UI support.

## Build once, review, publish

1. Dispatch **Alpha distribution artifacts** (`alpha-artifacts.yml`) from
   `master` with `source_ref` set to the full reviewed commit. It resolves the
   source once; all jobs check out that immutable SHA. The expensive workflow
   runs only when explicitly dispatched and has no registry credentials.
2. Require the entire run to succeed. Download and review the archives,
   `SHA256SUMS.json`, and `release-source.json`. Every artifact records the same
   source SHA, release versions, channel, and public crate scope. Record the
   run ID and full SHA in the release record. Artifacts from the old first-alpha
   harness lack this metadata and must not be reused with the new publishers.
3. Dispatch **Publish release** (`publish-release.yml`) from `master` with
   `artifact_run_id`, the full `source_sha`, and `confirm_publish=publish`.
   It validates the reviewed artifact run and dispatches the three individual
   registry publishers on `master` so npm and PyPI OIDC trusted-publisher
   tokens always originate from their registered workflow filenames:
   - `publish-crate.yml` (`package: all`): publishes all approved Rust crates in
     dependency order (`tamil-core`, `tamil-norm`, `tamil-collate`,
     `tamil-numerals`, `tamil-calendar`, `tamil-codec`, `tamil-hyphen`,
     `tamil-toolkit`), skipping any crate already present on crates.io so
     re-runs are idempotent.
   - `publish-npm.yml`: verifies byte-identical Node 22/24 tarballs and
     publishes to npm via OIDC.
   - `publish-pypi.yml`: verifies Linux/Windows/macOS wheels and sdist, then
     publishes via OIDC after required `pypi` environment reviewer approval.
   Each individual publisher also remains available for direct dispatch and
   isolated retries.
4. Run `just release-record <artifact_run_id>` to automatically query GitHub Actions
   and registry APIs (crates.io, npm, PyPI) or local manifests, updating
   `docs/releases/<release-record>.md` with the exact commit SHA, artifact run link,
   publisher run links, and SHA-256 checksums table while preserving compatibility notes.
5. Verify fresh public installs, record consumer results in the version's release record,
   create the new immutable version tag against the reviewed commit, then update `docs/status.md`.

## Accounts and credentials

| Registry | GitHub integration | Remaining manual configuration |
| --- | --- | --- |
| crates.io | Actions secret `CARGO_REGISTRY_TOKEN`; workflow `publish-crate.yml` | Keep token scoped to the finished crates; verified account email |
| PyPI | Trusted publisher for project `tamil-toolkit`, owner/repo `abishtakan/tamil-toolkit`, workflow `publish-pypi.yml`, environment `pypi` | Preserve the environment's required reviewer |
| npm | Workflow `publish-npm.yml` with OIDC; no npm token required | Configure package trusted publisher when the next release is ready: GitHub owner `abishtakan`, repo `tamil-toolkit`, workflow `publish-npm.yml`, blank environment, permit `npm publish` |
| Pub.dev / PostgreSQL | Deferred | A separate packaging/support milestone is required |

npm requires a new trusted publisher's first successful publish within two
days; configure it when the next version is ready. Its workflow filename must
continue to match the package setting. Never commit credentials or place them
in artifacts, handoff notes, or chat. If account input is needed, use the
registry's authenticated UI or the approved secret entry mechanism.

## Failed or partial uploads

Check registry state before retrying a failed workflow: an upload can succeed
even if a subsequent step or connection fails. Record completed packages and
retry only missing uploads from the same reviewed run and SHA
(`just release-resume <artifact_run_id> <source_sha>` does this). Do not enable
blanket skip-existing, replace archives, force-move tags, or publish a different
build under the same version. If the artifacts or source must change after any
upload, prepare a new version and repeat the review. Expired/missing artifacts
require a new complete artifact build and review.

## References

- [Cargo workspace lockfile updates](https://doc.rust-lang.org/cargo/commands/cargo-update.html)
- [npm trusted publishers and initial validation window](https://docs.npmjs.com/trusted-publishers/)
- [GitHub workflow concurrency](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
- [PyPI trusted publishing](https://docs.pypi.org/trusted-publishers/)

## Numerals/calendar candidate scope exception

The bounded candidate in [numerals-calendar-candidate.md](numerals-calendar-candidate.md)
includes experimental calendar APIs inside the existing approved crates.
Their acceptance suites stay planned and are tested separately when selected.
They are not advertised as approved complete calendar support. This exception
does not approve publication, new public crates, or calendar fixture activation.
