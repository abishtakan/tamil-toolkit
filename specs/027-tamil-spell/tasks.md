---
description: "Actionable, golden-first, release-policy-safe implementation tasks for tamil-spell (Phase 16, senthamizh-v1) and narrow tamil-norm::mayangoli extraction"
---

# Tasks: Tamil Spellchecker & Valimigum Linter (`tamil-spell` — Literary Senthamizh v0.1)

**Input**: Design documents from `/specs/027-tamil-spell/`
**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/spell.md](contracts/spell.md), [quickstart.md](quickstart.md)

**Tests**: Golden-vector-first workflow is MANDATORY per Constitution Principle III. Sourced, ASCII-escaped vectors in `tests/golden/spell_v01.jsonl` (initially `"planned"`) MUST be authored before every corresponding algorithm module.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Maps to user stories in [spec.md](spec.md) (`[US1]` Shared *Mayangoli* & Phonotactics, `[US2]` Lexicon/Morph *Mayangoli* Spellchecking & Weighted Suggestions, `[US3]` Unambiguous *Valimigum/Valimigaa* Linting, `[US4]` Unified Document Proofing, `[US5]` Pluricentric Parity)

---

## Phase 1: Setup (Rank 1 `tamil-norm::mayangoli` Extraction, Crate Manifest & Declarative TOML Tables)

**Purpose**: Lift pure *Mayangoli* confusion sets and phonotactic locks into `tamil-norm` (Rank 1), refactor `tamil-translit` onto it with zero regressions, create substantive `crates/tamil-spell` (Rank 4) with additive features, and author cited declarative TOML rule tables.

- [ ] T001 Implement pure `#![forbid(unsafe_code)]` *Mayangoli* confusion-set and homorganic/positional lock predicates (`MayangoliGroup`, `mayangoli_group`, `are_mayangoli_confusables`, `is_homorganic_locked_cluster`, `geminate_mayangoli_alternatives`, `single_mayangoli_alternatives`) in `crates/tamil-norm/src/mayangoli.rs`, export `pub mod mayangoli;` in `crates/tamil-norm/src/lib.rs`, and add unit tests verifying homorganic locks (`ந்த`, `ண்ட`, `ன்ற`, `ற்ற`), geminates (`ன்ன↔ண்ண`, `ல்ல↔ள்ள`), and positional constraints
- [ ] T002 Refactor `mayangoli_variants` in `crates/tamil-translit/src/lib.rs` to consume `tamil_norm::mayangoli` while preserving 100% identical IME preview ordering/caps, and verify `cargo test --locked -p tamil-norm -p tamil-translit` passes unchanged
- [ ] T003 [P] Author canonical declarative phonotactics table `lexicon/spell-phonotactics.toml` (`profile = "senthamizh-v1"`, `license = "Apache-2.0"`, `[[illegal_geminate]]` for `ழ்ழ`/`ர்ர` per *Nannūl* 117, `[[non_homorganic_cluster]]` for `ன்ட`/`ன்+த`/`ண்ற`/`ண்+த`/`ந்த்`-mismatches per *Nannūl* 110–116, `[[illegal_initial]]` for native `ண/ன/ற/ள/ழ` per *Nannūl* 102–106 exempting modern `ர/ல/ட`/Grantha, and `[final_vallinam]` per *Nannūl* 107)
- [ ] T004 [P] Author canonical declarative integer edit-weight table `lexicon/spell-weights.toml` (`profile = "senthamizh-v1"`, `scale = 100`, `exact = 0`, `mayangoli_same_vowel = 25`, `cognate_or_nasal_swap = 40`, `kuril_nedil_same_consonant = 45`, `pulli_toggle_same_consonant = 50`, `same_consonant_other_vowel = 65`, `mayangoli_plus_kuril_nedil = 70`, `adjacent_transposition = 75`, `default_substitute = 100`, `insert_unit = 100`, `delete_unit = 100`, `max_weighted_edit_cost = 200`, `max_scalar_fuzzy_distance = 2`, `max_mayangoli_slots = 4`)
- [ ] T005 [P] Author canonical declarative *Valimigum / Valimigaa* rule table `lexicon/spell-valimigum.toml` (`profile = "senthamizh-v1"`, `license = "Apache-2.0"`, `[eligible_right_initials]` for native `க/ச/த/ப` excluding Grantha, all 11 unambiguous `polarity = "valimigum"` rule families, all 12 unambiguous `polarity = "valimigaa"` rule families with pairwise-disjoint closed word lists, `[[irattai_kilavi]]`, `[[ambiguous_word]]` for `முன்/பின்/கீழ்/மேல்/நடு/உள்/வெளி`, and pinned *Nannūl* / TN Class 9 / Lehmann / Paranthamanar citations)
- [ ] T006 Configure substantive Rank 4 crate manifest `crates/tamil-spell/Cargo.toml` (`publish = false`, `license.workspace = true`, dependencies `tamil-core`, `tamil-norm`, `tamil-tokenize`, `tamil-punarchi`, `tamil-lexicon`, `tamil-morph` with `features = ["generate"]`, `serde`; build-dependencies `serde`, `toml`, `unicode-normalization`; dev-dependencies `serde_json`, `proptest`; independent additive features `default = ["spelling", "valimigum"]`, `spelling = []`, `valimigum = []`), add `tamil-spell` to `[workspace.dependencies]` in `Cargo.toml`, update `UNSCAFFOLDED_PLANNED_CRATES` in `tools/release_policy.py` once substantive source exists, and verify `just check-release-policy` and `just check-unicode` pass with zero errors

**Checkpoint**: Rank 1 `tamil-norm::mayangoli` is live and verified against `tamil-translit`; all three `lexicon/spell-*.toml` files pass Unicode and DAG checks.

---

## Phase 2: Foundational (Build Compiler, Core Types, Golden Tooling & Standalone Test Harness)

**Purpose**: Blocking prerequisites: static `build.rs` table compiler, standardized wire types/budgets/ranking keys, golden generator cross-checked against Rust `tamil-oracle`, and real-`.tlpack` test harness.

- [ ] T007 Implement `crates/tamil-spell/build.rs` to parse `lexicon/spell-{phonotactics,weights,valimigum}.toml`, enforce canonical NFC, unique snake_case rule IDs, non-empty `source_ref`, strict monotonic integer edit weights (`exact == 0`, strictly ascending cost tiers), 1-to-1 Vallinam base/mei pairing, and pairwise disjointness across *Valimigum*, *Valimigaa*, and `ambiguous_word` closed lists, emitting `&'static` tables in `OUT_DIR/spell_tables.rs`
- [ ] T008 [P] Define runtime entities, standardized wire enums (`SpellProfile`, `SpellVerdict`, `WordAttestation`, `OrthographicIssueCode`, `SuggestionKind`, `ValimigumKind`, `ValimigumConfidence`), half-open NFC `TextSpan`, shared hard caps & work budgets (`MAX_SPELL_WORD_BYTES = 256`, `MAX_SPELL_TEXT_BYTES = 65_536`, `MAX_MAYANGOLI_VARIANTS = 64`, `MAX_FUZZY_CANDIDATES = 64`, `MAX_LEXICON_LOOKUPS_PER_WORD = 48`, `MAX_MORPH_CALLS_PER_WORD = 16`, `MAX_TOKENS_PER_TEXT = 2_048`, `DEFAULT_MAX_SUGGESTIONS = 5`, `HARD_MAX_SUGGESTIONS = 16`, `HARD_MAX_DIAGNOSTICS = 256`, `MAX_WEIGHTED_EDIT_COST = 200`), deterministic total ranking keys, and `SpellError` in `crates/tamil-spell/src/types.rs`
- [ ] T009 [P] Implement `crates/tamil-spell/src/tables.rs` exposing `include!(concat!(env!("OUT_DIR"), "/spell_tables.rs"))` and zero-allocation lookup helpers for phonotactic rules, edit weights, closed-class *Valimigum*/*Valimigaa* triggers, *Irattai Kilavi*, and ambiguous words
- [ ] T010 [P] Create golden serialization & validation helper `tools/generate_spell_golden.py` (emitting strictly ASCII `\uXXXX`-escaped JSONL in `tests/golden/spell_v01.jsonl`, verifying byte and written-unit spans against the Rust `tamil-oracle` / `tamil_core::Letters` rules, registering `"spell_v01"` as `"planned"` in `tests/golden/manifest.json`, and recording exact JSON Pointer Unicode exceptions for intentional NFD/repair/joiner fixtures)
- [ ] T011 [P] Create standalone test harness `crates/tamil-spell/tests/support/mod.rs` (golden JSONL loader and deterministic real synthetic `.tlpack` v2 pack builder via `tamil_lexicon::build_compact_pack` seeded with shared literary, TN, and SL headwords/variants/glosses) and `crates/tamil-spell/tests/tables_integrity.rs` verifying build-time invariants and edit-cost properties

**Checkpoint**: `cargo test --locked -p tamil-spell --test tables_integrity` passes across all 4 Cargo feature combinations.

---

## Phase 3: User Story 1 - Lexicon-Free Orthography, Phonotactics & Integer Edit Metric (Priority: P1 — MVP)

**Goal**: Provable lexicon-free orthographic & phonotactic validation (`OrthographicError` vs. `Unknown` vs. `Skipped`), verbatim `ZWJ`/`ZWNJ` preservation, and deterministic integer Tamil written-unit weighted Damerau-Levenshtein edit distance.

**Independent Test**: `cargo test --locked -p tamil-spell --no-default-features --features spelling --test orthography_golden` passes on `>= 45` sourced escaped vectors with `lexicon = None`, proving `0%` false-positive errors on valid OOV words and `100%` accurate diagnostics on provable defects.

### Golden Vectors & Tests for User Story 1 (Write First)

- [ ] T012 [P] [US1] Author `>= 45` sourced escaped lexicon-free `spell_check_word` golden vectors in `tests/golden/spell_v01.jsonl` (duplicate *pulli*, visual left-kombu, dangling combining sign, `ழ்ழ`, `ர்ர`, `ன்ட`/`ண்ற`/`ன்த`, illegal native initials `னான்`/`ளட்சம்`/`றாமன்`, standalone illegal final `க்/ச்/ட்/த்/ப்/ற்`, valid modern `ரயில்`/`லட்சம்`/Grantha `புஸ்தகம்`/`ஜன்னல்`, valid OOV words asserting `verdict = "unknown"`, empty/ASCII/digits/abbreviations/internal `ZWJ`/`ZWNJ` asserting `verdict = "skipped"`, and `> 256`-byte `InputTooLong` error)
- [ ] T013 [P] [US1] Write standalone golden test suite `crates/tamil-spell/tests/orthography_golden.rs` validating `verdict`, `issues[]`, `suggestions[]`, `ZWJ`/`ZWNJ` preservation, and `InputTooLong` / `UnknownProfile` errors

### Implementation for User Story 1

- [ ] T014 [P] [US1] Implement `crates/tamil-spell/src/phonotactics.rs` combining `tamil_norm::repair_tamil_text` (`strip_zero_width: false`) with declarative `lexicon/spell-phonotactics.toml` scans and deterministic phonotactic/Unicode repair candidate generation (preserving `ZWJ`/`ZWNJ` and permitting modern `ர/ல/ட`/Grantha)
- [ ] T015 [P] [US1] Implement `crates/tamil-spell/src/edit_distance.rs` computing exact integer (`u32`, scaled by 100) weighted Tamil written-unit Damerau-Levenshtein distance over `tamil_core::Letters` using `tamil_norm::mayangoli::are_mayangoli_confusables`, `tamil_core::are_cognates`, and `lexicon/spell-weights.toml` costs
- [ ] T016 [US1] Wire initial lexicon-free `spell_check_word` and `weighted_tamil_edit_distance` in `crates/tamil-spell/src/spelling.rs` and `crates/tamil-spell/src/lib.rs`, and pass `orthography_golden` under `--no-default-features --features spelling`

**Checkpoint**: User Story 1 (lexicon-free orthography/phonotactics + weighted Tamil edit metric) passes independently with zero false positives on valid OOV words.

---

## Phase 4: User Story 2 - Lexicon & Morphology-Backed *Mayangoli* Spellchecking & Ranked Suggestions (Priority: P2)

**Goal**: Full attestation pipeline (`LexiconStore` + closed-class + `tamil-morph` verified inflections & compounds), multi-stage bounded suggestion generation (Unicode/phonotactic repair, *Mayangoli* folded FST lookup, inflected *Mayangoli*/oblique recovery via `morph_generate`, `LexiconStore::fuzzy_search` re-scored by weighted Tamil written-unit distance), and opt-in real-word *Mayangoli* confusables.

**Independent Test**: `cargo test --locked -p tamil-spell --no-default-features --features spelling --test spelling_golden` passes on `>= 65` sourced escaped vectors with a real mounted `.tlpack` v2 pack.

### Golden Vectors & Tests for User Story 2 (Write First)

- [ ] T017 [P] [US2] Author `>= 65` sourced escaped `spell_check_word` and `spell_suggest` golden vectors in `tests/golden/spell_v01.jsonl` (exact lexicon hits, valid inflected nouns/verbs `மரங்களிலும்`/`படித்தார்கள்` and compounds `மலர்க்கொத்து` asserting `valid` + provenance, bare *Mayangoli* misspellings `வனக்கம் → வணக்கம்`/`கடள் → கடல்`, multi-slot *Mayangoli*, *kuril/nedil* & missing-*pulli* & transposition typos, inflected stem misspellings `வனக்கத்தில் → வணக்கத்தில்` & oblique errors `வீடில் → வீட்டில்`, opt-in real-word confusables `அரை ↔ அறை` / `மனம் ↔ மணம்` / `பழம் ↔ பலம்` / `வலி ↔ வளி ↔ வழி`, TN & SL regional headwords `கதிரை`/`குசினி`/`கந்தோர்`, and budget truncation vectors)
- [ ] T018 [P] [US2] Write standalone golden test suite `crates/tamil-spell/tests/spelling_golden.rs` mounting the synthetic real `.tlpack` v2 pack and verifying exact verdicts, `attestation`, integer `edit_distance`, suggestion ranking order, `confusables`, and `truncated`

### Implementation for User Story 2

- [ ] T019 [US2] Implement `crates/tamil-spell/src/lexicon_bridge.rs` encapsulating strict provenance attestation (`LexiconExact`, `LexiconVariant`, `ClosedClass`, `CuratedVerb`, `MorphInflected` rejecting bare `RuleInferred`/`Passthrough`, `MorphCompound` requiring `all_lexicon_verified`), folded *Mayangoli* FST queries (`QueryScope { folded: true, .. }`), bounded `fuzzy_search`, and shared per-word lexicon/morph work-budget accounting
- [ ] T020 [US2] Complete `crates/tamil-spell/src/spelling.rs` (`#[cfg(feature = "spelling")]`) implementing `spell_check_word` and `spell_suggest`: five-stage bounded suggestion pipeline (Unicode/phonotactic repair, *Mayangoli* + folded FST lookup, inflected stem recovery + `tamil_morph::morph_generate` re-inflection, bounded `fuzzy_search` re-scoring, compound-seam check), deterministic deduplication & total ranking key, and opt-in `include_confusables` lookup, and pass `spelling_golden` + `orthography_golden`

**Checkpoint**: User Stories 1 and 2 pass independently with lexicon-free and real-`.tlpack` lexicon-backed *Mayangoli* checking and weighted suggestions.

---

## Phase 5: User Story 3 - Unambiguous *Valimigum / Valimigaa* Boundary Linting (Priority: P3)

**Goal**: Morphology- and Punarchi-backed *Valimigum / Valimigaa* boundary linter covering all 11 unambiguous *Valimigum* and 12 unambiguous *Valimigaa* rule families, mismatched trailing Vallinam *otru*, exact NFC byte/written-unit spans, and strict Phase 16a ambiguity suppression.

**Independent Test**: `cargo test --locked -p tamil-spell --no-default-features --features valimigum --test valimigum_golden` passes on `>= 75` sourced escaped vectors with `0%` false positives on ambiguous bare compounds, punctuation, abbreviations, and Grantha initials.

### Golden Vectors & Tests for User Story 3 (Write First)

- [ ] T021 [P] [US3] Author `>= 75` sourced escaped `spell_check_valimigum` golden vectors in `tests/golden/spell_v01.jsonl` covering every declared *Valimigum* trigger (`அந்த பையன்`, `அங்கு சென்றான்`, `அப்படி சொன்னான்`, `நூலை படி`, `வீட்டுக்கு போனான்`, `உமக்கு கொடுத்தேன்`, `படிக்க சென்றான்`, `தேடி பார்த்தான்`, `படித்து பார்த்தான்`, `வேகமாக சென்றான்`, `மிக பெரிய`, `என கூறினான்`, `அவரைப் போல பேசினான்`, `என்னை விட பெரியவர்`, `எட்டு தொகை`, `ஓடா குதிரை`), every declared *Valimigaa* prohibition (`அதுப் பறந்தது`, `அவ்வளவுப் பெரிது`, `சிலப் பழங்கள்`, `படித்தப் புத்தகம்`, `படிக்காதப் பாடம்`, `வந்துச் சென்றான்`, `செய்துக் காட்டினான்`, `படித்ததுப் போதும்`, `வாழ்கத் தமிழ்`, `அவனாச் சொன்னான்`, `என்னோடுச் சேர்`, `எனதுப் புத்தகம்`, `குதிரைப் பாய்ந்தது`, `இரண்டுப் புத்தகங்கள்`, `பாம்புப் பாம்பு`, `படப் பட`, `சொன்னபடிச் செய்`), mismatched *otru* (`அந்தக் பையன்`, `படித்தக் புத்தகம்`), punctuation/abbreviation/Grantha non-triggers (`திரு. கண்ணன்`, `அந்த, பையன்`, `அந்த ஜன்னல்`, `அந்தப் புஸ்தகம்`), bare lexical `-ஐ` non-accusative (`மலை பெரிது`, `குதிரை பாய்ந்தது`), and ambiguous bare `Noun + Noun` suppression (`include_ambiguous = false` vs `true`)
- [ ] T022 [P] [US3] Write standalone golden test suite `crates/tamil-spell/tests/valimigum_golden.rs` validating `checked_pairs`, `kind`, `confidence`, `rule_id`, `source_ref`, `expected_left`, `replacement_pair`, and exact oracle-verified `left_span` & `pair_span`

### Implementation for User Story 3

- [ ] T023 [US3] Implement `crates/tamil-spell/src/valimigum.rs` (`#[cfg(feature = "valimigum")]`) using `tamil_tokenize::{segment_sentences, tokenize_words}`, whitespace-only adjacent-pair filtering, trailing Vallinam *otru* peeling, closed-class + `tamil_morph::morph_analyze` + `tamil_punarchi::classify_ugaram` rule matching from `lexicon/spell-valimigum.toml`, morphological-conflict ambiguity suppression, and exact NFC byte/written-unit span projection
- [ ] T024 [US3] Expose `spell_check_valimigum` in `crates/tamil-spell/src/lib.rs` and verify `valimigum_golden` passes under `--no-default-features --features valimigum`

**Checkpoint**: User Story 3 passes standalone under `--no-default-features --features valimigum` with zero false positives on ambiguous and punctuation-separated boundaries.

---

## Phase 6: User Story 4 - Unified Multi-Sentence Document Checking & Property Safety (Priority: P4)

**Goal**: Single-pass `spell_check_text` coordinating `spelling` and `valimigum` without double-flagging valid *Valimigum* left-tokens (`அந்தப்` in `அந்தப் பையன்`), plus 10,000-case property verification across all operations.

**Independent Test**: `$env:PROPTEST_CASES = '10000'; cargo test --locked -p tamil-spell --all-features --test text_check_golden --test spell_properties` passes with zero failures across all 4 Cargo feature combinations.

### Golden Vectors & Tests for User Story 4 (Write First)

- [ ] T025 [P] [US4] Author `>= 35` sourced escaped `spell_check_text` golden vectors in `tests/golden/spell_v01.jsonl` (clean prose with valid *Valimigum* `அந்தப் பையன் பள்ளிக்குச் சென்றான்.` asserting zero diagnostics, mixed spelling + *Valimigum* multi-sentence TN and SL paragraphs, `check_spelling = false` / `check_valimigum = false` toggles, NFD multi-sentence input verifying NFC span coordinates, `ZWJ`/`ZWNJ` passthrough, and `> 65_536`-byte / `MAX_TOKENS_PER_TEXT` cap tests)
- [ ] T026 [P] [US4] Write standalone golden test suite `crates/tamil-spell/tests/text_check_golden.rs` and 10,000-case property suite `crates/tamil-spell/tests/spell_properties.rs` (verifying zero panics on arbitrary Unicode, `ZWJ`/`ZWNJ` verbatim preservation, integer edit-distance identity/symmetry/non-negativity, valid sliceable UTF-8 & written-unit spans on every emitted diagnostic, and bounded termination)

### Implementation for User Story 4

- [ ] T027 [US4] Implement `crates/tamil-spell/src/text.rs` coordinating single-pass `tamil_tokenize` tokenization, *Valimigum*-aware trailing-*otru* handling (checking underlying stem of a Vallinam-doubled left token so `அந்தப்` before `பையன்` is never double-flagged as `illegal_word_final_vallinam`), feature-gated spelling/valimigum toggles, and `HARD_MAX_DIAGNOSTICS` / `MAX_TOKENS_PER_TEXT` caps with `truncated` disclosure
- [ ] T028 [US4] Expose `spell_check_text` in `crates/tamil-spell/src/lib.rs`, run the full 4-combination Cargo feature matrix in [quickstart.md](quickstart.md), and verify `text_check_golden` + 10,000-case `spell_properties` pass

**Checkpoint**: All 4 Cargo feature combinations, `>= 220` golden vectors, and `10,000` property cases pass cleanly on `master` without touching `release-policy.toml`.

---

## Phase 7: Pinned Benchmarks & Preactivation Candidate Multi-Runtime Parity (User Story 5)

**Purpose**: Measure pinned-corpus release performance and validate real Rust, Python, Node/Browser WASM, Dart, and CLI parity on `TAMIL_GOLDEN_INCLUDE_PLANNED=spell_v01.jsonl` (with a pinned synthetic real `.tlpack` v2 fixture) in an isolated preactivation candidate branch/worktree so `master` stays 100% `just check-release-policy`-clean until owner approval.

- [ ] T029 [P] [US5] Add release-mode benchmark suite `crates/tamil-spell/tests/bench_smoke.rs` measuring pinned pack-free, mounted real-`.tlpack`, and adversarial corpora (`SC-005`: `spell_check_word < 0.5 ms` p95, `spell_suggest < 5 ms` p95, `spell_check_text >= 500` words/s) and wire `tools/generate_spell_golden.py --check` into `tools/tasks.py` (`check-unicode`)
- [ ] T030 [US5] Create isolated preactivation candidate worktree (matching `024-tamil-tokenize`, `025-tamil-punarchi`, `026-tamil-morph` workflow) and wire `tamil-spell = { workspace = true }` into `crates/tamil-toolkit/Cargo.toml`, exposing `pub use tamil_spell as spell;` and typed dispatcher ops `spell_check_word`, `spell_suggest`, `spell_check_valimigum`, `spell_check_text` in `crates/tamil-toolkit/src/spell_dispatch.rs` (borrowing one `RwLock<PackRegistry>` read guard per request and rejecting unknown JSON keys)
- [ ] T031 [P] [US5] Add `tamil-toolkit spell check-word|suggest|valimigum|check` subcommands in `crates/tamil-toolkit/src/bin/tamil-toolkit/` and CLI integration tests in `crates/tamil-toolkit/tests/spell_cli.rs`
- [ ] T032 [P] [US5] Add thin typed Python wrappers & stubs (`spell_check_word`, `spell_suggest`, `spell_check_valimigum`, `spell_check_text`) in `bindings/python/python/tamil_toolkit/{__init__.py,__init__.pyi}` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/python/tests/test_golden.py`
- [ ] T033 [P] [US5] Add thin typed JS/TS WASM wrappers (`spellCheckWord`, `spellSuggest`, `spellCheckValimigum`, `spellCheckText`) identically in `bindings/js-wasm/src/{api.ts,index.ts,web.ts}` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/js-wasm/tests/golden.test.ts`
- [ ] T034 [P] [US5] Add thin typed Dart wrappers (`spellCheckWord`, `spellSuggest`, `spellCheckValimigum`, `spellCheckText`) in `bindings/dart-flutter/lib/tamil_toolkit.dart` and real-`.tlpack` isolated setup/teardown parity tests in `bindings/dart-flutter/test/golden_test.dart`
- [ ] T035 [US5] Run full preactivation verification in the candidate worktree with `$env:TAMIL_GOLDEN_INCLUDE_PLANNED = 'spell_v01.jsonl'` (`just sync-bindings`, `just check-unicode`, `just test-rust`, `just test-parity`, `just test-dart`, `bench_smoke --release`), verify executed row counts across Rust, Python, Node/Browser WASM, and Dart, and record exact benchmark & parity evidence in `docs/specs/spell-v0.1.md`, `docs/status.md`, and `CHANGELOG.md`

---

## Phase 8: Owner-Gated Activation & Release-Policy Approval (Two Separate Gates)

**Purpose**: Keep golden fixture activation and public crate publication authorization as distinct, explicitly reviewed owner decisions per Constitution Principles III and VI.

- [ ] T036 *(Owner Gate 1 — Fixture Activation)* Upon explicit owner review of `tests/golden/spell_v01.jsonl` and preactivation parity evidence: promote `"spell_v01"` from `"planned"` to `"active"` in `tests/golden/manifest.json`
- [ ] T037 *(Owner Gate 2 — Public Allowlist & Distribution)* Upon explicit owner release-policy approval: add `"tamil-spell"` (Rank 4, `Apache-2.0`, `publish = ["crates-io"]`, `documentation = "https://docs.rs/tamil-spell/<version>"`) to `release-policy.toml` (after `"tamil-morph"` and before `"tamil-toolkit"`), register `lexicon/spell-*.toml` and notices in `tools/release_files.py`, add `"tamil-spell"` to `.github/workflows/publish-crate.yml`, run `just sync-release-files`, and pass `just check-release-policy`, `just agent-pre-stop-gate`, `just test-dart`, and isolated `default`-profile archive consumer checks

---

## Dependencies & Execution Order

- **Phase 1 (Setup)**: `T001` → `T002` (Rank 1 extraction + `tamil-translit` non-regression) can run in parallel with authoring `T003`, `T004`, `T005` (`lexicon/spell-*.toml`); `T006` completes setup.
- **Phase 2 (Foundational)**: `T007` (`build.rs`) and `T008`–`T011` (`types.rs`, `tables.rs`, golden tool, test harness) unblock all user stories.
- **User Stories (Phases 3–6)**:
  - `US1` (Phase 3: lexicon-free orthography/phonotactics + weighted Tamil edit distance) is the standalone MVP.
  - `US2` (Phase 4: lexicon/morph-backed *Mayangoli* checking & weighted suggestions) builds on `US1`.
  - `US3` (Phase 5: *Valimigum / Valimigaa* linter) depends only on Phase 2 and can run in parallel with `US2`!
  - `US4` (Phase 6: unified `spell_check_text` + 10,000-case properties) integrates `US1`–`US3`.
- **Phase 7 (`US5` Benchmarks & Preactivation Candidate)**: Runs in an isolated candidate worktree (`T030` then parallel `T031`–`T034`, then `T035`).
- **Phase 8 (`T036`, `T037`)**: Two separate owner-gated reviews for golden activation vs. public allowlist/publication.
