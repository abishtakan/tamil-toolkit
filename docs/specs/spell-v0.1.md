# Spellcheck & Valimigum v0.1 Specification (`tamil-spell` — `senthamizh-v1`)

**Status**: Specified and planned (`specs/027-tamil-spell`). `crates/tamil-spell` remains unscaffolded until Phase 1 implementation begins. Golden suite `tests/golden/spell_v01.jsonl` will start as `"planned"`, with preactivation multi-runtime parity and separate owner-gated activation and release-policy approval.

**Canonical SpecKit Package**:
- Feature Specification: [specs/027-tamil-spell/spec.md](../../specs/027-tamil-spell/spec.md)
- Linguistic & Architectural Research: [specs/027-tamil-spell/research.md](../../specs/027-tamil-spell/research.md)
- Data Model, Ranking & Work Budgets: [specs/027-tamil-spell/data-model.md](../../specs/027-tamil-spell/data-model.md)
- Interface Contracts: [specs/027-tamil-spell/contracts/spell.md](../../specs/027-tamil-spell/contracts/spell.md)
- Implementation Plan: [specs/027-tamil-spell/plan.md](../../specs/027-tamil-spell/plan.md)
- Quickstart Validation: [specs/027-tamil-spell/quickstart.md](../../specs/027-tamil-spell/quickstart.md)
- Task Breakdown: [specs/027-tamil-spell/tasks.md](../../specs/027-tamil-spell/tasks.md)

---

## Scope & Architectural Guarantees

1. **Rank 4 Acyclic Crate (`crates/tamil-spell`) + Narrow Rank 1 Extraction (`tamil-norm::mayangoli`)**:
   - `#![forbid(unsafe_code)]`, pure **Apache-2.0**, zero runtime file I/O, zero embedded third-party/CC-BY-SA/unresolved dictionary bytes.
   - `crates/tamil-spell` depends strictly on lower-rank crates: `tamil-core` (Rank 0), `tamil-norm` (Rank 1), `tamil-tokenize` (Rank 2), `tamil-punarchi` (Rank 2), `tamil-lexicon` (Rank 2), and `tamil-morph` (Rank 3).
   - Pure *Mayangoli* confusion sets (`ல/ள/ழ`, `ன/ண`, `ர/ற`, geminates `ன்ன/ண்ண` & `ல்ல/ள்ள`) and homorganic/positional lock predicates (`ந்த`, `ண்ட`, `ன்ற`, `ற்ற`, word-initial/final locks) are lifted into `crates/tamil-norm/src/mayangoli.rs` (Rank 1) so `tamil-translit` (Rank 2) and `tamil-spell` (Rank 4) share a single source of truth without violating the Rank DAG.
2. **Honest Lexical Scope — Dictionary Absence Is Not an Error**:
   - Five explicit word verdicts: `valid`, `orthographic_error`, `likely_misspelling`, `unknown`, and `skipped`.
   - Provable Unicode defects (via `tamil-norm::repair_tamil_text` with `strip_zero_width = false`) and declarative Tamil phonotactic violations (`ழ்ழ`, `ர்ர`, non-homorganic nasal+stop `ன்ட`/`ண்ற`/`ன்த`, illegal native initials `ண/ன/ற/ள/ழ`, standalone final Vallinam) are diagnosed even with `lexicon = None`.
   - Phonotactically well-formed words absent from mounted packs (proper nouns, neologisms, unmounted regional TN/SL terms, or pack-free execution) report `unknown` — never falsely flagged as misspelled.
   - Modern Grantha loanwords (`ஸ, ஷ, ஜ, ஹ, க்ஷ, ஸ்ரீ`) and modern initial `ர`/`ல`/`ட` words are permitted cleanly.
3. **Morphology-Aware Attestation & Integer Weighted Tamil Edit Distance**:
   - Inflected words and compounds are attested via `tamil-morph` ONLY when backed by `LexiconVerified`, `ClosedClass`, `CuratedVerbTable`, or `all_lexicon_verified` compound splits (never bare `RuleInferred` or `Passthrough`).
   - Suggestion ranking uses exact integer (`u32`, scaled by `100`, zero floats) weighted Damerau-Levenshtein distance over `tamil_core::Letters` written units (`lexicon/spell-weights.toml`), combining *Mayangoli* folded FST lookup, inflected stem recovery via `tamil_morph::morph_generate`, and bounded `LexiconStore::fuzzy_search`.
   - Real-word *Mayangoli* near-homophones (`அரை ↔ அறை`, `மனம் ↔ மணம்`, `பழம் ↔ பலம்`, `வலி ↔ வளி ↔ வழி`) are never marked misspelled; they are exposed via opt-in `include_confusables = true`.
4. **Unambiguous *Valimigum / Valimigaa* Boundary Linting (Phase 16a vs. Phase 16b)**:
   - Covers 11 unambiguous *Valimigum* rule families and 12 unambiguous *Valimigaa* rule families declaratively in `lexicon/spell-valimigum.toml`, combining `tamil-tokenize`, `tamil-morph`, and `tamil-punarchi::classify_ugaram`.
   - Distinguishes overt Case 2 accusative `-ஐ` (`நூலைப் படி`) from bare lexical `-ஐ` nouns (`மலை பெரிது`, `குதிரை பாய்ந்தது`), infinitive `-அ` (`படிக்கச் சென்றான்`) from *peyarecham* `-அ` (`படித்த புத்தகம்`), and *Vanthodar* *vinaiyecham* (`படித்துப் பார்த்தான்`) from *Menthodar*/*Idaithodar* *vinaiyecham* (`வந்து சென்றான்`, `செய்து காட்டினான்`).
   - Suppresses high-confidence diagnostics on structurally ambiguous bare compounds (*Vinait-thogai* vs. *Vetrumait-thogai*, deferred to Phase 16b) and across punctuation, abbreviations (`திரு.`), sentence boundaries, joiners, and Grantha right initials.
5. **Coarse Additive Features & Bounded Work Budgets**:
   - Features: `default = ["spelling", "valimigum"]`, with `spelling` and `valimigum` independently compilable.
   - Hard input caps (`<= 256` UTF-8 bytes per word; `<= 65,536` UTF-8 bytes per document) and shared deterministic work budgets with explicit `truncated: bool` disclosure; verbatim `ZWJ`/`ZWNJ` preservation.

## Primary Linguistic Sources

- ***Nannūl*** (*Pavananti Munivar*): *Eḻuttatikāram* Sutras `102–108` (*Mozhi-muthal* / *Mozhi-eetru*), `110–120` (*Meymmayakkam* homorganic clusters & non-gemination of `ர, ழ`), `152`, `163`, `165–183`, `195`, `204–239`, `249` (*Valimigum / Valimigaa* *Punarchi*) — A. Thamodaran (1999) Critical Edition & Āṟumuka Nāvalar *Kāṇṭikaiyurai*.
- ***Tolkāppiyam*** *Eḻuttatikāram* (`30`, *Meymmayakkam* non-gemination of `ர, ழ`).
- **Tamil Nadu State Board (*Samacheer Kalvi*) Tamil *Ilakkanam*** (Classes 8–10, *Valimigum Idangal* & *Valimigaa Idangal* standard syllabus).
- **A. K. Paranthamanar (1955/2008)**, *Nalla Tamil Ezhutha Vendumaa?* (*Valimigum / Valimigaa* & *Mayangoli* orthography chapters).
- **Thomas Lehmann (1993)**, *A Grammar of Modern Tamil* (2nd ed., Pondicherry Institute of Linguistics and Culture, `§1.5` morphophonemics & *Vallinam* doubling).
- **Sri Lanka Ministry of Education**, *Tamil Language & Literature* G.C.E. O/L & A/L Grammar (Āṟumuka Nāvalar-aligned *Puṇarcci* & *Valimigum / Valimigaa* standards).
