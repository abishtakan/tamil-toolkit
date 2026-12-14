# Research: Tamil Spellchecker & Valimigum Linter (`tamil-spell` — `senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Date**: 2026-12-13 | **Phase**: Phase 16 (`tamil-spell`, Rank 4) + Narrow `tamil-norm::mayangoli` (Rank 1)

This document resolves all architectural, algorithmic, and linguistic questions ahead of Phase 1 data modeling and interface design, pinning every grammatical rule to primary Tamil grammar sources and existing verified crate APIs.

---

## 1. Narrow `tamil-norm::mayangoli` Extraction (Rank 1)

- **Decision**: Extract ONLY pure *Mayangoli* confusion sets, homorganic cluster locks, geminate pairs, and native positional lock predicates into `crates/tamil-norm/src/mayangoli.rs` (`pub mod mayangoli;` on `tamil-norm`, Rank 1, `#![forbid(unsafe_code)]`). Keep IME preview candidate ordering, 4-slot truncation, and `transliterate_suggest` caps in `crates/tamil-translit` (Rank 2), and keep lexicon-weighted edit distance, inflected recovery, and suggestion ranking in `crates/tamil-spell` (Rank 4).
- **Rationale**:
  - `ROADMAP.md` (lines 16, 119) mandates this exact boundary so `tamil-translit` (Rank 2) and `tamil-spell` (Rank 4) share a single source of truth without violating strict Rank DAG acyclicity (`Rank(dep) < Rank(dependent)`).
  - Inspecting `crates/tamil-translit/src/lib.rs:695-808` shows four exact shared linguistic primitives currently hardcoded in `mayangoli_variants`:
    1. **Homorganic locked clusters** (never mutated by *Mayangoli* substitution): `ந்த` (`\u{0BA8}\u{0BCD}\u{0BA4}`), `ண்ட` (`\u{0BA3}\u{0BCD}\u{0B9F}`), `ன்ற` (`\u{0BA9}\u{0BCD}\u{0BB1}`), and geminate `ற்ற` (`\u{0BB1}\u{0BCD}\u{0BB1}`).
    2. **Paired geminate confusion units** (non-initial; must swap atomically as a geminate pair, never half-mutated): `ன்ன` ↔ `ண்ண`, `ல்ல` ↔ `ள்ள` (note: `ழ்` and `ர்` NEVER geminate in native Tamil per *Nannūl* Sutra 117 / *Tolkāppiyam Eḻuttatikāram* 30).
    3. **Single-consonant *Mayangoli* confusion groups** (preserving vowel sign):
       - Lateral/approximant group (`MayangoliGroup::Lateral`): `ல` (`U+0BB2`), `ள` (`U+0BB3`), `ழ` (`U+0BB4`).
       - Nasal group (`MayangoliGroup::Nasal`): `ன` (`U+0BA9`), `ண` (`U+0BA3`) — plus dental `ந` (`U+0BA8`) tracked as a contextual dental nasal (locked word-initially and before `த`, while non-homorganic medial `ந` confusions are handled as phonotactic/cognate edits rather than unrestricted free swaps).
       - Rhotic/trill group (`MayangoliGroup::Rhotic`): `ர` (`U+0BB0`), `ற` (`U+0BB1`) — respecting `ற்` non-finality (*Nannūl* 107) and non-initial `ற`.
    4. **Word-initial positional lock**: Native Tamil forbids word-initial `ண`, `ன`, `ற`, `ள`, `ழ` (*Nannūl* 102–106), so `mayangoli` never proposes `ண-`/`ன-`/`ற-`/`ள-`/`ழ-` at word start.
  - Extracting these pure lookup functions (`mayangoli_group(base: char)`, `are_mayangoli_confusables(a: char, b: char)`, `is_homorganic_locked_cluster(c1: char, c2: char)`, `geminate_mayangoli_alternatives(c: char)`, `single_mayangoli_alternatives(c: char, at_word_start: bool, is_pulli: bool)`) lets `tamil-translit` simplify `mayangoli_variants()` while keeping 100% byte-identical output on all active `translit_v01.jsonl` vectors.
- **Alternatives considered**:
  - *Move entire `mayangoli_variants` generator into `tamil-norm`*: Rejected — couples IME preview ordering preferences (e.g., `ல→ழ→ள` for uyirmei vs. `ல்→ள்→ழ்` for pure mei, 4-slot cap) to Rank 1 normalization and violates `ROADMAP.md` Rule 4.
  - *Duplicate confusion tables inside `tamil-spell`*: Rejected — violates Single Source of Truth and invites drift between IME suggestions and spellcheck.

---

## 2. Provable Orthographic & Phonotactic Error Taxonomy (Lexicon-Free Layer)

- **Decision**: Separate provable structural/phonotactic defects (`SpellVerdict::OrthographicError`, detectable even with `lexicon = None`) from lexical unattestation (`SpellVerdict::Unknown` vs. `SpellVerdict::LikelyMisspelling`).
- **Rationale**:
  - `ROADMAP.md` (lines 153, 175) states explicitly: *"dictionary absence alone is not a spelling error."*
  - Provable orthographic defects fall into two strictly bounded categories:
    1. **Unicode encoding defects** (reusing `tamil-norm::repair_tamil_text` with `RepairOptions { strip_zero_width: false, .. }` — NEVER stripping `ZWJ`/`ZWNJ`!):
       - `duplicate_pulli`: consecutive `U+0BCD` (`\u{0BCD}\u{0BCD}`).
       - `visual_left_kombu`: visually misordered left-side vowel signs (`\u{0BC6}`, `\u{0BC7}`, `\u{0BC8}`) placed before their consonant.
       - `invalid_combining_sequence`: detached/dangling Tamil vowel sign with no base consonant.
    2. **Declarative Tamil phonotactic violations** (`lexicon/spell-phonotactics.toml`, sourced to *Nannūl* *Eḻuttatikāram* 102–108, 110–120):
       - `illegal_gemination_zha`: `ழ்` + `ழ`-series (`ழ்ழ`, `ழ்ழி`, etc.) — *Nannūl* 117 (`ர, ழ` never double/geminate).
       - `illegal_gemination_ra`: `ர்` + `ர`-series (`ர்ர`, `ர்ரி`, etc.) — *Nannūl* 117 (`ர, ழ` never geminate).
       - `non_homorganic_nasal_stop`: nasal *mei* followed by an incompatible native Vallinam stop within a single word:
         - `ன்` + `ட`-series → suggests `ண்ட` (retroflex homorganic lock, *Nannūl* 110–116)
         - `ன்` + `த`-series → suggests `ந்த` (dental homorganic lock, except when `tamil-morph` / `tamil-punarchi` attests an overt compound boundary like `பொன் + தாமரை` → `பொற்றாமரை` / `பொன்தாமரை`? Note: in classical/modern Tamil, `ன்+த` inside a simple non-compound word is an error; when `lexicon` is mounted, check `morph_split_compound` before flagging `ன்+த` / `ண்+த` across a verified compound seam!)
         - `ண்` + `ற`-series → suggests `ன்ற` (alveolar homorganic lock)
         - `ண்` + `த`-series → suggests `ந்த` (unless verified compound seam like `மண் + தரை`)
         - `ந்` + `ட`-series → suggests `ண்ட`
         - `ந்` + `ற`-series → suggests `ன்ற`
       - `illegal_word_initial_consonant`: native Tamil word starting with `ண`, `ன`, `ற`, `ள`, `ழ` (*Nannūl* 102–106; e.g., `னான்` → `நான்`, `ளட்சம்` → `லட்சம்`, `றாமன்` → `ராமன்`). Crucially, modern Tamil DOES allow initial `ர-` (`ரயில்`, `ராமன்`), initial `ல-` (`லட்சம்`, `லாரி`), initial `ட-` (`டாக்டர்`, `டெல்லி`), and all Grantha consonants (`ஸ, ஷ, ஜ, ஹ, க்ஷ, ஸ்ரீ`) — so those are explicitly PERMITTED in `senthamizh-v1`!
       - `illegal_word_final_vallinam`: standalone Tamil word ending in pure Vallinam *mei* (`க்`, `ச்`, `ட்`, `த்`, `ப்`, `ற்`) or `ங்` (*Nannūl* 107 permits only `ஞ, ண, ந, ம, ன, ய, ர, ல, வ, ழ, ள`). In `spell_check_text`, a trailing `க்/ச்/த்/ப்` followed by a whitespace-separated Vallinam-initial word is routed to the *Valimigum* engine instead of being flagged here! (Also exempts attested loan/transliterated abbreviations if present in a mounted lexicon, e.g., `பேஸ்புக்` when attested in `LexiconStore`.)
- **Alternatives considered**:
  - *Enforce strict classical Nannūl 102–108 banning initial `ர`/`ல`/`ட` and Grantha*: Rejected — causes massive false positives on modern standard literary prose (`ரயில்`, `லட்சம்`, `புஸ்தகம்`, `ராஜா`, `ஜனவரி`).

---

## 3. Integer Weighted Tamil Written-Unit Edit Distance

- **Decision**: Compute Damerau-Levenshtein edit distance over NFC `tamil_core::Letters` written units using fixed integer costs (`u32`, scaled by `100`, max edit budget `MAX_WEIGHTED_EDIT_COST = 200`, i.e., `2.00` standard unit edits) stored declaratively in `lexicon/spell-weights.toml`.
- **Rationale**:
  - Integer `u32` costs guarantee 100% bit-for-bit deterministic ranking across x86_64, ARM64, and `wasm32` with zero floating-point rounding drift.
  - Written-unit granularity (`tamil_core::Letters`) treats `கா` (`க + ா`) as ONE Tamil letter rather than two raw Unicode scalars, preventing multi-byte/vowel-sign distortions.
  - Cost tiers (per single written-unit transition):
    - `0`: Exact written-unit equality.
    - `25`: *Mayangoli* consonant substitution with identical vowel (or both pure *mei*) using `tamil_norm::mayangoli::are_mayangoli_confusables` (`ல/ள/ழ`, `ன/ண`, `ர/ற`).
    - `40`: Homorganic nasal/stop or *Ina Ezhuthu* cognate consonant swap (`tamil_core::are_cognates`: `க்↔ங்`, `ச்↔ஞ்`, `ட்↔ண்`, `த்↔ந்`, `ப்↔ம்`, `ற்↔ன்`, plus `ந↔ன` dental/alveolar nasal confusion) with identical vowel.
    - `45`: Same base consonant, *kuril ↔ nedil* cognate vowel length swap (`tamil_core::are_cognates` on `Uyir`: `அ↔ஆ`, `இ↔ஈ`, `உ↔ஊ`, `எ↔ஏ`, `ஒ↔ஓ`, e.g., `க ↔ கா`, `கி ↔ கீ`, `கு ↔ கூ`) or standalone vowel length swap.
    - `50`: Same base consonant, missing/extra *pulli* (`க ↔ க்`, `ம ↔ ம்` — inherent `அ` vs. pure consonant).
    - `65`: Same base consonant, different non-cognate vowel (`கா ↔ கி`), OR *Mayangoli* consonant swap combined with *kuril/nedil* length difference (`ல ↔ ளா` = `25 + 45 = 70`).
    - `75`: Adjacent Tamil written-unit transposition (Damerau swap of `units[i]` and `units[i+1]`).
    - `100`: Unrelated written-unit substitution, insertion, or deletion.
  - Because `LexiconStore::fuzzy_search` operates at Unicode scalar Damerau-Levenshtein distance `1..=2`, combining:
    1. Direct `tamil-norm::mayangoli` + `LexiconStore` folded lookup (`QueryScope { folded: true, .. }` — zero-overhead exact FST match on `TMLPACK2` folded index even when a word has 2–3 *Mayangoli* errors simultaneously!),
    2. Single-unit *kuril/nedil* & *pulli* neighbor probes,
    3. `LexiconStore::fuzzy_search(word, 2, ...)` (bounded by `MAX_FUZZY_CANDIDATES = 64`),
    and re-scoring ALL gathered candidates with the exact integer weighted Tamil written-unit distance gives both high recall AND linguistically accurate ranking!
- **Alternatives considered**:
  - *Raw scalar Levenshtein distance*: Rejected — assigns equal cost to `ல→ள` and `ல→ப`, and penalizes two-scalar vowel signs (`கொ → கோ` vs `க → கா`) inconsistently.
  - *Floating-point probability weights*: Rejected — non-deterministic tie-breaks across runtimes and lacks an approved corpus frequency table in Apache-2.0.

---

## 4. Morphology-Aware Word Validation & Inflected Misspelling Recovery

- **Decision**: Reuse `tamil-morph` (Rank 3) directly for both (a) validating inflected/compound words and (b) recovering suggestions when a misspelling occurs in the stem of an inflected word.
- **Rationale**:
  - **Attestation pipeline for `spell_check_word`**:
    1. Exact NFC lookup in `LexiconStore` (`QueryScope { folded: false, .. }`) → `WordAttestation::LexiconExact` (if headword matches) or `WordAttestation::LexiconVariant` (if variant form matches).
    2. Closed-class / curated tables check (`tamil_morph::tables::{curated_verbs, defective_verbs, pronoun, protected_root}` + `tamil_punarchi::tables::CLOSED_CLASSES` + *Valimigum* closed-class particles) → `WordAttestation::ClosedClass` or `WordAttestation::CuratedVerb`.
    3. Morphological analysis via `tamil_morph::morph_analyze(word, &AnalyzeOptions::default(), lexicon)`: accepted as `WordAttestation::MorphInflected` **ONLY IF** at least one returned analysis has `stem_source` in `{LexiconVerified, ClosedClass, CuratedVerbTable}`. Crucially, `StemSource::RuleInferred` or `StemSource::Passthrough` MUST NOT count as attestation — otherwise every misspelled word with `-இல்` or `-கள்` (like `வனக்கத்தில்`) would falsely look valid!
    4. Compound splitting via `tamil_morph::morph_split_compound(word, &CompoundOptions::default(), lexicon)`: accepted as `WordAttestation::MorphCompound` **ONLY IF** `lexicon.is_some()` and at least one split has `all_lexicon_verified == true`.
  - **Inflected misspelling recovery** (when step 1–4 fail and `lexicon.is_some()`):
    - Call `tamil_morph::morph_analyze` / `tamil_morph::morph_stem` to inspect `RuleInferred` stem + stripped grammatical features (e.g., `வனக்கத்தில்` → inferred stem `வனக்கம்`, `noun`, `singular`, `locative`; `வீடில்` → inferred stem `வீடு`, `noun`, `singular`, `locative`).
    - Look up *Mayangoli*-folded / fuzzy stem candidates in `LexiconStore` (`வனக்கம்` → `வணக்கம்`; `பழன்` → `பழம்`).
    - Re-synthesize the canonical inflected surface using `tamil_morph::morph_generate` (`வணக்கம்` + `locative` → `வணக்கத்தில்`; `வீடு` + `locative` → `வீட்டில்`!) and verify the synthesized form passes `morph_analyze` with `LexiconVerified`!
    - Look how awesome that is: it catches BOTH *Mayangoli* stem typos inside inflected words (`வனக்கத்தில்` → `வணக்கத்தில்`) AND missing oblique doubling errors (`வீடில்` → `வீட்டில்`, `மரதில்` → `மரத்தில்`) using the exact `tamil-morph` generator we just built!

---

## 5. Sourced *Valimigum / Valimigaa Idangal* Rule Register (Phase 16a — `senthamizh-v1`)

- **Decision**: Encode unambiguous literary *Valimigum* (mandatory doubling before native `க, ச, த, ப`) and *Valimigaa* (mandatory non-doubling) rules declaratively in `lexicon/spell-valimigum.toml`, backed by `tamil-tokenize`, `tamil-morph`, and `tamil-punarchi`, with strict ambiguity suppression for Phase 16b syntactic compounds.
- **Primary Sources**:
  1. ***Nannūl*** (*Pavananti Munivar*): *Eḻuttatikāram* Sutras `152`, `163`, `165–183`, `195`, `204–239`, `249` (A. Thamodaran 1999 Critical Edition & Āṟumuka Nāvalar *Kāṇṭikaiyurai*, already audited in `crates/tamil-punarchi`).
  2. **Tamil Nadu State Board (*Samacheer Kalvi*) Tamil *Ilakkanam*** (Classes 8–10, *Valimigum Idangal* & *Valimigaa Idangal* standard syllabus).
  3. **A. K. Paranthamanar (1955/2008)**, *Nalla Tamil Ezhutha Vendumaa?* (Chapters on *Valimigum / Valimigaa Idangal*).
  4. **Thomas Lehmann (1993)**, *A Grammar of Modern Tamil* (2nd ed., PILC, `§1.5` Morphophonemic rules & *Vallinam* doubling).
  5. **Sri Lanka Ministry of Education**, *Tamil Language & Literature* G.C.E. O/L & A/L Grammar (*Puṇarcci* & *Valimigum / Valimigaa* aligned with Āṟumuka Nāvalar).

### 5.1 Unambiguous *Valimigum* Rules (`polarity = "valimigum"`, doubling REQUIRED before `க/ச/த/ப`)

| Rule ID | Trigger Condition | Examples (Corrected) | Primary Source |
| :--- | :--- | :--- | :--- |
| `valimigum_demonstrative_interrogative_adj` | Closed-class demonstrative/interrogative adjectives: `அந்த`, `இந்த`, `எந்த` | `அந்தப் பையன்`, `இந்தக் கடை`, `எந்தத் தமிழ்` | Nannūl 163; TN Class 9; Lehmann §1.5 |
| `valimigum_locative_manner_adverbs` | Closed-class demonstratives/interrogatives: `அங்கு`, `இங்கு`, `எங்கு`, `ஆங்கு`, `ஈங்கு`, `யாங்கு`, `அப்படி`, `இப்படி`, `எப்படி` | `அங்குச் சென்றான்`, `இப்படிப் பேசினான்`, `எப்படிக் கேட்டாய்` | Nannūl 181; TN Class 9 |
| `valimigum_case2_accusative_viri` | `tamil-morph` confirms overt Case 2 (`case = accusative`, `case_number = 2`, NOT bare lexical `-ஐ` noun!) | `நூலைப் படி`, `படத்தைப் பார்த்தான்`, `அவனைக் கண்டேன்`, `என்னைப் பார்` | Nannūl 165; TN Class 9; Lehmann §1.5 |
| `valimigum_case4_dative_viri` | `tamil-morph` confirms overt Case 4 (`case = dative`, `case_number = 4`) | `வீட்டுக்குப் போனான்`, `எனக்குக் கொடு`, `உமக்குக் கொடுத்தேன்`, `மரத்திற்குத் தண்ணீர்` | Nannūl 165, 249; TN Class 9 |
| `valimigum_infinitive` | `tamil-morph` confirms unambiguous `mood = infinitive` (`-அ`) | `படிக்கச் சென்றான்`, `பார்க்கப் போனேன்`, `எழுதத் தொடங்கினான்` | Nannūl 165; TN Class 9; Lehmann §1.5 |
| `valimigum_igara_vinaiyecham` | `tamil-morph` confirms unambiguous `mood = vinaiyecham` ending in vowel `இ` | `தேடிப் பார்த்தான்`, `பாடிக் காட்டினான்`, `எழுதிக் கொடுத்தான்`, `ஓடிப் போனான்` | TN Class 9; Paranthamanar |
| `valimigum_vanthodar_vinaiyecham` | `tamil-morph` confirms unambiguous `mood = vinaiyecham` AND `tamil-punarchi::classify_ugaram(left) == UgaramClass::Vanthodar` | `படித்துப் பார்த்தான்`, `கேட்டுக் கொண்டான்`, `எடுத்துச் சென்றான்`, `பார்த்துப் பேசு`, `கற்றுக் கொடு` | TN Class 9; Nannūl 183 |
| `valimigum_adverbial_aaka` | Word is `ஆக` or `tamil-morph` / suffix confirms adverbial `-ஆக` (`வேகமாக`, `நன்றாக`, `விரைவாக`, `தெளிவாக`, `சரியாக`) | `வேகமாகச் சென்றான்`, `நன்றாகப் படி` | TN Class 9; Lehmann §1.5 |
| `valimigum_closed_particles` | Unambiguous doubling particles/postpositions: `என`, `மிக`, `இனி`, `தனி`, `மற்ற`, `மற்றை`, `போல`, `விட`, `பற்றி`, `குறித்து`, `தவிர`, `சால`, `தவ`, `நனி` | `எனக் கூறினான்`, `மிகப் பெரிய`, `இனிப் பேசலாம்`, `தனித் தமிழ்`, `மற்றப் பாடல்கள்`, `அவரைப் போலப் பேசினான்`, `என்னை விடப் பெரியவர்`, `அது பற்றிப் பேசாதே`, `என்னைத் தவிரப் பிறர்` | TN Class 9; Paranthamanar |
| `valimigum_numerals_ettu_paththu` | Exact numerals `எட்டு`, `பத்து` | `எட்டுத் தொகை`, `பத்துப் பாட்டு`, `பத்துப் பக்கங்கள்` | Nannūl 195; TN Class 9 |
| `valimigum_eeruketta_neg_peyarecham` | `tamil-morph` / table confirms truncated negative participle (*ஈறுகெட்ட எதிர்மறைப் பெயரெச்சம்* ending in `-ஆ`, e.g., `ஓடா`, `கூடா`, `காணா`, `படிக்கா`) followed by a noun | `ஓடாக் குதிரை`, `கூடாச் சந்தை`, `காணாக் காட்சி` | TN Class 9; Nannūl 165 |

### 5.2 Unambiguous *Valimigaa* Rules (`polarity = "valimigaa"`, doubling FORBIDDEN before `க/ச/த/ப`)

| Rule ID | Trigger Condition | Examples (Forbidden → Corrected) | Primary Source |
| :--- | :--- | :--- | :--- |
| `valimigaa_demonstrative_pronouns` | Closed-class pronouns/pro-forms: `அது`, `இது`, `எது`, `அவை`, `இவை`, `எவை`, `அன்று`, `இன்று`, `என்று`, `அத்தனை`, `இத்தனை`, `எத்தனை`, `அவ்வளவு`, `இவ்வளவு`, `எவ்வளவு`, `அவ்வாறு`, `இவ்வாறு`, `எவ்வாறு`, `என்ன`, `யாது`, `யாவை` | `அதுப் பறந்தது` → `அது பறந்தது`; `அவ்வளவுப் பெரிது` → `அவ்வளவு பெரிது`; `என்னச் செய்தாய்` → `என்ன செய்தாய்` | Nannūl 176; TN Class 9 |
| `valimigaa_sila_pala` | Neuter plural quantifiers `சில`, `பல` | `சிலப் பழங்கள்` → `சில பழங்கள்`; `பலக் கடைகள்` → `பல கடைகள்` | TN Class 9; Paranthamanar |
| `valimigaa_peyarecham` | `tamil-morph` confirms unambiguous `mood = peyarecham` (affirmative `-அ` or full negative `-ஆத`, NOT truncated `-ஆ`) | `படித்தப் புத்தகம்` → `படித்த புத்தகம்`; `வந்தப் பையன்` → `வந்த பையன்`; `படிக்காதப் பாடம்` → `படிக்காத பாடம்` | Nannūl 171; TN Class 9 |
| `valimigaa_non_vanthodar_vinaiyecham` | `tamil-morph` confirms unambiguous `mood = vinaiyecham` ending in `-உ` whose `classify_ugaram` is NOT `Vanthodar` (`Menthodar`, `Idaithodar`, `UyirThodar`, `NedilThodar`, `Mutriyalugaram`) | `வந்துச் சென்றான்` → `வந்து சென்றான்`; `செய்துக் காட்டினான்` → `செய்து காட்டினான்`; `நடந்துப் போனான்` → `நடந்து போனான்` | TN Class 9; Paranthamanar |
| `valimigaa_finite_verb` | `tamil-morph` confirms unambiguous `mood = finite` (including `defective` / `periphrastic_negative_villai` / `modal_aaku`) | `படித்ததுப் போதும்` → `படித்தது போதும்`; `படிக்கவில்லைத் தம்பி` → `படிக்கவில்லை தம்பி` | Nannūl 171; TN Class 9 |
| `valimigaa_imperative_optative` | `tamil-morph` confirms unambiguous `mood = imperative` or `mood = optative` (*Viyankol* `-க`) | `வாழ்கத் தமிழ்` → `வாழ்க தமிழ்`; `வருகத் தலைவரே` → `வருக தலைவரே`; `வாக் கண்ணா` → `வா கண்ணா` | Nannūl 170–171; TN Class 9 |
| `valimigaa_interrogative_emphatic_clitics` | `tamil-morph` confirms outermost clitic in `{"ஆ", "ஏ", "ஓ"}` | `அவனாச் சொன்னான்` → `அவனா சொன்னான்`; `அவனேக் கொடுத்தான்` → `அவனே கொடுத்தான்`; `யாரோப் பேசினார்` → `யாரோ பேசினார்` | Nannūl 169, 182; TN Class 9 |
| `valimigaa_case3_case6_case8` | `tamil-morph` confirms Case 3 `-ஓடு`/`-ஒடு`, Case 6 `-அது`/`-உடைய`, or Case 8 Vocative (`-ஏ`) | `என்னோடுச் சேர்` → `என்னோடு சேர்`; `எனதுப் புத்தகம்` → `எனது புத்தகம்`; `அவனுடையக் கடை` → `அவனுடைய கடை`; `தம்பிப் படி` → `தம்பி படி` | Nannūl 171; TN Class 9 |
| `valimigaa_ezhuvai_before_finite_verb` | `left` is unambiguous nominative noun/pronoun AND `right` is unambiguous `mood = finite` verb (`எழுவாய்த் தொடர்`) | `குதிரைப் பாய்ந்தது` → `குதிரை பாய்ந்தது`; `பறவைப் பறந்தது` → `பறவை பறந்தது` | Nannūl 171; TN Class 9 |
| `valimigaa_numerals_non_doubling` | Exact numerals `ஒன்று`, `இரண்டு`, `மூன்று`, `நான்கு`, `ஐந்து`, `ஆறு`, `ஏழு`, `ஒன்பது` | `இரண்டுப் புத்தகங்கள்` → `இரண்டு புத்தகங்கள்`; `ஐந்துப் பழங்கள்` → `ஐந்து பழங்கள்` | TN Class 9 |
| `valimigaa_adukkuthodar_irattai_kilavi` | Identical consecutive word (*Adukkuthodar*: `பாம்பு பாம்பு`, `தீ தீ`, `வருக வருக`, `பார் பார்`) OR declared *Irattai Kilavi* pair (`சல சல`, `பட பட`, `கல கல`, `கட கட`, `மட மட`, `தட தட`) | `பாம்புப் பாம்பு` → `பாம்பு பாம்பு`; `படப் பட` → `பட பட` | Nannūl 171; TN Class 9 |
| `valimigaa_padi_suffix` | Word ends in `-படி` derived from *peyarecham* (`சொன்னபடி`, `செய்தபடி`, `நின்றபடி`, `சொல்கிறபடி` — explicitly NOT `அப்படி`/`இப்படி`/`எப்படி`!) | `சொன்னபடிச் செய்` → `சொன்னபடி செய்`; `நின்றபடிப் பாடு` → `நின்றபடி பாடு` | TN Class 9; Paranthamanar |

### 5.3 Explicitly Excluded / Ambiguous Boundaries (Suppressed by Default in v0.1)

- **Punctuation, quotes, parentheses, sentence breaks, abbreviations**: `tamil-tokenize` separates tokens and sentences; pairs must be consecutive `TokenKind::Word` tokens in the same sentence separated ONLY by Unicode whitespace (`left.end_byte < right.start_byte` and `text[left.end_byte..right.start_byte].chars().all(char::is_whitespace)` and containing no newline sentence break / `ZWJ` / `ZWNJ`). Thus `திரு. கண்ணன்`, `அந்த, பையன்`, and `படிக்க. சென்றான்` are NEVER checked as *Valimigum* pairs.
- **Non-Vallinam & Grantha right initials**: Only words whose first written unit has base consonant in `{'க', 'ச', 'த', 'ப'}` (excluding Grantha `ஜ/ஷ/ஸ/ஹ/க்ஷ/ஸ்ரீ` and excluding `ட`/`ற`) are eligible right tokens.
- **Ambiguous bare `Noun + Noun` / `Verb-Stem + Noun` (*Thogai*) pairs & context-dependent `முன்`/`பின்`/`கீழ்`/`மேல்`**: Marked `Ambiguous` and suppressed unless `include_ambiguous = true`.
- **Morphological conflict guard**: When `morph_analyze(left)` yields multiple top-tier analyses with conflicting polarities (e.g., one analysis predicts `Valimigum` and another predicts `Valimigaa`, such as bare noun `மலை` vs. hypothetical inflection, or homonymous stem), the rule engine returns `Ambiguous` (suppressed by default) rather than guessing!

---

## 6. Exact Codebase API Reuse Verification

Every downstream crate API required by `tamil-spell` (Rank 4) has been verified directly in the workspace:

| Dependency Crate | Rank | Verified Public APIs Reused by `tamil-spell` |
| :--- |---:| :--- |
| `tamil-core` | 0 | `Letters`, `split_uyirmei`, `compose_uyirmei`, `are_cognates`, `is_kuril`, `is_nedil`, `is_mei`, `is_aytham` |
| `tamil-norm` | 1 | `normalize_nfc`, `repair_tamil_text`, `RepairOptions`, `fold_for_search`, `FoldingProfile::Mayangoli`, **new `tamil_norm::mayangoli`** |
| `tamil-tokenize` | 2 | `tokenize_words`, `segment_sentences`, `Token`, `TokenKind`, `SourceSpan`, `StopwordProfile::None` |
| `tamil-punarchi` | 2 | `classify_ugaram`, `UgaramClass`, `has_boundary_barrier`, `is_valid_mozhi_muthal`, `is_valid_mozhi_eetru`, `tables::CLOSED_CLASSES` |
| `tamil-lexicon` | 2 | `LexiconStore`, `QueryScope`, `PrefixSearchOptions`, `CompactLookupResult`, `FuzzySearchResult` |
| `tamil-morph` | 3 | `morph_stem`, `morph_analyze`, `morph_split_compound`, `morph_generate` (feature-enabled), `AnalyzeOptions`, `CompoundOptions`, `GenerateRequest`, `MorphProfile::SenthamizhV1`, `PosTag`, `CaseTag`, `MoodTag`, `Polarity`, `StemSource`, `tables::{curated_verbs, defective_verbs, pronoun, protected_root}` |

---

## 7. Release-Policy & Preactivation Workflow Compliance

- `tools/release_policy.py` currently lists `"tamil-spell"` in `UNSCAFFOLDED_PLANNED_CRATES` (lines 54–57) and checks `CRATE_RANKS["tamil-spell"] = 4`.
- `tools/release_policy.py:248-252` enforces that `crates/tamil-toolkit/Cargo.toml` exposes **exact** `public_crates` via `{ workspace = true }`.
- Therefore, matching `024-tamil-tokenize`, `025-tamil-punarchi`, and `026-tamil-morph`:
  1. **Planning phase (now)**: No `crates/tamil-spell` directory created yet; `just check-release-policy` and `just check-unicode` stay 100% green on `master`.
  2. **Standalone implementation phase (`tasks.md` Phases 1–7)**: Add `crates/tamil-spell` (with substantive source + `Cargo.toml`, satisfying the unscaffolded-placeholder guard, and remove `"tamil-spell"` from `UNSCAFFOLDED_PLANNED_CRATES` when substantive implementation lands), implement `tamil-norm::mayangoli` + `tamil-translit` refactor + `crates/tamil-spell` + `tests/golden/spell_v01.jsonl` (`"planned"` in `manifest.json`), keeping `crates/tamil-toolkit/Cargo.toml` and `release-policy.toml` untouched on `master`.
  3. **Preactivation candidate worktree (`tasks.md` Phase 8)**: Wire `tamil-spell = { workspace = true }` into `crates/tamil-toolkit`, CLI, Python, Node/Browser WASM, and Dart, and run full multi-runtime parity with `TAMIL_GOLDEN_INCLUDE_PLANNED=spell_v01.jsonl` plus pinned release benchmarks.
  4. **Two separate owner gates (`tasks.md` Phase 9)**: Gate 1 activates `spell_v01.jsonl` in `tests/golden/manifest.json`; Gate 2 adds `"tamil-spell"` to `release-policy.toml`, `tools/release_files.py`, and `.github/workflows/publish-crate.yml`.
