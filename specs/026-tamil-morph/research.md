# Linguistic & Architectural Research: `tamil-morph` (`senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Date**: 2026-12-01 (Revised post Sol 6.2 Medium review) | **Profile**: `senthamizh-v1`

This document consolidates the authoritative Tamil grammar sources, corrected Graul–Madras crosswalk, construction-specific verbal model, nominal/clitic paradigms, exact codebase interfaces, and engineering decisions governing `crates/tamil-morph` (Rank 3).

---

## 1. Authoritative Linguistic References (Sourcing Register)

No morphological rule in `lexicon/morph-*.toml` may be hallucinated. Every rule, paradigm cell, and curated verb entry MUST carry a pinned locator citing one or more of:

1. ***Nannūl* (*Pavananti Munivar*)**:
   - *Eḻuttatikāram* (`93–94`, `102–108`, `136`, `151–257`): already compiled and verified in `crates/tamil-punarchi` (A. Thamodaran 1999 Critical Edition / *Viruttiyurai* & Āṟumuka Nāvalar *Kāṇṭikaiyurai*).
   - *Padaviyal* (`128–145`): 6-part *Pagu-padham* (`பகுதி, விகுதி, இடைநிலை, சந்தி, சாரியை, விகாரம்`).
   - *Collatikāram*: *Peyariyal* & *Vēṟṟumaiyiyal* (`290–319`), *Viṉaiyiyal* (`320–351`).
2. **Karl Graul (1855), *Outline of Tamil Grammar*** (as reproduced in J. P. Fabricius, *Tamil and English Dictionary*, 4th ed., Tranquebar, 1972, Preface) & **A. H. Arden (1942), *A Progressive Grammar of the Tamil Language*** (5th ed., CLS Madras):
   - Canonical **7-class Tamil verb taxonomy** (`I`–`VII` / `1`–`7`).
3. **University of Madras, *Tamil Lexicon* (1924–1936), Conjugation Table (Classes `1`–`12` + `13` Irregulars)**:
   - Exact 12-class scholarly verb numbering crosswalked onto Graul `1`–`7`.
4. **Thomas Lehmann (1993), *A Grammar of Modern Tamil*** (2nd ed., Pondicherry Institute of Linguistics and Culture):
   - Nominal case/oblique/postposition system (`§§1.1–1.38`), pronouns (`§§1.52, 1.56–1.62`), verb inflection, negative constructions, participial nouns & auxiliaries (`§§1.39–1.55`, `§§3.8–3.48`), and clitics (`§§2.54–2.81`).
5. **ThamizhiMorph (Sarveswaran, Dias & Butt, 2021, *Machine Translation* / Springer)**:
   - Reference computational Tamil FST nominal & verbal paradigm audit (including Sri Lankan Tamil literary parity checks).

---

## 2. Decision 1: Shared Written Baseline (`senthamizh-v1`) vs. Phase 15 `tamil-dialect`

- **Decision**: Define `senthamizh-v1` as the **shared written literary Tamil baseline** across Tamil Nadu (TN) and Sri Lanka (SL), with individually sourced TN and SL witnesses (e.g., literary retention of `நீர்/உம்` and `தாம்/தம்` in SL/formal prose, plus explicitly tagged `analysis_only = true` classical literary variants like `-ஏம்`, `-அர்`, `நின்`, `நும்`). Defer spoken/colloquial *Koduntamizh* allomorphs (`-றேன்`, `-க்கிட்டேன்`, `-ல`, `-கிட்ட`, regional Jaffna/Kongu/Madras spoken morphology) to **Phase 15 (`tamil-dialect`, Rank 4)**.
- **Rationale**: Preserves the strict Rank 3 → Rank 4 DAG boundary, keeps stemming/FTS deterministic without colloquial homograph noise, and honors Constitution Principle V (pluricentric scope).

---

## 3. Decision 2: Corrected Graul 7-Class ↔ Madras 12-Class Crosswalk

The draft crosswalk was audited against the **University of Madras *Tamil Lexicon* Conjugation Table** and **Fabricius's reproduction of Graul's classification**. The exact authoritative crosswalk is:

| Graul Class | Internal Sub-class | Madras Class | Strength | Past Stem / *Idainilai* | Present *Idainilai* | Future *Idainilai* | Infinitive | *Vinaiyecham* (AvP) | Canonical Witness |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | `class1a` | **1** | Weak | `-த்-` (`செய்தான்`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`செய்வான்`) | `-அ` (`செய்ய`) | `-து` (`செய்து`) | `செய்`, `பெய்`, `நெய்`, `அழு`, `உழு` |
| **1** | `class1c` | **2** | Weak (`ள்`-final) | `-ட்-` (`ள்+த்→ண்ட்`: `ஆண்டான்`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`ஆள்வான்`) | `-அ` (`ஆள`) | `-டு` (`ஆண்டு`) | `ஆள்`, `கொள்`, `மீள்`, `உருள்` |
| **1** | `class1b` | **3** | Weak (`ல்`-final) | `-ற்-` (`ல்+த்→ன்ற்`: `கொன்றான்`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`கொல்வான்`) | `-அ` (`கொல்ல`) | `-று` (`கொன்று`) | `கொல்`, `வெல்`, `செல்`, `நில்`*(irr. pres/fut)* |
| **2** | `class2` | **4** | Weak | `-ந்த்-` (`அறிந்தான்`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`அறிவான்`) | `-அ` (`அறிய`) | `-ந்து` (`அறிந்து`) | `அறி`, `விழு`, `சேர்` (intr.), `தீர்` (intr.), `அமர்` |
| **3** | `class3` | **5** | Weak (*Kurriyalugaram* `-உ`) | `-இன்-` (`ஆக்கினான்`; 3sg neut `-இயது`/`-இற்று`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`ஆக்குவான்`) | `-அ` (`ஆக்க`) | `-இ` (`ஆக்கி`) | `ஆக்கு`, `வாங்கு`, `எழுது`, `பேசு`, `பாடு` |
| **4** | `class4` | **6** | Weak (`-கு/-டு/-று` doubling) | gemination (`க்→க்க்`, `ட்→ட்ட்`, `ற்→ற்ற்`) | `-கிறு-` / `-கின்று-` | `-வ்-` (`விடுவான்`) | `-அ` (`விட`) | doubled (`புக்கு`, `விட்டு`, `பெற்று`) | `விடு`, `பெறு`, `படு`, `இடு`, `தொடு`, `நகு`, `புகு` |
| **5** | `class5a_nn` | **7** | Middle (`ண்`-final) | `-ட்-` (`உண்டான்`) | `-கிறு-` / `-கின்று-` | `-ப்-` (`உண்பான்`) | `-அ` (`உண்ண`) | `-டு` (`உண்டு`) | `உண்`, `பூண்`, `காண்`*(irr. past `கண்டான்`)* |
| **5** | `class5a_n` | **8** | Middle (`ன்`-final) | `-ற்-` (`தின்றான்`, `என்றான்`) | `-கிறு-` / `-கின்று-` | `-ப்-` (`தின்பான்`, `என்பான்`) | `-அ` (`தின்ன`, `என்ன`) | `-று` (`தின்று`, `என்று`) | `தின்`, `என்` |
| **5** | `class5c` | **9** | Middle (`ள்`-final strong-like) | `-ட்-` (`ள்+த்→ட்ட்`: `கேட்டான்`) | `-கிறு-` (`ள்→ட்`: `கேட்கிறான்`) | `-ப்-` (`ள்→ட்`: `கேட்பான்`) | `-க` (`கேட்க`) | `-டு` (`கேட்டு`) | `கேள்`, `வேள்`, `தோள்` |
| **5** | `class5b` | **10** | Middle (`ல்`-final strong-like) | `-ற்-` (`ல்+த்→ற்ற்`: `கற்றான்`) | `-கிறு-` (`ல்→ற்`: `கற்கிறான்`) | `-ப்-` (`ல்→ற்`: `கற்பான்`) | `-க` (`கற்க`) | `-று` (`கற்று`) | `கல்`, `வில்`, `ஏல்` |
| **6** | `class6` | **11** | Strong | `-த்த்-` (`படித்தான்`) | `-க்கிறு-` / `-க்கின்று-` | `-ப்ப்-` (`படிப்பான்`) | `-க்க` (`படிக்க`) | `-த்து` (`படித்து`) | `படி`, `பார்`, `கொடு`, `சேர்` (tr.), `தீர்` (tr.), `வை` |
| **7** | `class7` | **12** | Strong-nasal | `-ந்த்-` (`நடந்தான்`) | `-க்கிறு-` / `-க்கின்று-` | `-ப்ப்-` (`நடப்பான்`) | `-க்க` (`நடக்க`) | `-ந்து` (`நடந்து`) | `நட`, `இரு`, `பிற`, `மற`, `திற`, `கட`, `இற`, `பற`, `அள` |

### Independent Irregular Principal Parts (Madras Class 13 / Root-Specific Tables)

Irregular verbs store explicit principal parts (`past_stem`, `present_stem`, `future_stem`, `infinitive`, `avp`, `neg_stem`, `imperative_pl`) **independently** of historical class metadata so no rule is bent to fit them:
- **`நில்`**: `past = நின்ற-` (like `1b`), `present = நிற்கிறு-` (like `5b`), `future = நிற்ப்-`, `inf = நிற்க`, `avp = நின்று`, `imp_pl = நில்லுங்கள்`.
- **`வா` / `தா`**: `past = வந்த-`/`தந்த-`, `present = வருகிறு-`/`தருகிறு-`, `future = வருவ்-`/`தருவ்-`, `inf = வர`/`தர`, `avp = வந்து`/`தந்து`, `imp_pl = வாருங்கள்`/`தாருங்கள்`.
- **`காண்`**: Graul Va with shortened past (`கண்டான்`, `காண்கிறான்`, `காண்பான்`, `காண`, `கண்டு`), Madras 13 irregular.
- **`போ`**: `past = போன்-`/`போயின்-`, `present = போகிறு-`, `future = போவ்-`, `inf = போக`, `avp = போய்`, `3sg_neut_past = போயிற்று`/`போனது`.
- **`ஆகு`**: `past = ஆன்-`/`ஆகின்-`, `present = ஆகிறு-`, `future = ஆவ்-`/`ஆகுவ்-`, `inf = ஆக`, `avp = ஆகி`/`ஆய்`, `3sg_neut_past = ஆயிற்று`/`ஆனது`.
- **`சொல்`**: `past = சொன்ன்-`, `present = சொல்கிறு-`, `future = சொல்வ்-`, `inf = சொல்ல`, `avp = சொல்லி`.
- **`சா` / `வே` / `நொ`**: `past = செத்த்-`/`வெந்த்-`/`நொந்த்-`, `present = சாகிறு-`/`வேகிறு-`/`நோகிறு-`, `inf = சாக`/`வேக`/`நோக`, `avp = செத்து`/`வெந்து`/`நொந்து`.
- **`விற்`/`கிற்`** etc. & **defective verbs** (`உள் → உள்ளது/உள்ள/உள்ளன`, `இல் → இல்லை/இல்லாத/இல்லாமல்`, `வேண்டு → வேண்டும்/வேண்டாம்/வேண்டிய`, `மாட்டு → மாட்டேன்..மாட்டாது`, `அல் → அல்ல/அல்லது`).

### Coarse Pack Evidence (`local_core` `1`–`7`)

Measured on `2026-12-01`: `open/core` (`1,576` verbs) and `open/ta_wiktionary` (`4,992` verbs) have `0` `verb_class` values; `local/local_core` has `3,653` coarse Graul `1`–`7` values.
- **Policy**: Coarse pack values `1`–`7` act as **class-family evidence** (`graul_class = Some(n)`), leaving `sub_class = None` and `madras_class = None` until disambiguated by the curated table or surface tense/stem phonology! Never fabricate a finer subclass from a coarse `1` or `5` pack value.

---

## 4. Decision 3: Construction-Specific Verbal Architecture (Lehmann §§1.39–1.55, §§3.8–3.48)

A flat `stem + sandhi + idainilai + vikuti` template cannot model modern literary Tamil accurately. `tamil-morph` models verbs via an explicit **`VerbalConstruction`** discriminator:

1. **`simple_finite`**:
   - Regular finite past/present/future (`படித்தான்`, `படிக்கிறான்`, `படிப்பான்`).
   - Present neuter plural `-கின்றன` / `-க்கின்றன` (`படிக்கின்றன`, `வருகின்றன`, `செய்கின்றன`) explicitly supported alongside 3sg neuter `-கின்றது` / `-க்கின்றது` / `-கிறது` / `-க்கிறது`.
   - Finite 3sg/3pl neuter future `-உம்` (`படிக்கும்`, `வரும்`, `செய்யும்`) emitted as a **separate analysis** from future *peyarecham* (`non_finite` / `peyarecham`) for the same surface!
2. **`periphrastic_negative_villai`**:
   - `infinitive + வ் + இல்லை` (`படிக்கவில்லை`, `வரவில்லை`, `செய்யவில்லை`).
   - Tense is explicitly `tense = None` (surface leaves past vs. present unresolved in Tamil); `polarity = negative`; `png = None` (invariant across PNG).
3. **`periphrastic_negative_maattu`**:
   - `infinitive + defective மாட்டு + PNG` (`படிக்கமாட்டேன்`, `படிக்கமாட்டான்`, `படிக்கமாட்டார்கள்`, `படிக்கமாட்டாது`).
   - `tense = future`, `polarity = negative`.
4. **`neuter_negative_aatu`**:
   - `strong_or_weak_neg_stem + ஆது` (`படிக்காது`, `வராது`, `செய்யாது`, `படியாது`).
   - `polarity = negative`, `png = third_sg_neut` (or `third_pl_neut` / non-finite negative AvP ambiguity preserved).
5. **`non_finite`**:
   - `infinitive` (`படிக்க`, `வர`), `vinaiyecham` (`படித்து`, `வந்து`, `வாங்கி`), `peyarecham` (`படித்த`, `படிக்கிற`, `படிக்கும்`), `conditional` (`படித்தால்`, `வந்தால்`), `negative_conditional` (`படிக்காவிட்டால்`, `வராவிட்டால்`), `neg_vinaiyecham` (`படிக்காமல்`, `படிக்காது`), `neg_peyarecham` (`படிக்காத`, `வராத`), `verbal_noun` (`படித்தல்`, `செய்தல்`, `வருதல்`, `படிக்கை`).
6. **`participial_noun`** (Nominalized verb taking outer nominal case + clitics!):
   - Past / present / negative *peyarecham* + pronominal head (`அவன்`, `அவள்`, `அவர்`, `அவர்கள்`, `அது`, `அவை`) + optional nominal `case` + `clitics`:
     - `படித்தவனை` = `படி` + past + `அவன்` + `accusative (ஐ)`
     - `படிக்காதவன்` = `படி` + `negative` + `அவன்`
     - `செய்ததை` = `செய்` + past + `அது` + `accusative (ஐ)`
   - Future participial nouns explicitly preserve the **weak `-ப்-` (personal) vs. `-வ்-` (neuter)** distinction (`செய்பவர்`, `வருகிறவர்` vs. `செய்வது`, `வருவது`; strong `-ப்பவர்` / `-ப்பது` `படிப்பவர்`, `படிப்பது`).
7. **`imperative` & `optative`**:
   - Affirmative imperative (`படி`, `படியுங்கள்`, `வாருங்கள்`), negative imperative (`படிக்காதே`, `படிக்காதீர்கள்`), optative *Viyaṅkōḷ* (`வாழ்க`, `வருக`, `படிக்கட்டும்`).
8. **`modal_aaku` & `defective`**:
   - Analyze the modern modal as `infinitive + லாம்`, for example `படிக்க + லாம்`. The historical analysis has an infinitive in `-அல்` followed by `ஆகும்`. The reportative clitic has its own entry. [Schiffman, *Tamil modal verbs and their sources*, item 1](https://ccat.sas.upenn.edu/~haroldfs/dravling/modals/tammodals.html)
   - Frequent defective literary forms (`உள்ளது`, `உள்ளன`, `இல்லை`, `வேண்டும்`, `வேண்டாம்`, `அல்ல`).
9. **`auxiliary_chain`** (bounded `<= 2` non-final auxiliary links):
   - Each non-final link enforces its **licensed complement form**, while only the final auxiliary carries outer inflection (finite/non-finite/participial/clitic):
     - `AvP + கொள்` + `AvP + இரு` + finite: `படித்துக்கொண்டிருக்கிறான்` = `[படி (AvP: படித்து)] + [கொள் (AvP: கொண்டு)] + [இரு (pres 3sg.masc: இருக்கிறான்)]`
     - `AvP + விடு` (`செய்துவிட்டான்`), `AvP + இரு` (`படித்திருக்கிறான்`), `AvP + போ/வா/வை/பார்/கொடு`
     - `Infinitive + படு` (passive: `எழுதப்பட்டது`, `செய்யப்படும்`). The contracted permissive `லாம்` uses the `modal_aaku` construction above.

---

## 5. Decision 4: Morpheme-to-Surface Written-Unit Alignment Contract

Because Tamil is an abugida, a consonant-final morpheme and a vowel-initial suffix fuse into a single *uyirmei* written unit (`tamil_core::Letters`). Probing the live Rust oracle confirms:
- `படித்தார்கள்` = **36 UTF-8 bytes, 7 written units**:
  - `[0, 3)` unit `0`: `ப`
  - `[3, 9)` unit `1`: `டி` → root `படி` = bytes `[0, 9)`, units `[0, 2)`
  - `[9, 15)` unit `2`: `த்` → `sandhi` `த்` = bytes `[9, 15)`, units `[2, 3)`
  - `[15, 21)` unit `3`: **`தா`** → **fused unit!** Realizes BOTH `idainilai` `த்` AND the initial vowel `ஆ` of `vikuti` `ஆர்கள்`!
  - `[21, 27)` unit `4`: `ர்`
  - `[27, 30)` unit `5`: `க`
  - `[30, 36)` unit `6`: `ள்` → `vikuti` `ஆர்கள்` spans bytes `[15, 36)`, units `[3, 7)` (sharing unit `3` `தா`!).

**Alignment Contract**:
1. All `start_byte`/`end_byte` and `start_unit`/`end_unit` are **half-open** ranges `[start, end)` in the **normalized NFC `surface` coordinate space** (when input was NFD, `surface` holds the NFC form and spans index `surface` unambiguously).
2. Every `MorphemeSegment` carries:
   - `start_byte`, `end_byte`, `start_unit`, `end_unit`: exact minimal contiguous span of written units realizing that morpheme.
   - `fused_left: bool`: `true` if the segment's leading written unit (`start_unit`) is shared with the preceding morpheme (e.g., `ஆர்கள்` starts inside fused unit `3` `தா`).
   - `fused_right: bool`: `true` if the segment's trailing written unit (`end_unit - 1`) is shared with the following morpheme (e.g., `idainilai` `த்` ends inside fused unit `3` `தா`).
   - **Zero-width anchors (`start_byte == end_byte`, `start_unit == end_unit`)**: used for completely elided morphemes (*Keduthal*, e.g., elided final `ம்` or *Kurriyalugaram* vowel) pinned at the exact surface boundary where elision occurred.
3. This gives callers exact, lossless alignment for syntax highlighting, pedagogical *Pagu-padham* UIs, and hyphenation without inventing fake non-contiguous byte slices.

---

## 6. Decision 5: Exact Codebase Interfaces (`tamil-punarchi`, `tamil-lexicon`, `pg_tamil`)

### 6.1 Exact `tamil-punarchi` Signatures (Verified in Source)

- `tamil_punarchi::punarchi_join(first: &str, second: &str, context: &PunarchiContext, profile: PunarchiProfile) -> Result<PunarchiJoinResult, PunarchiError>` (`crates/tamil-punarchi/src/pipeline.rs:348`)
- `tamil_punarchi::punarchi_split_candidates(surface: &str, profile: PunarchiProfile, poetic: bool) -> Result<Vec<SplitCandidate>, PunarchiError>` (`crates/tamil-punarchi/src/split.rs:38`), returning `SplitCandidate { first, second, sutra, rule_id, transform, steps, split_byte, split_unit }`.
- `tamil_punarchi::tables::CHARIYAIS: &[ChariyaiDef]` (with `attach_classes`, `case_filter`, `stack_after`, `post_um`, `suppress_205`)
- `tamil_punarchi::tables::CASE_SUFFIXES: &[CaseSuffixDef]` (note: `இல்` appears under both Case 5 and Case 7; also includes `ஒடு`, `அது`, `ஆது`, `அ`)
- `tamil_punarchi::tables::CLOSED_CLASSES: &[ClosedClassDef]`
- `tamil_punarchi::tables::oblique_forms(class_id: &str, stem: &str) -> Option<&'static [&'static str]>` (`crates/tamil-punarchi/src/tables.rs:102`)
- **Boundary caveats**:
  - `tamil-punarchi` inverse splitting enforces classical *Nannūl* `102–108` word-edge phonotactics, which rejects Grantha initials/codas (`ஸ, ஷ, ஜ, ஹ, க்ஷ, ஸ்ரீ`) and non-word internal affix stems. `tamil-morph` MUST handle Grantha loanwords and internal affix junctions directly rather than expecting `punarchi_split_candidates` to invert them.
  - Probing `மலர்க்கொத்து` yields `மலர் + கொத்து` at byte `12`, unit `3` with `rule_id = "nannool_224_ya_ra_zha_valimigal"`.
  - Probing `கல்லடி` yields `கல் + அடி` where `ல் + அ` fuses into written unit `ல`. Compound splitting MUST distinguish underlying constituent reconstruction from clean **original-surface break projection** (`projectable_break: bool`, `break_byte: Option<usize>`, `break_unit: Option<usize>`) — especially across recursive splits where parent sandhi alters surface lengths — so Phase 12 `tamil-hyphen` only consumes approved non-fused breaks that satisfy `left_min = 3, right_min = 3` (`crates/tamil-hyphen/src/syllable.rs:312`).

### 6.2 Exact `tamil-lexicon` Evidence Policy (Verified in Source)

- `LexiconStore::contains_word(&self, word: &str, scope: &QueryScope) -> bool` (`store.rs:960`) — fast membership check (NOTE: includes indexed variant/alias keys and does NOT filter POS!).
- `LexiconStore::lookup_compact(&self, word: &str, scope: &QueryScope) -> Result<CompactLookupResult, String>` (`store.rs:972`) — returns `CompactLookupResult { entries: Vec<AnnotatedEntry>, .. }` where each `AnnotatedEntry` has `pack_id`, `pack_tier`, and `entry: CompactEntry { headword, pos, verb_class, transitivity, root_word, .. }`.
- **Policy**:
  1. Always query with `QueryScope { folded: false, ..QueryScope::default() }` (never *Mayangoli*-fold during morphological stem validation).
  2. For POS/class verification, call `lookup_compact`, check `entry.headword == candidate` (canonical headword preferred over alias/variant hit), match `entry.pos` against expected POS (`NOUN`/`VERB`/`PRON`/`ADJ`/`ADV`), and collect **all** distinct attested `verb_class` families when multiple entries exist (preserving genuine dual-paradigm ambiguity such as `தீர்` and `சேர்`!).
  3. On `Err(_)` from a custom/corrupt store, degrade cleanly to lexicon-free resolution without panicking.
  4. In `tamil-toolkit`, borrow a single read lock guard from the facade's `RwLock<PackRegistry>` per dispatcher call so one request sees one consistent snapshot; cross-runtime parity tests isolate registry state via explicit mount/unload teardown with a pinned synthetic real `.tlpack` v2 fixture.

### 6.3 Stem-Conditioned Nominal, Pronoun & Clitic Rules

- **Nominal morphotactics**: Replace unconditional `(OBLIQUE | PLURAL)` with stem-conditioned transitions:
  - Singular path: `STEM → (SINGULAR_OBLIQUE: -அம்→-அத்து, -டு→-ட்டு [with explicit exceptions e.g. காடு→காட்டில் vs கூடு→கூட்டில் and படு-shaped lookalikes], -று→-ற்று) → (CHARIYAI stack per tamil-punarchi::tables::CHARIYAIS filters) → (CASE) → (POSTPOSITION) → (CLITIC_CHAIN)`.
  - Plural path: `STEM → PLURAL (-கள் [with -ம்→-ங், -ல்→-ற், -ள்→-ட்] | -க்கள் [long monosyllables & short -உ stems] | irregular மக்கள்) → (optional இன் chariyai) → (CASE) → (POSTPOSITION) → (CLITIC_CHAIN)`. Singular `-அத்து-` NEVER fires before plural `-கள்` (`மரங்களில்`, never `*மரத்துகள்`).
  - Case inventory: record both `case_number: u8` (`1..=8`) and modern `case: CaseTag`, include `-க்கு` as standard dative allomorph, and model `இலிருந்து` / `இடமிருந்து` consistently as `ablative` (`case_number = 5`) with explicit `postposition = ["இருந்து"]` trace over locative `இல்`/`இடம்`.
- **Sourced Pronoun Table**: Cross-checked with `tamil-punarchi::tables::oblique_forms`, adding reviewed case-conditioned cells for `எனக்கு`, `உனக்கு`, `தனக்கு`, `நமக்கு`, `உமக்கு`, `தமக்கு`, `எங்கள்`, `உங்கள்`, `தங்கள்`, `அவை`/`இவை`/`எவை` (`அவற்றை`/`இவற்றை`/`எவற்றை`), marking classical `நின்`/`நும்` as `analysis_only = true`.
- **Explicit Clitic Host & Chain Table**: Replace simple monotonic slot numbers with an explicit `allowed_after` chain table and host-category matrix (`-உம்`, `-ஏ`, `-ஓ`, `-ஆ`, `-தான்`, `-ஆவது`, `-கூட`, `-மட்டும்`, `-தானே`, reportative `-ஆம்`), supporting `வந்தாலும்` (`conditional + உம்`) and `அதுதானே` (`pronoun + தான் + ஏ`), and keeping neutral tags where discourse sense is unresolved in isolation.

### 6.4 Release-Policy Sequencing & `pg_tamil` FTS Configuration

- **`tools/release_policy.py` Compliance**:
  - Public facade `crates/tamil-toolkit/Cargo.toml` requires `{ name in umbrella } == set(public) - {"tamil-toolkit"}` and `settings == {"workspace": True}` for every `tamil-*` dependency (`release_policy.py:248–252`), and requires every public crate to have an active golden suite (`release_policy.py:240`).
  - Therefore: (1) develop and validate `crates/tamil-morph` standalone first; (2) perform preactivation multi-runtime parity (`TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl`) on an isolated preactivation branch/worktree (matching `024-tamil-tokenize` and `025-tamil-punarchi`); (3) when owner approves activation & allowlist inclusion, wire `tamil-morph = { workspace = true }` in `crates/tamil-toolkit/Cargo.toml` and forward `"tamil-morph/generate"` under `tamil-toolkit`'s Cargo `[features]` (e.g. `default = ["morph-generate"]`) so `{ workspace = true }` stays 100% intact!
- **`extensions/pg_tamil` FTS Readiness**:
  - `extensions/pg_tamil/Cargo.toml:26` currently declares `tamil-morph = { path = "../../crates/tamil-morph" }` (implicitly pulling default features). Phase 11/12 MUST switch it to `tamil-morph = { path = "../../crates/tamil-morph", default-features = false }` so `pg_tamil` stays slim!
  - Document PostgreSQL text-search dictionary semantics explicitly for Phase 12: returning a stemmed lexeme `[lemma]`, returning `[]` for stopwords, and returning `NULL` to delegate unknown/overflow/non-Tamil tokens to the next dictionary in the FTS pipeline; plus pinning `(profile, lexicon_manifest_sha256)` between index build and query execution with documented `REINDEX` requirements on pack/profile upgrades.
