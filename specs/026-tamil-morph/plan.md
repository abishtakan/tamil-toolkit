# Implementation Plan: Tamil Morphological Engine (`tamil-morph` — Literary Senthamizh v0.1)

**Branch**: `026-tamil-morph` | **Date**: 2026-12-01 (Revised post Sol 6.2 Medium review) | **Spec**: [spec.md](spec.md)
**Input**: Feature specification [spec.md](spec.md), linguistic & architectural research [research.md](research.md), data model [data-model.md](data-model.md), and interface contracts [contracts/morph.md](contracts/morph.md).

## Summary

Implement the Rank 3 Rust crate `crates/tamil-morph` (`#![forbid(unsafe_code)]`, pure `Apache-2.0`, depending strictly on `tamil-core`, `tamil-norm`, `tamil-punarchi`, and `tamil-lexicon`) delivering shared written literary Tamil (*Senthamizh*, `senthamizh-v1`) morphological analysis, feature-invariant deterministic stemming/lemmatization, lexicon-validated compound splitting with hyphenation-safe boundary projection, and optional forward inflection synthesis. Canonical declarative TOML rule tables (`lexicon/morph-{clitics,nouns,verbs}.toml`) compile via `build.rs` into immutable `&'static` tables with zero embedded third-party/CC-BY-SA bytes. The crate uses independent additive Cargo features (always-on `stem`; `analyze`, `compound`, `generate`; `default = ["analyze", "compound"]`), reuses exact `tamil-punarchi` APIs (`punarchi_join`, `punarchi_split_candidates`, `tables::CHARIYAIS`, `CASE_SUFFIXES`, `CLOSED_CLASSES`, `oblique_forms`), implements the verified Graul `1`–`7` ↔ Madras `1`–`12` crosswalk (+ irregular principal parts) and construction-specific verbal analysis (`VerbalConstruction`), and aligns every morpheme to exact half-open NFC byte and written-unit spans with explicit `fused_left`/`fused_right` and zero-width elision anchors.

## Technical Context

**Language/Version**: Rust 1.95 workspace toolchain (edition 2021, MSRV 1.85); thin existing adapters in Python 3.11+ (PyO3), TypeScript/WASM (Node + browser), and Dart C ABI.
**Primary Dependencies**: `tamil-core` (Rank 0: `Letters`, `split_uyirmei`/`compose_uyirmei`, quantity), `tamil-norm` (Rank 1: `normalize_nfc`), `tamil-punarchi` (Rank 2: `punarchi_join`, `punarchi_split_candidates`, `tables::CHARIYAIS`, `tables::CASE_SUFFIXES`, `tables::CLOSED_CLASSES`, `tables::oblique_forms`, phonology), `tamil-lexicon` (Rank 2: `LexiconStore`, `QueryScope`, `CompactLookupResult`, `CompactEntry`), plus workspace `serde` / `toml` / `unicode-normalization` (build-time). Zero `unsafe` code; zero runtime file I/O; zero dependency on `tamil-tokenize`.
**Storage**: Declarative canonical TOML tables (`lexicon/morph-clitics.toml`, `lexicon/morph-nouns.toml`, `lexicon/morph-verbs.toml`) compiled by `crates/tamil-morph/build.rs` into immutable static Rust slices in `OUT_DIR`; escaped golden test vectors in `tests/golden/morph_v01.jsonl` (initially `"planned"` in `tests/golden/manifest.json`); pinned synthetic real `.tlpack` v2 test pack for cross-runtime lexicon-backed parity.
**Testing**: Build-time TOML/NFC/crosswalk validation (`build.rs`), grouped Rust golden tests (`tables_integrity`, `stem_golden`, `noun_clitic_golden`, `verb_pagupadham_golden`, `compound_golden`, `generate_golden`), 10,000-case `proptest` round-trip (`generate → analyze` top-*k* + unambiguous `stem` + feature-invariance + `ZWJ`/`ZWNJ`/panic safety), full 6-combination Cargo feature matrix, multi-runtime preactivation parity (`TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl` across Rust, Python, Node/Browser WASM, Dart), pinned-corpus benchmarks (pack-free, mounted-pack, adversarial), and isolated archive consumer checks.
**Target Platform**: Native Rust, Python `abi3` wheels, Node & Browser WebAssembly (`wasm32-unknown-unknown`), Dart host C ABI, and `extensions/pg_tamil` PostgreSQL FTS (`default-features = false`).
**Project Type**: Workspace Rank 3 library crate + unified `tamil-toolkit` dispatcher, CLI, and multi-language adapter integration.
**Performance Goals**: Zero runtime TOML/file parsing; measured independently on pinned pack-free, mounted-pack, and adversarial corpora: `morph_stem` >= 20,000 words/sec (sub-50 µs median), `morph_analyze` / `morph_split_compound` < 1 ms p95 on literary words (`<= 64` UTF-8 bytes); exact measurements recorded in `docs/specs/morph-v0.1.md` prior to activation.
**Constraints**: Offline deterministic execution; strict Rank 3 acyclic DAG; zero embedded third-party/CC-BY-SA bytes; hard input cap `<= 256` UTF-8 bytes; shared internal work budgets (`MAX_CHART_STATES = 512`, `MAX_INVERSE_PROPOSALS = 64`, `MAX_PUNARCHI_JOINS = 64`, `MAX_LEXICON_LOOKUPS = 64`, `<= 3` clitics, `<= 2` auxiliaries, `<= 4` compound depth) with explicit `truncated` disclosure; `ZWJ`/`ZWNJ` verbatim preservation; release-policy `{ workspace = true }` compliance (`tamil-morph/generate` forwarded via `tamil-toolkit` feature).
**Scale/Scope**: 3 declarative TOML files (~250 curated core/irregular verbs, all 12 regular Graul/Madras sub-classes, all 8 *Vetrumai* cases, stem-conditioned obliques/plurals, sourced TN/SL pronouns, licensed clitic chains, 11 verbal constructions), 4 dispatcher operations (`morph_stem`, `morph_analyze`, `morph_split_compound`, `morph_generate`), >= 250 sourced escaped golden vectors.

## Constitution Check

*GATE: Evaluated before Phase 0 research and re-checked post Sol 6.2 Medium design audit.*

| Principle | Pre-Design Gate | Post-Audit Verification |
| :--- | :--- | :--- |
| **I. Rust owns linguistic behavior** | All stemming, analysis, compound ranking, and generation live in `crates/tamil-morph`. | Verified: Python, JS/WASM, Dart, CLI, and `tamil-oracle` strictly forward through `tamil_toolkit::execute` ([contracts/morph.md](contracts/morph.md)); Python golden tool performs serialization & validation only, cross-checking spans against the Rust oracle. |
| **II. Inspect Tamil by scalars** | Golden JSONL uses ASCII `\uXXXX` escapes; `lexicon/morph-*.toml` uses uniform readable NFC UTF-8 Tamil with detached marks/controls escaped; never strip `ZWJ`/`ZWNJ`. | Verified: exact half-open NFC written-unit span model (`fused_left`/`fused_right` + zero-width anchors); explicit JSON Pointer Unicode exceptions for intentional NFD/joiner vectors in `check-unicode`; `build.rs` validates NFC. |
| **III. Golden vectors precede implementation** | Author >= 250 sourced escaped vectors in `tests/golden/morph_v01.jsonl` (`planned`) ahead of every algorithm module (including clitics & verb-class resolution). | Verified: task order authors sourced vectors before `lexicon_bridge.rs`, `clitic.rs`, `stem.rs`, `nominal.rs`, `verbal.rs`, `compound.rs`, and `generate.rs`; preactivation runs via `TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl`. |
| **IV. Separate lexical data and engine** | All clitics, nominal allomorphs, pronouns, Graul/Madras verb paradigms, and ~250 curated core/irregular verbs live in `lexicon/morph-*.toml` with pinned edition/section citations. | Verified: zero executable code in `lexicon/`; zero bundled CC-BY-SA/unresolved dictionary bytes; `tables_integrity` verifies parity with `tamil-punarchi::tables::CHARIYAIS` and `oblique_forms`. |
| **V. Pluricentric dialect scope & invariance** | Declare `senthamizh-v1` as the shared TN/SL written baseline with individually sourced TN & SL witnesses; defer colloquial *Koduntamizh* to Phase 15 `tamil-dialect`. | Verified: explicit `COMMON`/`TN`/`SL` dialect tags on vectors; `analysis_only = true` marks classical variants; spoken forms excluded cleanly. |
| **VI. Platform-conforming & policy-governed releases** | Respect `tools/release_policy.py` (`{ workspace = true }`, umbrella == public allowlist, active golden required for public crates). | Verified: standalone crate tests pass on `master` first; preactivation multi-runtime wiring runs on an isolated candidate branch/worktree; public `tamil-toolkit/Cargo.toml` uses `tamil-morph = { workspace = true }` + feature forwarding `default = ["morph-generate"]`; fixture activation and publication authorization are distinct owner gates. |
| **VII. Explicit guarantees & quality gates** | Document honest allocation, ambiguity, truncation, and benchmark guarantees; verify full 6-way feature matrix and 10,000-case properties. | Verified: `SC-002` distinguishes top-*k* analyzer round-trip from unambiguous stem round-trip; `stem` is feature-invariant; pinned pack-free, mounted-pack, and adversarial benchmarks run before activation. |

**Gate Result:** PASS — zero constitution violations or exemptions.

## Project Structure

### Documentation (this feature)

```text
specs/026-tamil-morph/
├── spec.md                       # Feature specification (US1–US5, FR-001..FR-018, SC-001..SC-007)
├── plan.md                       # This file
├── research.md                   # Corrected Graul–Madras crosswalk, verbal constructions, alignment & codebase APIs
├── data-model.md                 # Declarative TOML schemas, runtime entities, wire format & total ranking keys
├── quickstart.md                 # 6-way feature matrix, PowerShell proptests, preactivation parity & benchmarks
├── contracts/
│   └── morph.md                  # Rust API, oracle-verified dispatcher examples, CLI, bindings & pg_tamil FTS contract
├── checklists/
│   └── requirements.md           # Spec quality checklist (16/16 passing)
└── tasks.md                      # Golden-first, release-policy-safe task breakdown (Phase 1..9)
```

### Source Code & Canonical Data (repository root)

```text
docs/specs/
└── morph-v0.1.md                 # Canonical module contract & source register

lexicon/
├── morph-clitics.toml            # Host- & chain-licensed clitic table
├── morph-nouns.toml              # Stem-conditioned plurals, obliques, 8 cases, postpositions, pronouns, protected roots
└── morph-verbs.toml              # Exact 12-row Graul/Madras crosswalk, constructions, auxiliaries, defectives, ~250 curated verbs

tests/golden/
├── morph_v01.jsonl               # >= 250 sourced escaped golden vectors (initially "planned")
└── manifest.json                 # Suite entry ("planned" until owner activation)

tools/
└── generate_morph_golden.py      # Serialization & validation helper (cross-checked against Rust tamil-oracle)

crates/tamil-morph/
├── Cargo.toml                    # Rank 3; independent features: analyze, compound, generate; default=["analyze","compound"]
├── build.rs                      # Validates NFC/uniqueness/12-class crosswalk & emits OUT_DIR static tables
├── src/
│   ├── lib.rs                    # Public API re-exports (#![forbid(unsafe_code)])
│   ├── types.rs                  # Entities, VerbalConstruction, MorphemeSegment (fused/zero-width), work budgets & ranking keys
│   ├── tables.rs                 # Included OUT_DIR static tables & zero-allocation lookup helpers
│   ├── lexicon_bridge.rs         # Explicit LexiconStore evidence policy (folded=false, POS filter, dual-class preservation)
│   ├── clitic.rs                 # Host- & chain-licensed right-to-left clitic peeler (<= 3 layers)
│   ├── stem.rs                   # Always-on feature-invariant deterministic stemmer (shared conservative selector)
│   ├── nominal.rs                # Stem-conditioned 8-case Vetrumai, plural/oblique/Chariyai, pronouns & postpositions
│   ├── verbal.rs                 # Construction-specific 6-part Pagu-padham chart (finite, negatives, participial nouns, aux <= 2, defectives)
│   ├── analyze.rs                # Bounded chart coordinator (`#[cfg(feature = "analyze")]`), deduplication & total ranking
│   ├── compound.rs               # Lexicon-validated recursive splitter (`#[cfg(feature = "compound")]`) + break projection
│   └── generate.rs               # Forward inflection synthesizer (`#[cfg(feature = "generate")]`) using punarchi_join
└── tests/
    ├── support/mod.rs            # Golden loader, MockLexiconStore (unit) & synthetic real .tlpack v2 builder (integration)
    ├── tables_integrity.rs       # Verifies 12/12 Graul–Madras crosswalk & parity with tamil-punarchi tables
    ├── stem_golden.rs            # US1 stemming, feature-invariance, short-root & ZWJ/ZWNJ tests
    ├── noun_clitic_golden.rs     # US2 8-case, stem-conditioned oblique/plural, TN/SL pronouns & clitic chains
    ├── verb_pagupadham_golden.rs # US3 Graul/Madras 1-12, irregulars, all VerbalConstructions & fused spans
    ├── compound_golden.rs        # US4 lexicon-backed/free splits, fused boundaries (`கல்லடி`) & break projection
    ├── generate_golden.rs        # US5 forward synthesis + negative/malformed error tests (`#[cfg(feature = "generate")]`)
    ├── roundtrip_properties.rs   # 10,000-case proptest: generate->analyze top-k, unambiguous stem, safety & work caps
    └── bench_smoke.rs            # Pinned pack-free, mounted-pack & adversarial release latency/throughput check

extensions/pg_tamil/
└── Cargo.toml                    # Switch tamil-morph dependency to default-features = false for slim FTS

# Preactivation Candidate -> Owner-Gated Public Integration Touchpoints
Cargo.toml                        # [workspace.dependencies] tamil-morph = { version = "=...", path = "crates/tamil-morph" }
crates/tamil-toolkit/{Cargo.toml,src/lib.rs,src/bin/tamil-toolkit.rs} # tamil-morph = { workspace = true }; feature morph-generate = ["tamil-morph/generate"]
tools/tasks.py                    # Wire generate_morph_golden.py --check into just check-unicode
bindings/python/python/tamil_toolkit/{__init__.py,__init__.pyi}
bindings/python/tests/test_golden.py
bindings/js-wasm/src/{api.ts,index.ts,web.ts}
bindings/js-wasm/tests/golden.test.ts
bindings/dart-flutter/lib/tamil_toolkit.dart
bindings/dart-flutter/test/golden_test.dart
release-policy.toml               # Only after owner-gated public allowlist approval
tools/release_files.py            # Sync lexicon/morph-*.toml & notices for public crate
.github/workflows/publish-crate.yml
docs/status.md
CHANGELOG.md
```

**Structure Decision**: Single Rank 3 workspace crate `crates/tamil-morph` with independent additive Cargo features (`stem` always-on; `analyze`, `compound`, `generate`), `pg_tamil` pinned to `default-features = false`, and release-policy-compliant `{ workspace = true }` public facade integration (`morph-generate = ["tamil-morph/generate"]`) staged via a preactivation candidate worktree before owner-gated activation and publication authorization.

## Complexity Tracking

No Constitution Check violations exist; no exemptions are required.
