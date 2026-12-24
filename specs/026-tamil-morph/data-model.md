# Data Model: Tamil Morphological Engine (`tamil-morph` — `senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Research**: [research.md](research.md) | **Date**: 2026-12-01 (Revised post Sol 6.2 Medium review)

This document specifies (1) the declarative TOML rule tables under `lexicon/` compiled at build time by `crates/tamil-morph/build.rs`, and (2) the runtime Rust entities and exact wire format serialized across the unified `tamil-toolkit` dispatcher and all language adapters.

---

## 1. Declarative TOML Schemas (`lexicon/morph-*.toml`)

All canonical TOML files MUST follow Constitution Principle II: UTF-8 (no BOM), LF line endings, uniform readable NFC UTF-8 Tamil for complete Tamil letters/digits/signs, and explicit escapes for detached combining marks (`U+0B82`, `U+0BBE..U+0BC2`, `U+0BC6..U+0BC8`, `U+0BCA..U+0BCD`, `U+0BD7`) and format controls. Zero executable code belongs in `lexicon/`. Every linguistic rule or paradigm MUST cite a pinned source edition or section locator.

Set `punarchi_case_ref` only on exact `(case_number, form)` pairs present in
`tamil_punarchi::tables::CASE_SUFFIXES`. Modern allomorphs have their own
source and omit this field. Nominative (case 1) has a zero ending.

Use the `chariyai_id` and the declared host class for demonstrative and
dative increments. The generic `kurriyalugaram_drop` pattern does not
classify those hosts. For auxiliaries with irregular lemmas, use the
curated principal parts before applying any regular subclass paradigm.

The protected-root table records editorial guards and why each form needs
protection. A guard alone does not license an inflected form or settle the
part of speech of a homograph.

### 1.1 `lexicon/morph-clitics.toml`

Defines discourse clitics, explicit host compatibility, and explicit allowed chaining rules (replacing naive slot monotonicity).

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `license = "Apache-2.0"`, `sources` (edition + section locators). |
| `[[clitic]].id` | `string` | Unique snake_case ID (`clitic_um`, `clitic_ee`, `clitic_oo`, `clitic_aa`, `clitic_taan`, `clitic_aavatu`, `clitic_kuuda`, `clitic_mattum`, `clitic_aam`). |
| `[[clitic]].form` | `string` | Canonical NFC Tamil underlying form (`உம்`, `ஏ`, `ஓ`, `ஆ`, `தான்`, `ஆவது`, `கூட`, `மட்டும்`, `ஆம்`). |
| `[[clitic]].tag` | `string` | Neutral morphological tag (`um`, `ee`, `oo`, `aa`, `taan`, `aavatu`, `kuuda`, `mattum`, `reportative_aam`) — avoids over-committing unresolved discourse sense in isolation. |
| `[[clitic]].allowed_hosts` | `string[]` | Allowed host categories (`noun`, `pronoun`, `verb_finite`, `verb_conditional`, `verb_nonfinite`, `participial_noun`, `adverb`, `postposition`, `numeral`). |
| `[[clitic]].allowed_inner_clitics` | `string[]` | Explicit list of clitic IDs that may legally precede this clitic on its left (e.g., `clitic_aa` allows `clitic_um`; `clitic_ee` allows `clitic_taan` → `-தானே`). |
| `[[clitic]].takes_glide` | `bool` | Whether *Udambadumei* (`ய்`/`வ்`) or *Kurriyalugaram* elision applies at the boundary. |
| `[[clitic]].analysis_only` | `bool` | If `true`, recognized in analysis only and never emitted as primary generated form. |
| `[[clitic]].source_ref` | `string` | Pinned citation (e.g., `"Lehmann 1993 §§2.54-2.81"`). |

### 1.2 `lexicon/morph-nouns.toml`

Defines stem-conditioned nominal inflection rules, plurals, oblique alternations, modern case allomorphs referencing `tamil-punarchi::tables::CASE_SUFFIXES` and `CHARIYAIS`, bound postpositions, closed-class pronouns, and protected short roots.

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `license = "Apache-2.0"`, `sources`. |
| `[[plural_rule]]` | table | `id`, `suffix` (`கள்` / `க்கள்`), `stem_match` (`m_to_ng`, `long_final_vowel`, `short_u_two_short_syllables`, `l_to_r`, `ll_to_t`, `default`), `surface_transform`, `allows_post_plural_chariyai` (`string[]`, e.g. `["chariyai_in"]`), `source_ref`. |
| `[[irregular_plural]]` | table | `lemma`, `plural_surface` (e.g., `மகன்`/`மனிதர்` / `மக்கள்` with explicit lexical witness), `source_ref`. |
| `[[oblique_rule]]` | table | `id`, `applies_to_number` (`"singular"` only for `-அம்→-அத்து` / `-டு→-ட்டு` / `-று→-ற்று`), `pattern` (`am_to_attu`, `tu_to_ttu`, `ru_to_rru`, `thanikkuril_otru`, `kurriyalugaram_drop`, `glide_y`, `glide_v`), `chariyai_id` (validated against `tamil-punarchi::tables::CHARIYAIS`), `exceptions` (`string[]`, e.g., `கூடு`, `படு`-shaped lookalikes), `source_ref`. |
| `[[case_allomorph]]` | table | `id`, `case_number` (`2..=8`), `case` (`accusative` \| `instrumental` \| `sociative` \| `dative` \| `ablative` \| `genitive` \| `locative` \| `vocative`), `form` (`ஐ`, `ஆல்`, `ஓடு`, `ஒடு`, `உடன்`, `கு`, `க்கு`, `உக்கு`, `அக்கு`, `இலிருந்து`, `இடமிருந்து`, `இனின்று`, `இன்`, `இல்`, `உடைய`, `அது`, `ஆது`, `இடம்`, `கண்`, `ஏ`), `punarchi_case_ref` (`Option<u8>`), `allowed_after_plural` (`bool`), `requires_singular_oblique` (`bool`), `derived_postposition` (`Option<String>`, e.g., `"இருந்து"` on `இலிருந்து`/`இடமிருந்து`), `primary_for_generate` (`bool`), `analysis_only` (`bool`), `source_ref`. |
| `[[postposition]]` | table | `id`, `form` (`இருந்து`, `நின்று`, `வரை`, `பற்றி`, `போல`, `உடன்`, `மூலம்`, `ஆக`, `உள்ள`, `அற்ற`, `இல்லாத`), `governs_case` (`nominative` \| `oblique` \| `accusative` \| `dative` \| `locative`), `gloss_en`, `source_ref`. |
| `[[pronoun]]` | table | `lemma`, `oblique_stems` (`string[]`, cross-checked against `tamil-punarchi::tables::oblique_forms`), `analysis_only_obliques` (`string[]`, e.g., `நின்`, `நும்`), `person` (`1..=3`), `number` (`singular` \| `plural`), `gender`, `clusivity` (`inclusive` \| `exclusive` \| `none`), `reflexive` (`bool`), `dialect_tag` (`COMMON` \| `TN` \| `SL`), `case_overrides` (`{ dative = "எனக்கு", ... }`), `source_ref`. |
| `[[protected_root]]` | table | `lemma`, `pos`, `min_units` (`u8`), `notes`. Prevents over-stemming short roots (`கை`, `தீ`, `பூ`, `மை`, `நீ`, `கல்`, `பல்`, `மண்`, `பொன்`, `உள்`, `வா`, `தா`, `போ`, `காடு`, `கூடு`, `படு`). |

### 1.3 `lexicon/morph-verbs.toml`

Defines the corrected Graul 7-class ↔ Madras 12-class paradigm matrix, construction-specific inflection tables, finite PNG *vikuti*, participial nominalizers, licensed auxiliary chains, ~250 curated Apache-2.0 core & irregular verb roots, and phonological fallback heuristics.

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `verb_system = "graul-7"`, `license = "Apache-2.0"`, `sources`. |
| `[[verb_class_paradigm]]` | table | 12 exact regular sub-classes (`class1a→1`, `class1c→2`, `class1b→3`, `class2→4`, `class3→5`, `class4→6`, `class5a_nn→7`, `class5a_n→8`, `class5c→9`, `class5b→10`, `class6→11`, `class7→12`): `graul_class` (`1..=7`), `sub_class`, `madras_class` (`1..=12`), `strength` (`weak` \| `middle` \| `strong`), `past_sandhi`, `past_idainilai`, `present_sandhi`, `present_idainilai` (`கிறு`, `கின்று`), `present_neut_pl` (`கின்றன`, `க்கின்றன`), `future_sandhi`, `future_idainilai`, `future_personal_participle` (`ப்` vs `ப்ப்`), `future_neut_participle` (`வ்` vs `ப்ப்`), `infinitive_suffix`, `avp_suffix`, `neg_stem_suffix`, `imperative_pl_suffix`, `verbal_noun_suffix`, `source_ref`. |
| `[[png_suffix]]` | table | `id`, `form`, `png` (`first_sg`..`third_pl_neut`), `tense_filter` (`string[]`), `primary_for_generate` (`bool`), `analysis_only` (`bool`), `source_ref`. |
| `[[construction_rule]]` | table | Construction-specific suffixes & templates for `periphrastic_negative_villai` (`inf + வ் + இல்லை`), `periphrastic_negative_maattu` (`inf + மாட்டு + PNG`), `neuter_negative_aatu` (`neg_stem + ஆது`), `non_finite` (`infinitive`, `vinaiyecham`, `peyarecham`, `conditional`, `negative_conditional` `-ஆவிட்டால்`, `neg_vinaiyecham`, `neg_peyarecham`, `verbal_noun`), `imperative`, `optative`, `modal_aaku` (`infinitive + லாம்`). |
| `[[nominalizer_head]]` | table | Participial noun heads (`அவன்`, `அவள்`, `அவர்`, `அவர்கள்`, `அது`, `அவை`) with `png`, `attaches_to` (`past_peyarecham` \| `present_peyarecham` \| `future_personal` \| `future_neuter` \| `neg_peyarecham`), and nominal declension class for outer case+clitic attachment. |
| `[[auxiliary]]` | table | `id`, `lemma` (`கொள்`, `இரு`, `விடு`, `படு`, `ஆகு`, `போ`, `வா`, `வை`, `பார்`, `கொடு`), `sub_class`, `licensed_complement` (`vinaiyecham` \| `infinitive`), `aspect_or_voice`, `allowed_following_aux` (`string[]`), `source_ref`. |
| `[[defective_verb]]` | table | Explicit paradigm cells for defective literary verbs (`உள்`, `இல்`, `வேண்டு`, `மாட்டு`, `அல்`) with exact surface forms (`உள்ளது`, `உள்ளன`, `இல்லை`, `வேண்டும்`, `வேண்டாம்`, `அல்ல`) and feature tags. |
| `[[core_verb]]` | table | ~250 curated Apache-2.0 core & irregular roots: `lemma`, `graul_class` (`1..=7`), `sub_class` (`Option<String>`), `madras_class` (`Option<u8>` — `1..=12` or `13` for Madras irregulars), `irregular` (`bool`), `transitivity`, optional explicit principal parts (`past_stem`, `present_stem`, `future_stem`, `infinitive`, `avp`, `neg_stem`, `imperative_pl`, `neut_past_3sg`), `source_ref`. Dual-paradigm roots (`தீர்`, `சேர்`, `பிரி`, `மடி`) have multiple rows differentiated by `(lemma, sub_class)`. |
| `[[phonological_fallback]]` | table | Ordered phonological heuristics returning candidate `sub_class` list when a root is absent from `core_verb` and `LexiconStore`. |

---

## 2. Runtime Rust Entities & Wire Format (`crates/tamil-morph/src/types.rs`)

### 2.1 Shared Hard Caps & Work Budgets

- `MAX_MORPH_INPUT_BYTES: usize = 256`
- `DEFAULT_MAX_ANALYSES: usize = 8`; `HARD_MAX_ANALYSES: usize = 32`
- `DEFAULT_COMPOUND_DEPTH: u8 = 3`; `HARD_MAX_COMPOUND_DEPTH: u8 = 4`
- `MAX_CLITIC_LAYERS: usize = 3`
- `MAX_AUXILIARY_LAYERS: usize = 2`
- **Shared internal work budgets** (hitting any limit terminates cleanly with `truncated = true`):
  - `MAX_CHART_STATES: usize = 512`
  - `MAX_INVERSE_PROPOSALS: usize = 64`
  - `MAX_PUNARCHI_JOINS: usize = 64`
  - `MAX_LEXICON_LOOKUPS: usize = 64`

### 2.2 Standardized Enums (Wire Format Locked)

All wire enums use `#[serde(rename_all = "snake_case")]` except `MorphProfile` (`kebab-case`). Optional fields use `#[serde(default, skip_serializing_if = "Option::is_none")]`; empty vectors serialize as `[]` only on top-level collection fields (`analyses`, `splits`, `segments`, `stripped_suffixes`, `alternatives`) and are omitted on sparse feature vectors (`auxiliaries`, `postpositions`, `clitics`, `punarchi_rules`) when empty.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MorphProfile {
    SenthamizhV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PosTag {
    Noun, Verb, Pronoun, Adjective, Adverb, Numeral,
    Postposition, Particle, Conjunction, Interjection, Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemSource {
    LexiconVerified,
    ClosedClass,
    CuratedVerbTable,
    RuleInferred,
    Passthrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerbSubClass {
    Class1a, Class1b, Class1c,
    Class2, Class3, Class4,
    Class5aNn, Class5aN, Class5b, Class5c,
    Class6, Class7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VerbClassInfo {
    pub graul_class: u8,                  // 1..=7
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_class: Option<VerbSubClass>,  // None when only coarse pack class 1..7 is known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub madras_class: Option<u8>,         // 1..=12 (or 13 for irregular)
    #[serde(default)]
    pub irregular: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerbalConstruction {
    SimpleFinite,
    PeriphrasticNegativeVillai,
    PeriphrasticNegativeMaattu,
    NeuterNegativeAatu,
    NonFinite,
    ParticipialNoun,
    Imperative,
    Optative,
    ModalAaku,
    Defective,
    AuxiliaryChain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseTag {
    Nominative, Accusative, Instrumental, Sociative,
    Dative, Ablative, Genitive, Locative, Vocative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodTag {
    Finite, Infinitive, Vinaiyecham, Peyarecham,
    Conditional, NegativeConditional, Imperative, Optative,
    VerbalNoun, ParticipialNoun, Modal,
}
```

### 2.3 Exact Segment Alignment & Result Structs

- **`MorphemeSegment`** (all coordinates are half-open `[start, end)` over the returned normalized NFC `surface`):
  - `slot: MorphemeSlot` (`pakuti`, `vikaram`, `oblique`, `plural`, `chariyai`, `sandhi`, `idainilai`, `auxiliary`, `nominalizer`, `vikuti`, `case`, `postposition`, `clitic`)
  - `underlying: String`
  - `surface: String` (empty `""` for zero-width elision anchors)
  - `gloss: String`
  - `start_byte: usize`, `end_byte: usize`
  - `start_unit: usize`, `end_unit: usize`
  - `fused_left: bool` (true when leading unit is shared with preceding morpheme)
  - `fused_right: bool` (true when trailing unit is shared with following morpheme)
- **`GrammaticalFeatures`**:
  - `construction: Option<VerbalConstruction>`
  - `verb_class: Option<VerbClassInfo>`
  - `verb_class_source: Option<StemSource>`
  - `number: Option<NumberTag>`
  - `case_number: Option<u8>` (`1..=8`, traditional *Vetrumai* number)
  - `case: Option<CaseTag>` (modern grammatical function)
  - `tense: Option<TenseTag>` (`None` when unresolved, e.g. `படிக்கவில்லை`)
  - `polarity: Option<Polarity>`
  - `mood: Option<MoodTag>` (single standardized field name everywhere — never `mood_or_nonfinite`)
  - `png: Option<PngTag>`
  - `nominalizer: Option<String>` (e.g., `"அவன்"`, `"அது"`, `"அவர்"` for participial nouns)
  - `auxiliaries: Vec<String>`
  - `postpositions: Vec<String>`
  - `clitics: Vec<String>`
- **`MorphAnalysis`** (no unstable opaque numeric `score` exposed on the public wire contract; ordered by deterministic total ranking key):
  - `lemma: String`, `pos: PosTag`, `stem_source: StemSource`, `features: GrammaticalFeatures`, `segments: Vec<MorphemeSegment>`, `punarchi_rules: Vec<String>`
- **`AnalyzeResult`**:
  - `profile: MorphProfile`, `surface: String`, `truncated: bool`, `analyses: Vec<MorphAnalysis>`
- **`StemResult`**:
  - `profile: MorphProfile`, `surface: String`, `lemma: String`, `pos: PosTag`, `stem_source: StemSource`, `stripped_suffixes: Vec<String>`, `changed: bool` (`true` iff `lemma != surface` after NFC normalization), `truncated: bool` (`true` when a work budget ran out)
- **`CompoundConstituent` & `CompoundBoundary` & `CompoundSplitResult`**:
  - `CompoundConstituent`: `lemma`, `surface`, `pos: Option<PosTag>`, `lexicon_verified: bool`, `inflection_stripped: Vec<String>`, `start_byte`, `end_byte`, `start_unit`, `end_unit`.
  - `CompoundBoundary`: `rule_id: String`, `sutra: u16`, `projectable_break: bool` (`false` when sandhi fuses across a written unit like `கல்+அடி → கல்லடி` or recursive restoration prevents exact original-surface alignment), `break_byte: Option<usize>`, `break_unit: Option<usize>`.
  - `CompoundSplit`: `constituents: Vec<CompoundConstituent>`, `boundaries: Vec<CompoundBoundary>`, `all_lexicon_verified: bool`.
  - `CompoundSplitResult`: `profile`, `surface`, `whole_word_attested: Option<bool>` (`None` when no lexicon store was consulted), `truncated: bool`, `splits: Vec<CompoundSplit>`.
- **`GenerateRequest` / `GenerateResult`**:
  - `GenerateRequest`: `lemma`, `pos`, `verb_class: Option<VerbSubClass>`, `features: GrammaticalFeatures`, `profile`.
  - `GenerateResult`: `profile`, `surface`, `alternatives: Vec<String>`, `truncated: bool` (`true` when alternatives were cut), `segments: Vec<MorphemeSegment>`, `punarchi_rules: Vec<String>`, `verb_class_used: Option<VerbClassInfo>`, `verb_class_source: Option<StemSource>`.
- **`MorphError`**:
  - `UnknownProfile(String)`, `InputTooLong { bytes: usize, max_bytes: usize }`, `EmptyInput`, `IncompatibleFeatures(String)`, `InvalidVerbClass(String)`, `UnsupportedInflection(String)`.
  - At the unified `tamil-toolkit` dispatcher boundary, errors format as deterministic strings matching the existing dispatcher convention (and disabled operations return `unsupported operation: <op>`).

---

## 3. Deterministic Total Ranking Key & Deduplication

1. **Deduplication identity (`MorphAnalysis`)**: `(lemma, pos, features.construction, features.verb_class, features.number, features.case_number, features.case, features.tense, features.polarity, features.mood, features.png, features.nominalizer, features.auxiliaries, features.postpositions, features.clitics)`. When two derivations produce the same identity, retain the one with the stronger `stem_source` and fewer segments.
2. **Total Ranking Key (`MorphAnalysis`, and candidate selection in `morph_stem`)** (descending priority):
   1. `analysis_only == false` before `analysis_only == true`
   2. `stem_source` precedence: `LexiconVerified` (with exact POS match) > `ClosedClass` > `CuratedVerbTable` > `LexiconVerified` (headword match, non-matching POS) > `RuleInferred` > `Passthrough`
   3. Structural evidence across parts of speech: attested or listed lemma, bound postposition, inflected or doubled-consonant clitic host, case-marked clitic host, finite or conditional verb, other inflection, bare suffix match
   4. Exact irregular/construction match before generic fallback
   5. Fewer affix/auxiliary layers (minimal morphological complexity)
   6. Lexicographic tie-break on `(lemma, pos, canonical_feature_key)` — guarantees 100% deterministic ordering across platforms and runtimes.
3. **Total Ranking Key (`CompoundSplit`)** (descending priority):
   1. `all_lexicon_verified == true` > partial > none
   2. Count of `lexicon_verified` content-word constituents
   3. Fewer constituents when lexical evidence, including verified content-word count, is tied.
   4. More `projectable_break == true` boundaries & standard non-poetic *Punarchi* rules
   5. Lexicographic tie-break on `(constituent_count, break_bytes, joined_lemmas)`.

---

## 4. Build-Time Validation Invariants (`crates/tamil-morph/build.rs`)

1. Every Tamil literal in `lexicon/morph-*.toml` is canonical NFC.
2. All 12 Madras regular verb classes (`1..=12`) are covered 1-to-1 by the 12 regular `verb_class_paradigm` rows (`graul_class` `1..=7`), with unique `(graul_class, sub_class)` and `madras_class`.
3. Every `oblique_rule.chariyai_id` exists in `tamil-punarchi::tables::CHARIYAIS` (validated in `tables_integrity` integration test).
4. Every `pronoun.oblique_stems` agrees with `tamil-punarchi::tables::oblique_forms` (validated in `tables_integrity`).
5. Every `core_verb` has a valid `graul_class` (`1..=7`), valid `sub_class` (if present), valid `madras_class` (`1..=13` if present), non-empty `source_ref`, and unique `(lemma, sub_class)`.
6. All `clitic.allowed_inner_clitics` and `auxiliary.allowed_following_aux` reference declared IDs (acyclic, no dangling references).
