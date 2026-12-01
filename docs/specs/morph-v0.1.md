# Morphology v0.1 Specification (`tamil-morph` — `senthamizh-v1`)

**Status**: `specified` (Phase 11 planning complete & audited by Sol 6.2 Medium on `2026-12-01`; golden suite `tests/golden/morph_v01.jsonl` starts `"planned"` pending implementation, preactivation parity via `TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl`, and owner-gated activation).

**Canonical SpecKit Package**:
- Feature Specification: [specs/026-tamil-morph/spec.md](../../specs/026-tamil-morph/spec.md)
- Linguistic & Architectural Research: [specs/026-tamil-morph/research.md](../../specs/026-tamil-morph/research.md)
- Data Model, Alignment & Ranking: [specs/026-tamil-morph/data-model.md](../../specs/026-tamil-morph/data-model.md)
- Interface Contracts: [specs/026-tamil-morph/contracts/morph.md](../../specs/026-tamil-morph/contracts/morph.md)
- Implementation Plan: [specs/026-tamil-morph/plan.md](../../specs/026-tamil-morph/plan.md)
- Quickstart Validation: [specs/026-tamil-morph/quickstart.md](../../specs/026-tamil-morph/quickstart.md)
- Task Breakdown: [specs/026-tamil-morph/tasks.md](../../specs/026-tamil-morph/tasks.md)

---

## Scope & Architectural Guarantees

1. **Rank 3 Acyclic Crate (`crates/tamil-morph`)**:
   - `#![forbid(unsafe_code)]`, pure **Apache-2.0**, zero runtime file I/O, zero embedded third-party/CC-BY-SA/unresolved dictionary bytes.
   - Depends strictly on lower-rank crates: `tamil-core` (Rank 0), `tamil-norm` (Rank 1), `tamil-punarchi` (Rank 2), and `tamil-lexicon` (Rank 2). Never depends on `tamil-tokenize`.
2. **Named Grammar Profile (`senthamizh-v1`)**:
   - Defined as the **shared written literary Tamil baseline** across Tamil Nadu (TN) and Sri Lanka (SL) with individually sourced TN and SL witnesses (including literary pronouns `நீர்/உம்`, `தாம்/தம்`, and explicitly marked `analysis_only = true` classical forms such as `நின்`, `நும்`, `-ஏம்`, `-அர்`).
   - Colloquial/spoken *Koduntamizh* allomorphs (e.g., `-றேன்`, `-க்கிட்டேன்`, `-ல`, `-கிட்ட`) are explicitly out of scope for `senthamizh-v1` and deferred to Phase 15 (`tamil-dialect`, Rank 4).
3. **Exact Graul 7-Class ↔ Madras 12-Class Verb Crosswalk & Construction Model**:
   - Canonical **Graul 7-class** (`1`–`7`) mapped 1-to-1 onto the **University of Madras *Tamil Lexicon* 12-class table** (`1a→1` `செய்`, `1c→2` `ஆள்`, `1b→3` `கொல்`, `2→4` `அறி`, `3→5` `ஆக்கு`/`வாங்கு`, `4→6` `விடு`, `5a_nn→7` `உண்`, `5a_n→8` `தின்`, `5c→9` `கேள்`, `5b→10` `கல்`, `6→11` `படி`, `7→12` `நட`), with irregular roots (`நில்`, `வா`, `தா`, `போ`, `ஆகு`, `சொல்`, `காண்`, `சா`, `வே`, `நொ`, Madras `13`) carrying independent principal parts.
   - Coarse `1`–`7` pack tags from `LexiconStore` are treated as class-family evidence (`sub_class: None`, `madras_class: None`) until resolved; dual-paradigm verbs (`தீர்`, `சேர்`) preserve ambiguity.
   - Construction-specific verbal model (`VerbalConstruction`) separates `simple_finite` (including `-கின்றன`/`-க்கின்றன` and finite neuter future `-உம்`), `periphrastic_negative_villai` (`tense = None`), `periphrastic_negative_maattu`, `neuter_negative_aatu`, `non_finite` (including `-ஆவிட்டால்`), `participial_noun` (weak `-ப்-` vs neuter `-வ்-` + outer case/clitics), `imperative`, `optative`, `modal_aaku`, `defective` (`உள்ளது`/`இல்லை`/`வேண்டும்`/`வேண்டாம்`), and complement-licensed `auxiliary_chain` (`<= 2` non-final links).
4. **Exact Morpheme Alignment & Hyphenation Break Projection**:
   - All `MorphemeSegment` coordinates are half-open `[start, end)` in normalized NFC byte and written-unit space, with `fused_left`/`fused_right` flags on uyirmei-fused boundary units and zero-width anchors (`start == end`) for deletions.
   - `morph_split_compound` separates underlying constituent reconstructions (`கல் + அடி` from `கல்லடி`) from clean original-surface break positions (`projectable_break: bool`, `break_byte`, `break_unit`) for Phase 12 compound-aware hyphenation (`left_min = 3, right_min = 3`).
5. **Independent Additive Features & `pg_tamil` FTS Readiness**:
   - **Always-on**: feature-invariant `morph_stem` (`--no-default-features`).
   - **Independent additive features**: `analyze`, `compound`, `generate` (`default = ["analyze", "compound"]`).
   - `extensions/pg_tamil/Cargo.toml` consumes `tamil-morph` with `default-features = false`, pinning `(profile, lexicon_manifest_sha256)` between index and query paths and honoring PostgreSQL text-search dictionary return semantics (lexeme vs. stopword `[]` vs. `NULL`).
6. **Shared Work Budgets & Governance**:
   - Input cap `<= 256` UTF-8 bytes; shared work limits (`512` chart states, `64` inverse proposals, `64` `punarchi_join` calls, `64` lexicon lookups, `<= 3` clitics, `<= 2` auxiliaries, `<= 4` compound depth) with explicit `truncated: bool` disclosure.
   - Preserves `ZWJ` (`U+200D`) and `ZWNJ` (`U+200C`) verbatim; supports Grantha-bearing literary Tamil words (`ஸ, ஷ, ஜ, ஹ, க்ஷ, ஸ்ரீ`).
   - Observed pinned-corpus benchmarks (pack-free, mounted-pack, adversarial) will be recorded here prior to owner-gated activation.

## Primary Linguistic Sources

- ***Nannūl*** (*Pavananti Munivar*): *Eḻuttatikāram* (`93–94`, `102–108`, `136`, `151–257` via `crates/tamil-punarchi` — A. Thamodaran 1999 Critical Edition & Āṟumuka Nāvalar *Kāṇṭikaiyurai*), *Padaviyal* (`128–145`), *Collatikāram* *Peyariyal* / *Vēṟṟumaiyiyal* (`290–319`) & *Viṉaiyiyal* (`320–351`).
- **Karl Graul (1855)**, *Outline of Tamil Grammar* (reproduced in J. P. Fabricius, *Tamil and English Dictionary*, 4th ed., Tranquebar, 1972, Preface) & **A. H. Arden (1942)**, *A Progressive Grammar of the Tamil Language* (5th ed., CLS Madras).
- **University of Madras**, *Tamil Lexicon* (1924–1936), Conjugation Table (Classes `1`–`12` + `13` Irregulars).
- **Thomas Lehmann (1993)**, *A Grammar of Modern Tamil* (2nd ed., Pondicherry Institute of Linguistics and Culture, `§§1.1–1.62`, `§§2.54–2.81`, `§§3.8–3.48`).
- **ThamizhiMorph** (K. Sarveswaran, G. Dias & M. Butt, 2021, *Machine Translation*, Springer) — computational Tamil paradigm reference & SL literary parity cross-check.
