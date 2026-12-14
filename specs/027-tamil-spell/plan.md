# Implementation Plan: Tamil Spellchecker & Valimigum Linter (`tamil-spell` — Literary Senthamizh v0.1)

**Branch**: `027-tamil-spell` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md)
**Input**: Feature specification [spec.md](spec.md), linguistic & architectural research [research.md](research.md), data model [data-model.md](data-model.md), and interface contracts [contracts/spell.md](contracts/spell.md).

## Summary

Implement the Rank 4 Rust crate `crates/tamil-spell` (`#![forbid(unsafe_code)]`, pure `Apache-2.0`, depending strictly on `tamil-core`, `tamil-norm`, `tamil-tokenize`, `tamil-punarchi`, `tamil-lexicon`, and `tamil-morph`) alongside the narrow Rank 1 `tamil-norm::mayangoli` extraction (`crates/tamil-norm/src/mayangoli.rs`, reused by `crates/tamil-translit` with zero behavioral regressions). `tamil-spell` delivers shared written literary Tamil (*Senthamizh*, `senthamizh-v1`) spellchecking, provable orthographic/phonotactic diagnostics, deterministic integer written-unit weighted Damerau-Levenshtein & morphology-aware *Mayangoli* suggestion ranking, opt-in real-word *Mayangoli* confusable advisories, unambiguous morphology/Punarchi-backed *Valimigum / Valimigaa Idangal* fortis doubling linting, and unified multi-sentence document proofing. Declarative canonical TOML rule tables (`lexicon/spell-{phonotactics,weights,valimigum}.toml`) compile via `build.rs` into immutable `&'static` tables with zero embedded third-party/CC-BY-SA bytes. Coarse additive Cargo features (`default = ["spelling", "valimigum"]`, independent `spelling` and `valimigum`) enable lean deployments while honoring the invariant that dictionary absence alone is never reported as a spelling error (`SpellVerdict::Unknown`).

## Technical Context

**Language/Version**: Rust 1.95 workspace toolchain (edition 2021, MSRV 1.85); thin existing adapters in Python 3.11+ (PyO3), TypeScript/WASM (Node + browser), and Dart C ABI.
**Primary Dependencies**: `tamil-core` (Rank 0: `Letters`, `split_uyirmei`/`compose_uyirmei`, `are_cognates`, quantity predicates), `tamil-norm` (Rank 1: `normalize_nfc`, `repair_tamil_text`, `fold_for_search`, new `mayangoli` module), `tamil-tokenize` (Rank 2: `tokenize_words`, `segment_sentences`, `Token`, `SourceSpan`), `tamil-punarchi` (Rank 2: `classify_ugaram`, `has_boundary_barrier`, `tables::CLOSED_CLASSES`), `tamil-lexicon` (Rank 2: `LexiconStore`, `QueryScope`, `PrefixSearchOptions`, `fuzzy_search`), `tamil-morph` (Rank 3: `morph_stem`, `morph_analyze`, `morph_split_compound`, `morph_generate`, `tables::*`), plus workspace `serde` / `toml` / `unicode-normalization` (build-time). Zero `unsafe` code; zero runtime file I/O.
**Storage**: Declarative canonical TOML tables (`lexicon/spell-phonotactics.toml`, `lexicon/spell-weights.toml`, `lexicon/spell-valimigum.toml`) compiled by `crates/tamil-spell/build.rs` into immutable `&'static` Rust slices in `OUT_DIR`; escaped golden test vectors in `tests/golden/spell_v01.jsonl` (initially `"planned"` in `tests/golden/manifest.json`); pinned synthetic real `.tlpack` v2 test pack for cross-runtime lexicon-backed parity.
**Testing**: Build-time TOML/NFC/uniqueness validation (`build.rs`), `tamil-norm::mayangoli` unit tests + `tamil-translit` non-regression suite, grouped Rust golden suites (`tables_integrity`, `orthography_golden`, `spelling_golden`, `valimigum_golden`, `text_check_golden`), 10,000-case `proptest` safety/determinism/span/edit-metric properties, full 4-combination Cargo feature matrix, multi-runtime preactivation parity (`TAMIL_GOLDEN_INCLUDE_PLANNED=spell_v01.jsonl` across Rust, Python, Node/Browser WASM, Dart), pinned-corpus release benchmarks (pack-free, mounted-pack, adversarial), and isolated archive consumer checks.
**Target Platform**: Native Rust, Python `abi3` wheels, Node & Browser WebAssembly (`wasm32-unknown-unknown`), Dart host C ABI, PWA Playground, Microsoft Word Office.js Add-in, and Chrome/Edge/Firefox MV3 Browser Extension.
**Project Type**: Workspace Rank 4 library crate + narrow Rank 1 `tamil-norm::mayangoli` module + unified `tamil-toolkit` dispatcher, CLI, and multi-language adapter integration.
**Performance Goals**: Zero runtime TOML/file parsing; measured independently on pinned pack-free, mounted-pack, and adversarial corpora in release mode: `spell_check_word` fast path `< 0.5 ms` p95, `spell_suggest` `< 5 ms` p95 (mounted pack), and `spell_check_text` `>= 500` words/sec on literary prose (`<= 65,536` UTF-8 bytes); exact measurements recorded in `docs/specs/spell-v0.1.md` prior to activation.
**Constraints**: Offline deterministic execution; strict Rank 4 acyclic DAG; zero embedded third-party/CC-BY-SA bytes; zero floating-point ranking math (pure integer `u32` weights); hard input caps (`<= 256` UTF-8 bytes per word, `<= 65,536` UTF-8 bytes per document); shared work budgets (`MAX_MAYANGOLI_VARIANTS = 64`, `MAX_FUZZY_CANDIDATES = 64`, `MAX_LEXICON_LOOKUPS_PER_WORD = 48`, `MAX_MORPH_CALLS_PER_WORD = 16`, `MAX_TOKENS_PER_TEXT = 2_048`, `HARD_MAX_SUGGESTIONS = 16`, `HARD_MAX_DIAGNOSTICS = 256`) with explicit `truncated: bool` disclosure; `ZWJ`/`ZWNJ` verbatim preservation; release-policy `{ workspace = true }` compliance.
**Scale/Scope**: 3 declarative TOML files (phonotactic violation rules, integer written-unit edit weights, 11 unambiguous *Valimigum* + 12 unambiguous *Valimigaa* rule families with TN/SL/Nannūl citations), 1 narrow Rank 1 `tamil-norm::mayangoli` module, 4 dispatcher operations (`spell_check_word`, `spell_suggest`, `spell_check_valimigum`, `spell_check_text`), `>= 220` sourced escaped golden vectors.

## Constitution Check

*GATE: Evaluated before Phase 0 research and re-checked post Phase 1 design.*

| Principle | Pre-Design Gate | Post-Design Verification |
| :--- | :--- | :--- |
| **I. Rust owns linguistic behavior** | All *Mayangoli* confusion sets, phonotactics, edit-distance scoring, and *Valimigum* linting live in `crates/tamil-norm` and `crates/tamil-spell`. | Verified: Python, JS/WASM, Dart, CLI, and `tamil-oracle` strictly forward through `tamil_toolkit::execute` ([contracts/spell.md](contracts/spell.md)); Python golden tool performs serialization & Rust-oracle span verification only. |
| **II. Inspect Tamil by scalars** | Golden JSONL uses ASCII `\uXXXX` escapes; `lexicon/spell-*.toml` uses uniform readable NFC UTF-8 Tamil with detached marks/controls escaped; never strip `ZWJ`/`ZWNJ`. | Verified: every contract example span was verified against `tamil-oracle.exe`; explicit JSON Pointer Unicode exceptions for intentional NFD/repair/joiner vectors in `check-unicode`; `build.rs` validates NFC. |
| **III. Golden vectors precede implementation** | Author `>= 220` sourced escaped vectors in `tests/golden/spell_v01.jsonl` (`planned`) ahead of every algorithm module. | Verified: task order authors sourced vectors before `phonotactics.rs`, `edit_distance.rs`, `spelling.rs`, `valimigum.rs`, and `text.rs`; preactivation runs via `TAMIL_GOLDEN_INCLUDE_PLANNED=spell_v01.jsonl`. |
| **IV. Separate lexical data and engine** | All phonotactic rules, edit-distance cost weights, and *Valimigum / Valimigaa* rule tables live in `lexicon/spell-*.toml` with pinned citations. | Verified: zero executable code in `lexicon/`; zero bundled CC-BY-SA/unresolved dictionary bytes; every *Valimigum/Valimigaa* rule carries a verified Nannūl / TN Samacheer / Lehmann / Paranthamanar source citation. |
| **V. Pluricentric dialect scope & invariance** | Declare `senthamizh-v1` shared TN/SL written literary baseline; dictionary absence is `unknown`, never an error; test TN and SL literary sentences & vocabulary. | Verified: explicit `COMMON`/`TN`/`SL` dialect tags on golden vectors; SL pronouns (`உமக்குக் கொடுத்தேன்`, `தமக்குத் தெரியும்`) and regional lexicon (`கதிரை`, `குசினி`, `கந்தோர்`) tested without false positives. |
| **VI. Platform-conforming & policy-governed releases** | Respect `tools/release_policy.py` (`UNSCAFFOLDED_PLANNED_CRATES`, `{ workspace = true }`, umbrella == public allowlist, active golden required for public crates). | Verified: no empty crate directory created during planning; standalone crate implementation runs on `master` first; preactivation multi-runtime wiring runs on an isolated candidate branch/worktree; fixture activation and publication authorization are distinct owner gates. |
| **VII. Explicit guarantees & quality gates** | Document honest OOV/unknown semantics, Phase 16a vs. 16b ambiguity boundary, integer edit determinism, and pinned benchmarks; verify 4-way feature matrix and 10,000-case properties. | Verified: `SC-002` enforces `0%` false-positive errors on valid OOV and valid prose *Valimigum* tokens; `SC-005` pins pack-free, mounted-pack, and adversarial release benchmarks before activation. |

**Gate Result:** PASS — zero constitution violations or exemptions.

## Project Structure

### Documentation (this feature)

```text
specs/027-tamil-spell/
├── spec.md                       # Feature specification (US1–US5, FR-001..FR-018, SC-001..SC-007)
├── plan.md                       # This file
├── research.md                   # tamil-norm::mayangoli boundary, phonotactics, edit costs & sourced Valimigum rules
├── data-model.md                 # Declarative TOML schemas, runtime entities, wire format & deterministic ranking keys
├── quickstart.md                 # 4-way feature matrix, PowerShell proptests, preactivation parity & benchmarks
├── contracts/
│   └── spell.md                  # Rust API, oracle-verified dispatcher examples, CLI & Python/WASM/Dart contracts
├── checklists/
│   └── requirements.md           # Spec quality checklist (16/16 passing)
└── tasks.md                      # Golden-first, release-policy-safe task breakdown (Phase 1..9)
```

### Source Code & Canonical Data (repository root)

```text
docs/specs/
└── spell-v0.1.md                 # Canonical module contract & primary source register

lexicon/
├── spell-phonotactics.toml       # Native phonotactic violation rules & modern Grantha/initial exemptions
├── spell-weights.toml            # Integer Tamil written-unit weighted Damerau-Levenshtein cost table
└── spell-valimigum.toml          # Sourced Valimigum & Valimigaa closed-class lists, morphological triggers & citations

tests/golden/
├── spell_v01.jsonl               # >= 220 sourced escaped golden vectors (initially "planned")
└── manifest.json                 # Suite entry ("planned" until owner activation)

tools/
└── generate_spell_golden.py      # Serialization & validation helper (cross-checked against Rust tamil-oracle)

crates/tamil-norm/
└── src/
    ├── lib.rs                    # Re-export `pub mod mayangoli;`
    └── mayangoli.rs              # Pure Mayangoli confusion sets & homorganic/positional lock predicates (Rank 1)

crates/tamil-translit/
└── src/
    └── lib.rs                    # Refactor mayangoli_variants() to consume tamil_norm::mayangoli (100% invariant)

crates/tamil-spell/
├── Cargo.toml                    # Rank 4; independent features: spelling, valimigum; default=["spelling","valimigum"]
├── build.rs                      # Validates NFC/uniqueness/weights/citations & emits OUT_DIR static tables
├── src/
│   ├── lib.rs                    # Public API re-exports (#![forbid(unsafe_code)])
│   ├── types.rs                  # Entities, verdicts, diagnostics, work budgets & deterministic ranking keys
│   ├── tables.rs                 # Included OUT_DIR static tables & zero-allocation lookup helpers
│   ├── phonotactics.rs           # Lexicon-free Unicode repair + Tamil phonotactic validator & deterministic repair
│   ├── edit_distance.rs          # Integer (u32, x100) weighted Tamil written-unit Damerau-Levenshtein distance
│   ├── lexicon_bridge.rs         # Lexicon + tamil-morph attestation & folded/fuzzy candidate queries under shared budget
│   ├── spelling.rs               # `#[cfg(feature = "spelling")]` word checking, inflected recovery, suggestions & confusables
│   ├── valimigum.rs              # `#[cfg(feature = "valimigum")]` boundary-pair morphology/Punarchi linter & ambiguity guard
│   └── text.rs                   # Unified single-pass document checker coordinating spelling + valimigum spans
└── tests/
    ├── support/mod.rs            # Golden loader & real synthetic .tlpack v2 pack builder via tamil_lexicon::build_compact_pack
    ├── tables_integrity.rs       # Verifies TOML tables, edit cost symmetry/triangle bounds & Valimigum trigger disjointness
    ├── orthography_golden.rs     # US1 lexicon-free Unicode repair, phonotactics, OOV unknown & ZWJ/ZWNJ tests
    ├── spelling_golden.rs        # US2 lexicon/morph-backed Mayangoli checking, weighted suggestions & confusables
    ├── valimigum_golden.rs       # US3 all Valimigum/Valimigaa rule families, mismatched otru & ambiguity suppression
    ├── text_check_golden.rs      # US4 multi-sentence document checks, no double-flagging & exact span verification
    ├── spell_properties.rs       # 10,000-case proptest: zero panics, ZWJ/ZWNJ preservation, edit-distance & span invariants
    └── bench_smoke.rs            # Pinned pack-free, mounted-pack & adversarial release latency/throughput check

# Preactivation Candidate -> Owner-Gated Public Integration Touchpoints
Cargo.toml                        # [workspace.dependencies] tamil-spell = { path = "crates/tamil-spell", version = "=..." }
tools/release_policy.py           # Remove "tamil-spell" from UNSCAFFOLDED_PLANNED_CRATES once substantive crate exists
crates/tamil-toolkit/{Cargo.toml,src/lib.rs,src/spell_dispatch.rs,src/bin/tamil-toolkit/}
tools/tasks.py                    # Wire generate_spell_golden.py --check into just check-unicode
bindings/python/python/tamil_toolkit/{__init__.py,__init__.pyi}
bindings/python/tests/test_golden.py
bindings/js-wasm/src/{api.ts,index.ts,web.ts}
bindings/js-wasm/tests/golden.test.ts
bindings/dart-flutter/lib/tamil_toolkit.dart
bindings/dart-flutter/test/golden_test.dart
release-policy.toml               # Only after owner-gated public allowlist approval
tools/release_files.py            # Sync lexicon/spell-*.toml & notices for public crate
.github/workflows/publish-crate.yml
docs/status.md
CHANGELOG.md
```

**Structure Decision**: Single Rank 4 workspace crate `crates/tamil-spell` with coarse additive Cargo features (`spelling`, `valimigum`, `default = ["spelling", "valimigum"]`) plus narrow Rank 1 `crates/tamil-norm/src/mayangoli.rs` extraction reused by `tamil-translit` and `tamil-spell`. Follows the exact standalone-on-`master` → isolated preactivation candidate worktree → two separate owner gates workflow established by `024-tamil-tokenize`, `025-tamil-punarchi`, and `026-tamil-morph`.

## Complexity Tracking

No Constitution Check violations exist; no exemptions are required.
