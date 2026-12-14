# Data Model: Tamil Spellchecker & Valimigum Linter (`tamil-spell` — `senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Research**: [research.md](research.md) | **Date**: 2026-12-13

This document specifies (1) the declarative TOML rule tables under `lexicon/` compiled at build time by `crates/tamil-spell/build.rs`, (2) the narrow shared Rank 1 `tamil-norm::mayangoli` types, and (3) the runtime Rust entities, work budgets, deterministic ranking keys, and exact wire format serialized across the unified `tamil-toolkit` dispatcher and all language adapters.

---

## 1. Declarative TOML Schemas (`lexicon/spell-*.toml`)

All canonical TOML files MUST follow Constitution Principle II: UTF-8 (no BOM), LF line endings, uniform readable NFC UTF-8 Tamil for complete Tamil letters/digits/signs, and explicit escapes for detached combining marks (`U+0B82`, `U+0BBE..U+0BC2`, `U+0BC6..U+0BC8`, `U+0BCA..U+0BCD`, `U+0BD7`) and format controls. Zero executable code belongs in `lexicon/`. Every linguistic rule MUST carry a pinned source citation.

### 1.1 `lexicon/spell-phonotactics.toml`

Defines lexicon-free Tamil orthographic & phonotactic violation rules and deterministic repairs.

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `license = "Apache-2.0"`, `sources`. |
| `[[illegal_geminate]]` | table | `id`, `code` (`illegal_gemination_zha` \| `illegal_gemination_ra`), `mei` (`ழ்` \| `ர்`), `following_base` (`ழ` \| `ர`), `repair_mei` (`ள்`/`ல்` or `ற்`), `source_ref` (`"Nannool 117"`). |
| `[[non_homorganic_cluster]]` | table | `id`, `code` (`non_homorganic_nasal_stop`), `nasal_mei` (`ன்`, `ண்`, `ந்`), `stop_base` (`ட`, `த`, `ற`), `repair_nasal_mei` (`ண்`, `ந்`, `ன்`), `allow_verified_compound_seam` (`bool`, true for `ன்+த` / `ண்+த` when `morph_split_compound` verifies both halves), `source_ref` (`"Nannool 110-116"`). |
| `[[illegal_initial]]` | table | `id`, `code` (`illegal_word_initial_consonant`), `base` (`ண`, `ன`, `ற`, `ள`, `ழ`), `repair_bases` (`string[]`, e.g., `ன → ["ந"]`, `ள → ["ல"]`, `ற → ["ர"]`), `source_ref` (`"Nannool 102-106"`). Explicitly omits modern loanword initials `ர`, `ல`, `ட`, and all Grantha consonants. |
| `[final_vallinam]` | table | `code = "illegal_word_final_vallinam"`, `forbidden_mei` (`["க்", "ச்", "ட்", "த்", "ப்", "ற்", "ங்"]`), `prose_valimigum_mei` (`["க்", "ச்", "த்", "ப்"]`), `exempt_if_lexicon_attested = true`, `source_ref = "Nannool 107"`. |

### 1.2 `lexicon/spell-weights.toml`

Defines deterministic integer cost parameters (`u32`, scaled by `100`) for weighted Tamil written-unit Damerau-Levenshtein edit distance.

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `scale = 100`, `license = "Apache-2.0"`. |
| `[costs]` | table | `exact = 0`, `mayangoli_same_vowel = 25`, `cognate_or_nasal_swap = 40`, `kuril_nedil_same_consonant = 45`, `pulli_toggle_same_consonant = 50`, `same_consonant_other_vowel = 65`, `mayangoli_plus_kuril_nedil = 70`, `adjacent_transposition = 75`, `default_substitute = 100`, `insert_unit = 100`, `delete_unit = 100`. |
| `[thresholds]` | table | `max_weighted_edit_cost = 200`, `max_scalar_fuzzy_distance = 2`, `max_mayangoli_slots = 4`. |

### 1.3 `lexicon/spell-valimigum.toml`

Defines all sourced unambiguous *Valimigum* (mandatory doubling) and *Valimigaa* (mandatory non-doubling) rules, closed-class trigger lists, and explicit ambiguous/excluded lists.

| Table / Field | Type | Constraints / Semantics |
| :--- | :--- | :--- |
| `[metadata]` | table | `profile = "senthamizh-v1"`, `version = "0.1"`, `license = "Apache-2.0"`, `sources`. |
| `[eligible_right_initials]` | table | `vallinam_bases = ["க", "ச", "த", "ப"]`, `vallinam_mei = ["க்", "ச்", "த்", "ப்"]`, `excluded_grantha = ["ஸ", "ஷ", "ஜ", "ஹ", "க்ஷ", "ஸ்ரீ"]`. |
| `[[rule]]` | table | `id` (unique snake_case, e.g., `valimigum_demonstrative_interrogative_adj`), `polarity` (`"valimigum"` \| `"valimigaa"`), `trigger_kind` (`closed_list` \| `morph_case` \| `morph_mood` \| `morph_clitic` \| `morph_ezhuvai_finite` \| `suffix_pattern` \| `reduplicative`), `closed_words` (`Option<Vec<String>>`), `morph_filter` (`Option<Table>`: `case`, `case_number`, `mood`, `polarity`, `ugaram_class`, `clitics`, `requires_right_finite`), `suffix_pattern` (`Option<String>`, e.g., `"-ஆக"` or `"-படி"` excluding `அப்படி/இப்படி/எப்படி`), `priority` (`u8` `1..=100`), `source_ref` (pinned bibliographic citation), `explanation_en` (concise neutral description). |
| `[[irattai_kilavi]]` | table | Attested *Irattai Kilavi* reduplicative stems (`சல`, `பட`, `கல`, `கட`, `மட`, `தட`, `பள`, `தள`, `சட`, `நெடு`) where repeated pair `X X` is *Valimigaa*. |
| `[[ambiguous_word]]` | table | Context-dependent words (`முன்`, `பின்`, `கீழ்`, `மேல்`, `நடு`, `உள்`, `வெளி`) whose standalone prose doubling depends on clause semantics and MUST suppress high-confidence diagnostics in v0.1 (`confidence = "ambiguous"`). |

---

## 2. Narrow Shared Rank 1 API (`crates/tamil-norm/src/mayangoli.rs`)

Zero-allocation, `#![forbid(unsafe_code)]`, pure Rust predicates shared by `tamil-translit` (Rank 2) and `tamil-spell` (Rank 4):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MayangoliGroup {
    Lateral, // ல, ள, ழ
    Nasal,   // ன, ண (plus contextual dental ந helper)
    Rhotic,  // ர, ற
}

pub fn mayangoli_group(base: char) -> Option<MayangoliGroup>;
pub fn are_mayangoli_confusables(a: char, b: char) -> bool;
pub fn is_homorganic_locked_cluster(first_base: char, second_base: char) -> bool;
pub fn geminate_mayangoli_alternatives(base: char) -> Option<&'static [&'static str]>;
pub fn single_mayangoli_alternatives(
    base: char,
    at_word_start: bool,
    followed_by_pulli: bool,
) -> Option<&'static [&'static str]>;
```

- `is_homorganic_locked_cluster` returns `true` for `('ந', 'த')`, `('ண', 'ட')`, `('ன', 'ற')`, `('ற', 'ற')` (representing `ந்த`, `ண்ட`, `ன்ற`, `ற்ற`).
- `geminate_mayangoli_alternatives` returns `Some(&["ன்ன", "ண்ண"])`, `Some(&["ண்ண", "ன்ன"])`, `Some(&["ல்ல", "ள்ள"])`, `Some(&["ள்ள", "ல்ல"])` — never proposing `ழ்ழ` or `ர்ர`.
- `single_mayangoli_alternatives` preserves exact positional locks (`!at_word_start`, `ர`/`ற` pure-pulli guard) so `tamil-translit`'s `mayangoli_variants` remains 100% invariant.

---

## 3. Runtime Rust Entities & Wire Format (`crates/tamil-spell/src/types.rs`)

### 3.1 Shared Hard Caps & Work Budgets

- `MAX_SPELL_WORD_BYTES: usize = 256`
- `MAX_SPELL_TEXT_BYTES: usize = 65_536`
- `DEFAULT_MAX_SUGGESTIONS: usize = 5`; `HARD_MAX_SUGGESTIONS: usize = 16`
- `HARD_MAX_DIAGNOSTICS: usize = 256`
- `MAX_TOKENS_PER_TEXT: usize = 2_048`
- **Shared internal work budgets** (hitting any cap terminates cleanly with `truncated = true`):
  - `MAX_MAYANGOLI_VARIANTS: usize = 64`
  - `MAX_FUZZY_CANDIDATES: usize = 64`
  - `MAX_LEXICON_LOOKUPS_PER_WORD: usize = 48`
  - `MAX_MORPH_CALLS_PER_WORD: usize = 16`
  - `MAX_WEIGHTED_EDIT_COST: u32 = 200`

### 3.2 Standardized Enums (Wire Format Locked)

All wire enums use `#[serde(rename_all = "snake_case")]` except `SpellProfile` (`kebab-case`). Optional fields use `#[serde(default, skip_serializing_if = "Option::is_none")]`. Top-level collection fields serialize as `[]` when empty.

```rust
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpellProfile {
    #[default]
    SenthamizhV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellVerdict {
    Valid,
    OrthographicError,
    LikelyMisspelling,
    Unknown,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordAttestation {
    LexiconExact,
    LexiconVariant,
    ClosedClass,
    CuratedVerb,
    MorphInflected,
    MorphCompound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrthographicIssueCode {
    DuplicatePulli,
    VisualLeftKombu,
    InvalidCombiningSequence,
    IllegalGeminationZha,
    IllegalGeminationRa,
    NonHomorganicNasalStop,
    IllegalWordInitialConsonant,
    IllegalWordFinalVallinam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionKind {
    UnicodeRepair,
    PhonotacticRepair,
    Mayangoli,
    InflectedMayangoli,
    GraphemeEdit,
    CompoundRepair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValimigumKind {
    MissingValimigum,
    SpuriousValimigum,
    MismatchedValimigum,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValimigumConfidence {
    High,
    Ambiguous,
}
```

### 3.3 Exact Span & Result Structs

All byte and written-unit spans are half-open `[start, end)` in the returned normalized NFC `surface` or `text` coordinate space (aligned identically with `tamil_tokenize::SourceSpan` and `tamil_core::Letters`):

- **`TextSpan`**: `{ start_byte: usize, end_byte: usize, start_unit: usize, end_unit: usize }`
- **`OrthographicIssue`**: `{ code: OrthographicIssueCode, span: TextSpan, source_ref: String, detail: String }`
- **`SpellSuggestion`**: `{ candidate: String, edit_distance: u32, kind: SuggestionKind, attestation: Option<WordAttestation>, mayangoli_edits: usize }`
- **`MayangoliConfusable`**: `{ candidate: String, mayangoli_edits: usize, preview_gloss: Option<String> }`
- **`WordCheckResult`**: `{ profile: SpellProfile, surface: String, verdict: SpellVerdict, attestation: Option<WordAttestation>, issues: Vec<OrthographicIssue>, suggestions: Vec<SpellSuggestion>, confusables: Vec<MayangoliConfusable>, truncated: bool }`
- **`SuggestResult`**: `{ profile: SpellProfile, surface: String, truncated: bool, suggestions: Vec<SpellSuggestion> }`
- **`ValimigumDiagnostic`**: `{ kind: ValimigumKind, confidence: ValimigumConfidence, rule_id: String, source_ref: String, left_surface: String, right_surface: String, expected_left: String, replacement_pair: String, left_span: TextSpan, pair_span: TextSpan }`
- **`ValimigumResult`**: `{ profile: SpellProfile, text: String, checked_pairs: usize, truncated: bool, diagnostics: Vec<ValimigumDiagnostic> }`
- **`TextSpellingDiagnostic`**: `{ span: TextSpan, surface: String, verdict: SpellVerdict, issues: Vec<OrthographicIssue>, suggestions: Vec<SpellSuggestion>, confusables: Vec<MayangoliConfusable> }`
- **`TextCheckResult`**: `{ profile: SpellProfile, text: String, token_count: usize, truncated: bool, spelling_diagnostics: Vec<TextSpellingDiagnostic>, valimigum_diagnostics: Vec<ValimigumDiagnostic> }`
- **`SpellError`**: `UnknownProfile(String)`, `InputTooLong { bytes: usize, max_bytes: usize }`, `InvalidOption(String)`.

---

## 4. Deterministic Total Ranking Keys & Deduplication

1. **Suggestion deduplication (`SpellSuggestion`)**: Deduplicated by NFC `candidate` string. When two stages produce the same `candidate`, retain the entry with lower `edit_distance`, stronger `SuggestionKind` priority, and stronger `WordAttestation`.
2. **Suggestion total ranking key** (ascending sort — lower is better):
   1. `edit_distance: u32` (integer weighted Tamil written-unit distance)
   2. `kind` priority: `UnicodeRepair` (0) < `PhonotacticRepair` (1) < `Mayangoli` (2) < `InflectedMayangoli` (3) < `GraphemeEdit` (4) < `CompoundRepair` (5)
   3. `attestation` priority: `Some(LexiconExact)` (0) < `Some(ClosedClass)` (1) < `Some(CuratedVerb)` (2) < `Some(LexiconVariant)` (3) < `Some(MorphInflected)` (4) < `Some(MorphCompound)` (5) < `None` (6)
   4. `mayangoli_edits: usize` (fewer mutations preferred on ties)
   5. Lexicographic tie-break on `candidate` UTF-8 bytes — guarantees 100% deterministic ordering across all platforms and runtimes.
3. **Confusable total ranking key (`MayangoliConfusable`)** (ascending sort):
   1. `mayangoli_edits: usize` (1-slot confusables before 2-slot)
   2. `preview_gloss.is_none()` (entries with gloss metadata first on ties)
   3. Lexicographic tie-break on `candidate`.
4. **Diagnostic ordering (`ValimigumDiagnostic` & `TextSpellingDiagnostic`)**: Strictly ascending by `(start_byte, end_byte, kind, rule_id)` matching document reading order.

---

## 5. Build-Time Validation Invariants (`crates/tamil-spell/build.rs`)

1. Every Tamil literal in `lexicon/spell-{phonotactics,weights,valimigum}.toml` is canonical NFC.
2. Every rule `id` across all three TOML files is unique, non-empty, snake_case, and carries a non-empty `source_ref`.
3. In `lexicon/spell-weights.toml`, `exact == 0`, all non-exact costs are strictly positive (`> 0`), `mayangoli_same_vowel < cognate_or_nasal_swap < kuril_nedil_same_consonant < pulli_toggle_same_consonant < same_consonant_other_vowel < adjacent_transposition < default_substitute`, and `max_weighted_edit_cost >= default_substitute`.
4. In `lexicon/spell-valimigum.toml`, `closed_words` across `polarity = "valimigum"`, `polarity = "valimigaa"`, and `[[ambiguous_word]]` are **strictly pairwise disjoint** (no word may ever appear in both a *Valimigum* and a *Valimigaa* closed list!).
5. Every `eligible_right_initials.vallinam_bases` entry pairs 1-to-1 with `vallinam_mei` (`க↔க்`, `ச↔ச்`, `த↔த்`, `ப↔ப்`).
