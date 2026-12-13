---
description: "Actionable, golden-first, release-policy-safe implementation tasks for tamil-morph (Phase 11, senthamizh-v1)"
---

# Tasks: Tamil Morphological Engine (`tamil-morph` — Literary Senthamizh v0.1)

**Input**: Design documents from `/specs/026-tamil-morph/`
**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/morph.md](contracts/morph.md), [quickstart.md](quickstart.md)

**Tests**: Golden-vector-first workflow is MANDATORY per Constitution Principle III. Sourced, ASCII-escaped vectors in `tests/golden/morph_v01.jsonl` (initially `"planned"`) MUST be authored before every corresponding algorithm module — including `lexicon_bridge.rs` and `clitic.rs`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Maps to user stories in [spec.md](spec.md) (`[US1]` Stem/Lemmatize, `[US2]` Noun/Pronoun/Clitic Analysis, `[US3]` Construction-Specific Verb *Pagu-padham*, `[US4]` Lexicon-Ranked Compound Splitting, `[US5]` Forward Inflection Generation)

---

## Phase 1: Setup (Crate Manifest, Independent Features & Canonical TOML Tables)

**Purpose**: Configure `crates/tamil-morph` Rank 3 dependencies and independent additive features, align `extensions/pg_tamil/Cargo.toml` to slim mode, and author cited declarative TOML rule tables.

- [X] T001 Configure `crates/tamil-morph/Cargo.toml` with Rank 3 dependencies (`tamil-core`, `tamil-norm`, `tamil-punarchi`, `tamil-lexicon`, `serde`), build-dependencies (`serde`, `toml`, `unicode-normalization`), dev-dependencies (`serde_json`, `proptest`), and independent additive features (`default = ["analyze", "compound"]`, `analyze = []`, `compound = []`, `generate = []`), and update `extensions/pg_tamil/Cargo.toml` to set `tamil-morph = { path = "../../crates/tamil-morph", default-features = false }`
- [X] T002 [P] Author canonical declarative clitic table `lexicon/morph-clitics.toml` (`profile = "senthamizh-v1"`, `license = "Apache-2.0"`, explicit `allowed_hosts` and `allowed_inner_clitics` chains for `உம்`, `ஏ`, `ஓ`, `ஆ`, `தான்`, `ஆவது`, `கூட`, `மட்டும்`, reportative `ஆம்` with neutral morphological tags and Lehmann 1993 `§§2.54-2.81` citations)
- [X] T003 [P] Author canonical declarative nominal table `lexicon/morph-nouns.toml` (stem-conditioned singular oblique rules `-அம்→-அத்து`, `-டு→-ட்டு` with exceptions like `காடு` vs `கூடு` / `படு`, `-று→-ற்று`; plurals `-கள்`/`-க்கள்` + irregular `மக்கள்`; all 8 *Vetrumai* case allomorphs preserving both `case_number` `1..=8` and modern `CaseTag` including standard `-க்கு` and consistent `இலிருந்து`/`இடமிருந்து` ablative modeling; bound postpositions; reviewed TN/SL closed-class pronouns `எனக்கு`/`உனக்கு`/`தனக்கு`, `எங்கள்`/`உங்கள்`/`தங்கள்`, `அவை`/`இவை`/`எவை`, `நீர்`/`உம்`, `தாம்`/`தம்` with `analysis_only` tags for `நின்`/`நும்`; and protected short roots)
- [X] T004 [P] Author canonical declarative verbal table `lexicon/morph-verbs.toml` (exact 12-row Graul `1..=7` ↔ Madras `1..=12` crosswalk `1a→1`, `1c→2`, `1b→3`, `2→4`, `3→5`, `4→6`, `5a_nn→7`, `5a_n→8`, `5c→9`, `5b→10`, `6→11`, `7→12`; construction rules for `simple_finite` including present neuter plural `-கின்றன`/`-க்கின்றன`, `periphrastic_negative_villai`, `periphrastic_negative_maattu`, `neuter_negative_aatu`, `non_finite` including `-ஆவிட்டால்`, `participial_noun` weak `-ப்-` vs neuter `-வ்-` nominalizers, `imperative`, `optative`, `modal_aaku`, `defective` `உள்/இல்/வேண்டு/மாட்டு/அல்`; 10 complement-licensed auxiliaries; ~250 hand-reviewed Apache-2.0 core & irregular verb roots with independent principal parts for `நில்`, `வா`, `தா`, `போ`, `ஆகு`, `சொல்`, `காண்`, `சா`, `வே`, `நொ` and dual-paradigm entries for `தீர்`/`சேர்`; and ordered phonological fallback rules)
- [X] T005 Verify `just check-release-policy` confirms Rank 3 DAG compliance (`tamil-morph` depends only on Ranks 0–2, zero dependency on `tamil-tokenize`) and `just check-unicode` passes with zero detached-mark/encoding findings on `lexicon/morph-*.toml`

**Checkpoint**: Declarative TOML rule tables pass Unicode/policy gates and feature flags are locked.

---

## Phase 2: Foundational (Build Compiler, Core Types, Golden Tooling & Pre-Algorithm Vectors)

**Purpose**: Blocking prerequisites: static `build.rs` table compiler, standardized runtime entities & span/budget/ranking types, golden serialization/validation tool (cross-checked against Rust `tamil-oracle`), standalone test harness (with both `MockLexiconStore` and synthetic real `.tlpack` v2 builder), and sourced vectors authored BEFORE `lexicon_bridge.rs` and `clitic.rs`.

- [X] T006 Implement `crates/tamil-morph/build.rs` to parse `lexicon/morph-{clitics,nouns,verbs}.toml`, validate NFC normalization, unique IDs, exact 12/12 Graul–Madras regular class bijection, acyclic clitic/auxiliary chain references, and emit immutable `&'static` tables in `OUT_DIR/morph_tables.rs`
- [X] T007 [P] Define runtime entities, standardized wire format, exact half-open NFC `MorphemeSegment` alignment (`fused_left`, `fused_right`, zero-width anchors), `VerbalConstruction`, `VerbClassInfo` (supporting coarse `sub_class: None` pack evidence), shared work budgets (`MAX_MORPH_INPUT_BYTES = 256`, `MAX_CHART_STATES = 512`, `MAX_INVERSE_PROPOSALS = 64`, `MAX_PUNARCHI_JOINS = 64`, `MAX_LEXICON_LOOKUPS = 64`, `MAX_CLITIC_LAYERS = 3`, `MAX_AUXILIARY_LAYERS = 2`, `HARD_MAX_COMPOUND_DEPTH = 4`, `HARD_MAX_ANALYSES = 32`), deduplication identity, and deterministic total ranking keys in `crates/tamil-morph/src/types.rs`
- [X] T008 [P] Implement `crates/tamil-morph/src/tables.rs` exposing `include!(concat!(env!("OUT_DIR"), "/morph_tables.rs"))` and zero-allocation lookup helpers (curated verb, defective verb, pronoun, protected root, clitic chain, Graul↔Madras lookup)
- [X] T009 [P] Create golden serialization & validation helper `tools/generate_morph_golden.py` (emitting strictly ASCII `\uXXXX`-escaped JSONL in `tests/golden/morph_v01.jsonl`, verifying written-unit byte/unit spans against the Rust `tamil-oracle` / `tamil_core::Letters` rules, registering `"morph_v01"` as `"planned"` in `tests/golden/manifest.json`, and documenting exact JSON Pointer exceptions for intentional NFD/joiner vectors)
- [X] T010 [P] Create standalone test harness `crates/tamil-morph/tests/support/mod.rs` (golden JSONL loader, deterministic `MockLexiconStore`, and real synthetic `.tlpack` v2 pack builder via `tamil_lexicon::build_compact_pack`) and `crates/tamil-morph/tests/tables_integrity.rs` (verifying 12/12 Graul–Madras crosswalk and exact parity with `tamil_punarchi::tables::CHARIYAIS`, `CASE_SUFFIXES`, and `oblique_forms`)
- [X] T011 Author initial sourced escaped golden vectors in `tests/golden/morph_v01.jsonl` (via `tools/generate_morph_golden.py`) for clitic host/chain detachment (`வீட்டிலுமா`, `வந்தாலும்`, `அதுதானே`, pronominal `தான்` vs focus `-தான்`) and three-tier lexicon/verb-class resolution (including coarse `1..=7` pack tags and dual-paradigm `தீர்`/`சேர்`) BEFORE implementing `lexicon_bridge.rs` and `clitic.rs`
- [X] T012 Implement `crates/tamil-morph/src/lexicon_bridge.rs` (explicit `QueryScope { folded: false, .. }` policy, `lookup_compact` canonical `entry.headword` preference, POS filtering, multi-class preservation for `தீர்`/`சேர்`, graceful error degradation, `ZWJ`/`ZWNJ`/non-Tamil guards) and `crates/tamil-morph/src/clitic.rs` (host- and chain-licensed right-to-left clitic peeler `<= 3` layers with glide/*Kurriyalugaram* restoration)

**Checkpoint**: `cargo test --locked -p tamil-morph --test tables_integrity` passes across all 6 feature combinations; clitic & lexicon bridge foundations pass their vectors.

---

## Phase 3: User Story 1 - Deterministic Feature-Invariant Stemming & Lemmatization (Priority: P1 — MVP)

**Goal**: Always-on, fast, feature-invariant `morph_stem` (working identically under `--no-default-features` and `--all-features`) for search, lemmatized lookup, and Phase 12 `pg_tamil` FTS.

**Independent Test**: `cargo test --locked -p tamil-morph --no-default-features --test stem_golden` passes on >= 50 sourced escaped vectors (lexicon-free and real `.tlpack` lexicon-backed) with zero over-stemming on protected roots and identical output across Cargo features.

### Golden Vectors & Tests for User Story 1 (Write First)

- [X] T013 [P] [US1] Author >= 50 sourced escaped `morph_stem` golden vectors in `tests/golden/morph_v01.jsonl` (inflected nouns, pronouns, finite/non-finite/negative/auxiliary verbs, Grantha loanwords `புஸ்தகத்தில்`/`ராஜாவுக்கு`, protected short roots `கை/தீ/பூ/வா/கல்/காடு/கூடு/படு`, intentional NFD input asserting `changed = false` on NFC-only input, `ZWJ`/`ZWNJ` passthrough, non-Tamil tokens, and `COMMON`/`TN`/`SL` dialect tags)
- [X] T014 [P] [US1] Write standalone golden test suite `crates/tamil-morph/tests/stem_golden.rs` verifying lexicon-free & real-`.tlpack` lexicon-backed `morph_stem`, `stem_source`, `changed`, `MAX_MORPH_INPUT_BYTES` (`256`), and feature-invariance across `--no-default-features` vs `--all-features`

### Implementation for User Story 1

- [X] T015 [US1] Implement always-on conservative stemming selector in `crates/tamil-morph/src/stem.rs` (NFC normalization, `ZWJ`/`ZWNJ` & non-Tamil passthrough, protected short-root guard, clitic detachment via `clitic.rs`, nominal plural/oblique/case recovery, verbal irregular/tense/PNG/negative/auxiliary recovery, and `lexicon_bridge.rs` verification; deterministic single selector shared across all feature configurations)
- [X] T016 [US1] Wire `pub use stem::morph_stem;` and core types in `crates/tamil-morph/src/lib.rs` (`#![forbid(unsafe_code)]`) and verify `cargo clippy --locked -p tamil-morph --no-default-features --all-targets -- -D warnings` and `stem_golden` pass

**Checkpoint**: User Story 1 (MVP slim stemmer) works cleanly under `--no-default-features` and unblocks `pg_tamil` FTS prototyping.

---

## Phase 4: User Story 2 - Stem-Conditioned Noun, Pronoun & Clitic Analysis (Priority: P2)

**Goal**: Full 8-case *Vetrumai* nominal analyzer with stem-conditioned singular oblique vs. plural paths, *Nannūl* *Chariyai* reuse from `tamil-punarchi::tables::CHARIYAIS`, TN/SL closed-class pronouns, bound postpositions, and licensed clitic chains with exact half-open NFC written-unit spans (`fused_left`/`fused_right`).

**Independent Test**: `cargo test --locked -p tamil-morph --no-default-features --features analyze --test noun_clitic_golden` passes on >= 60 sourced escaped vectors.

### Golden Vectors & Tests for User Story 2 (Write First)

- [X] T017 [P] [US2] Author >= 60 sourced escaped nominal/pronoun/clitic `morph_analyze` golden vectors in `tests/golden/morph_v01.jsonl` (all 8 *Vetrumai* cases preserving traditional `case_number` + modern `case`, `மரத்தை`/`மரத்தினை`/`மரங்களில்`, `வீட்டிற்கு`, `காட்டில்` vs `கூட்டில்`, `பூக்கள்`/`நாட்கள்`/`கற்கள்`/`மக்கள்`, Grantha nouns, `இலிருந்து`/`இடமிருந்து`, TN/SL pronouns `எனக்கு`/`நமக்கு`/`எங்களுக்கு`/`உமக்கு`/`தமக்கு`/`அவற்றை`, classical analysis-only `நின்`/`நும்`, bound postpositions, and multi-clitic chains with oracle-verified fused written-unit spans)
- [X] T018 [P] [US2] Write standalone golden test suite `crates/tamil-morph/tests/noun_clitic_golden.rs` validating every `MorphemeSegment` slot, half-open NFC `start_byte`/`end_byte`, `start_unit`/`end_unit`, `fused_left`/`fused_right`, `case_number`, `case`, `number`, `postpositions`, `clitics`, and `punarchi_rules`

### Implementation for User Story 2

- [X] T019 [US2] Implement `crates/tamil-morph/src/nominal.rs` (`#[cfg(feature = "analyze")]`) modeling separate stem-conditioned singular-oblique and plural paths, reusing `tamil_punarchi::tables::{CHARIYAIS, CASE_SUFFIXES, CLOSED_CLASSES, oblique_forms}`, handling Grantha loanwords outside classical `102–108` edges, and emitting exact shared/zero-width written-unit spans
- [X] T020 [US2] Implement bounded chart coordinator, deduplicator, and deterministic total-ranking sorter `crates/tamil-morph/src/analyze.rs` (`#[cfg(feature = "analyze")]`, enforcing shared work budgets + `truncated: bool`), expose `morph_analyze` in `crates/tamil-morph/src/lib.rs`, and pass `noun_clitic_golden` under `--no-default-features --features analyze`

**Checkpoint**: User Stories 1 and 2 pass independently with exact nominal/clitic written-unit spans.

---

## Phase 5: User Story 3 - Construction-Specific 6-Part *Pagu-padham* Verb Analysis (Priority: P3)

**Goal**: Construction-specific literary verb analyzer (`VerbalConstruction`) covering all 12 regular Graul/Madras classes, irregular principal parts, simple finite (including `-கின்றன`/`-க்கின்றன` & finite neuter future `-உம்`), periphrastic negatives (`படிக்கவில்லை`, `படிக்கமாட்டான்`, `படிக்காது`), non-finite (including `-ஆவிட்டால்`), participial nouns (`படித்தவனை`, `படிக்காதவன்`, `செய்ததை`, `செய்பவர்`, `செய்வது`), defectives/modals (`உள்ளது`, `இல்லை`, `வேண்டும்`, `வேண்டாம்`, `படிக்கலாம்`), and complement-licensed auxiliary chains (`<= 2` non-final links).

**Independent Test**: `cargo test --locked -p tamil-morph --no-default-features --features analyze --test verb_pagupadham_golden` passes on >= 85 sourced escaped vectors.

### Golden Vectors & Tests for User Story 3 (Write First)

- [X] T021 [P] [US3] Author >= 85 sourced escaped verbal `morph_analyze` golden vectors in `tests/golden/morph_v01.jsonl` (all 12 exact Graul/Madras classes, irregulars `நில்/வா/தா/போ/ஆகு/சொல்/காண்/சா/வே/நொ`, present neuter plural `படிக்கின்றன`, separate analyses of `படிக்கும்` [finite neut future vs future *peyarecham*], `படிக்கவில்லை` [`tense = null`], `படிக்கமாட்டான்`, `படிக்காது`, `படிக்காதே`/`படிக்காதீர்கள்`, `படிக்காவிட்டால்`, participial nouns `படித்தவனை`/`படிக்காதவன்`/`செய்ததை`/`செய்பவர்`/`செய்வது`, defectives `உள்ளது`/`இல்லை`/`வேண்டும்`/`வேண்டாம்`, modal `படிக்கலாம்`, 2-link auxiliary chain `படித்துக்கொண்டிருக்கிறான்` & passive `எழுதப்பட்டது`, dual-paradigm `தீர்`/`சேர்`, and oracle-verified fused spans on `படித்தார்கள்`)
- [X] T022 [P] [US3] Write standalone golden test suite `crates/tamil-morph/tests/verb_pagupadham_golden.rs` validating `VerbalConstruction`, 6-part *Pagu-padham* slots, fused unit sharing, `VerbClassInfo` (`graul_class`, `sub_class`, `madras_class`, `irregular`), `verb_class_source`, auxiliary chains, and ambiguity ranking

### Implementation for User Story 3

- [X] T023 [US3] Implement `crates/tamil-morph/src/verbal.rs` (`#[cfg(feature = "analyze")]`) with construction-specific analyzers for all 11 `VerbalConstruction` variants, complement-licensed auxiliary chain peeling (`<= 2` links), outer nominal case/clitic delegation to `nominal.rs` for `participial_noun`, and three-tier verb-class resolution preserving coarse pack `sub_class: None` and multi-class ambiguity
- [X] T024 [US3] Integrate `verbal.rs` into `crates/tamil-morph/src/analyze.rs` (cross-POS deduplication & total ranking key), verify `morph_stem` remains feature-invariant and consistent on unambiguous verbs, and pass `verb_pagupadham_golden` + `noun_clitic_golden` + `stem_golden`

**Checkpoint**: Complete literary Tamil stemming and nominal + verbal *Pagu-padham* analysis pass all golden suites.

---

## Phase 6: User Story 4 - Lexicon-Validated Compound Splitting & Break Projection (Priority: P4)

**Goal**: Bounded recursive compound splitter over `tamil_punarchi::punarchi_split_candidates` ranked by optional `&dyn LexiconStore`, handling right-constituent inflection and explicitly distinguishing underlying constituent reconstruction from clean original-surface break positions (`projectable_break`, `break_byte`, `break_unit`) for Phase 12 hyphenation.

**Independent Test**: `cargo test --locked -p tamil-morph --no-default-features --features compound --test compound_golden` passes on >= 30 sourced escaped vectors in both real-`.tlpack` lexicon-backed and lexicon-free modes.

### Golden Vectors & Tests for User Story 4 (Write First)

- [X] T025 [P] [US4] Author >= 30 sourced escaped `morph_split_compound` golden vectors in `tests/golden/morph_v01.jsonl` (`மலர்க்கொத்து` with `nannool_224_ya_ra_zha_valimigal` and `projectable_break = true` at byte `12`/unit `3`, fused `கல்லடி` → `கல் + அடி` with `projectable_break = false`, `செந்தமிழ்`, `தமிழ்நாடு`, inflected-right `தமிழ்நாட்டில்`, 3-part `பல்கலைக்கழகம்`, whole-word-attested compounds, and lexicon-free `whole_word_attested = null` fallback)
- [X] T026 [P] [US4] Write standalone golden test suite `crates/tamil-morph/tests/compound_golden.rs` validating `whole_word_attested`, `all_lexicon_verified`, `boundaries[].projectable_break`, `break_byte`/`break_unit`, `inflection_stripped`, and shared work/depth budgets (`HARD_MAX_COMPOUND_DEPTH = 4`, `MAX_INVERSE_PROPOSALS = 64`)

### Implementation for User Story 4

- [X] T027 [US4] Implement `crates/tamil-morph/src/compound.rs` (`#[cfg(feature = "compound")]`) calling `tamil_punarchi::punarchi_split_candidates(&str, PunarchiProfile::NannoolV1, poetic)`, checking canonical headword attestation via `lexicon_bridge.rs`, applying optional right-constituent light stemming for inflected compounds (`தமிழ்நாட்டில்`), recursively splitting within shared work/depth budgets, and computing accurate original-surface break projection (`projectable_break: false` on fused units or length-altering recursive sandhi)
- [X] T028 [US4] Expose `morph_split_compound` in `crates/tamil-morph/src/lib.rs` and verify `compound_golden` passes under `--no-default-features --features compound` and `default`

**Checkpoint**: User Stories 1–4 pass independently across their standalone feature flags.

---

## Phase 7: User Story 5 - Forward Inflection Generation & Round-Trip Properties (Priority: P5)

**Goal**: Optional independent `generate` feature synthesizing canonical literary nouns, pronouns, and verbs via `tamil_punarchi::punarchi_join(&str, &str, &PunarchiContext, PunarchiProfile::NannoolV1)`, rejecting incompatible feature bundles/malformed classes, and proving sound round-trip consistency across 10,000 property cases.

**Independent Test**: `$env:PROPTEST_CASES = '10000'; cargo test --locked -p tamil-morph --all-features --test generate_golden --test roundtrip_properties` passes with zero failures, and `cargo test --locked -p tamil-morph --no-default-features --features generate` passes standalone.

### Golden Vectors & Tests for User Story 5 (Write First)

- [x] T029 [P] [US5] Author >= 40 sourced escaped `morph_generate` golden vectors in `tests/golden/morph_v01.jsonl` (8-case singular/plural nouns + clitics, attested alternatives like `மரத்தை`/`மரத்தினை`, TN/SL pronouns `எனக்கு`/`நமக்கு`/`உமக்கு`/`அவற்றை`, all 12 Graul/Madras regular classes + irregulars + negatives + participial nouns, AND negative validation fixtures for impossible feature bundles, malformed/unknown verb class identifiers, and empty/non-Tamil inputs)
- [x] T030 [P] [US5] Write standalone golden test suite `crates/tamil-morph/tests/generate_golden.rs` (`#[cfg(feature = "generate")]`) and 10,000-case property suite `crates/tamil-morph/tests/roundtrip_properties.rs` (verifying: (a) `generate → analyze` recovers compatible lemma+feature bundle within top `k = 5`; (b) `generate → stem` recovers exact lemma on the declared unambiguous domain; (c) `morph_stem` is invariant across Cargo feature flags; (d) short-root protection, `ZWJ`/`ZWNJ` preservation, and zero panics on arbitrary Unicode/256-byte adversarial inputs)

### Implementation for User Story 5

- [x] T031 [US5] Implement `crates/tamil-morph/src/generate.rs` (`#[cfg(feature = "generate")]`) validating POS/construction/feature/verb-class compatibility, resolving verb classes via `lexicon_bridge.rs`, applying stem-conditioned nominal and construction-specific verbal synthesis using `tamil_punarchi::punarchi_join` with explicit `PunarchiContext`, and emitting primary + attested alternative surfaces with aligned `MorphemeSegment` spans
- [x] T032 [US5] Expose `morph_generate` in `crates/tamil-morph/src/lib.rs`, run the complete 6-combination Cargo feature matrix in [quickstart.md](quickstart.md), and verify `generate_golden` + 10,000-case `roundtrip_properties` pass

**Checkpoint**: All 5 user stories pass standalone across all 6 Cargo feature combinations, >= 265 golden vectors, and 10,000 property cases on `master` without touching `release-policy.toml`.

---

## Phase 8: Pinned Benchmarks & Preactivation Candidate Multi-Runtime Parity

**Purpose**: Measure pinned-corpus performance and validate real Rust, Python, Node/Browser WASM, Dart, and CLI parity on `TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl` (with a pinned synthetic real `.tlpack` v2 fixture) in an isolated preactivation candidate branch/worktree so `master` stays 100% `just check-release-policy`-clean until owner approval.

- [x] T033 [P] Add release-mode benchmark suite `crates/tamil-morph/tests/bench_smoke.rs` measuring pinned pack-free, mounted real-`.tlpack`, and adversarial 256-byte corpora (`SC-005`: `morph_stem >= 20k` words/s, `morph_analyze`/`morph_split_compound < 1 ms` p95) and wire `tools/generate_morph_golden.py --check` into `tools/tasks.py` (`check-unicode`)
- [x] T034 Create isolated preactivation candidate worktree (matching `024-tamil-tokenize` & `025-tamil-punarchi` workflow) and wire `tamil-morph = { workspace = true }` into `Cargo.toml` (`[workspace.dependencies]`) and `crates/tamil-toolkit/Cargo.toml` (with `[features] morph-generate = ["tamil-morph/generate"]` included in `default` so `{ workspace = true }` satisfies `tools/release_policy.py:248`), exposing `pub use tamil_morph as morph;` and dispatcher ops `morph_stem`, `morph_analyze`, `morph_split_compound`, `morph_generate` (borrowing one `RwLock<PackRegistry>` read guard per request, returning `unsupported operation: <op>` if disabled)
- [x] T035 [P] Add `tamil-toolkit morph stem|analyze|split|generate` subcommands in `crates/tamil-toolkit/src/bin/tamil-toolkit.rs`
- [x] T036 [P] Add thin typed Python wrappers & stubs (`morph_stem`, `morph_analyze`, `morph_split_compound`, `morph_generate`) in `bindings/python/python/tamil_toolkit/{__init__.py,__init__.pyi}` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/python/tests/test_golden.py`
- [x] T037 [P] Add thin typed JS/TS WASM wrappers (`morphStem`, `morphAnalyze`, `morphSplitCompound`, `morphGenerate`) identically in `bindings/js-wasm/src/{api.ts,index.ts,web.ts}` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/js-wasm/tests/golden.test.ts`
- [x] T038 [P] Add thin typed Dart wrappers (`morphStem`, `morphAnalyze`, `morphSplitCompound`, `morphGenerate`) in `bindings/dart-flutter/lib/tamil_toolkit.dart` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/dart-flutter/test/golden_test.dart`
- [x] T039 Run full preactivation verification in the candidate worktree with `$env:TAMIL_GOLDEN_INCLUDE_PLANNED = 'morph_v01.jsonl'` (`just sync-bindings`, `just check-unicode`, `just test-rust`, `just test-parity`, `just test-dart`, `bench_smoke --release`), verify executed morphology row counts across Rust, Python, Node/Browser WASM, and Dart, and record exact benchmark & parity evidence in `docs/specs/morph-v0.1.md`, `docs/status.md`, and `CHANGELOG.md`

---

## Phase 9: Owner-Gated Activation & Release-Policy Approval (Two Separate Gates)

**Purpose**: Keep golden fixture activation and public crate publication authorization as distinct, explicitly reviewed owner decisions per Constitution Principles III and VI.

- [x] T040 *(Owner Gate 1 — Fixture Activation)* Upon explicit owner review of `tests/golden/morph_v01.jsonl` and preactivation parity evidence: promote `"morph_v01"` from `"planned"` to `"active"` in `tests/golden/manifest.json`
- [x] T041 *(Owner Gate 2 — Public Allowlist & Distribution)* Upon explicit owner release-policy approval: add `"tamil-morph"` (Rank 3, `Apache-2.0`, `publish = ["crates-io"]`, `documentation = "https://docs.rs/tamil-morph/<version>"`) to `release-policy.toml` (before `"tamil-toolkit"`), register `lexicon/morph-*.toml` and notices in `tools/release_files.py`, add `"tamil-morph"` to `.github/workflows/publish-crate.yml`, run `just sync-release-files`, and pass `just check-release-policy`, `just agent-pre-stop-gate`, `just test-dart`, and isolated `default`-profile archive consumer checks

---

## Dependencies & Execution Order

- **Phase 1 (Setup)** → **Phase 2 (Foundational, including `T011` vectors BEFORE `T012` clitic/lexicon code)** → blocks all User Story phases.
- **User Stories (Phases 3–7)** execute cleanly in priority order (`US1 → US2 → US3 → US4 → US5`), with golden vectors always written before implementation in each phase:
  - `US1` (Phase 3) is the standalone slim MVP (`--no-default-features`, immediately unblocks Phase 12 `pg_tamil` FTS).
  - `US4` (Phase 6, `compound.rs`) can proceed in parallel with `US2`/`US3` once Phase 3 (`stem.rs`) completes.
  - `US5` (Phase 7, `generate.rs`) validates `US1`–`US3` via 10,000-case round-trip properties.
- **Phase 8 (Benchmarks & Preactivation Candidate)** runs after Phase 7 in an isolated preactivation candidate worktree so `master`'s `just check-release-policy` never breaks prior to owner approval; CLI (`T035`), Python (`T036`), JS/WASM (`T037`), and Dart (`T038`) execute in parallel after `T034`.
- **Phase 9 (`T040`, `T041`)** enforces separate owner approval for golden activation vs. public allowlist/publication.
