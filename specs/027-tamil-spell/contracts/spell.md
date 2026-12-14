# Interface Contract: Tamil Spellchecker & Valimigum Linter (`tamil-spell`)

**Status**: Proposed Phase 16 interface for `senthamizh-v1` (shared written literary Tamil baseline, Rank 4) plus narrow `tamil-norm::mayangoli` (Rank 1). All entities, spans, and work budgets are defined in [data-model.md](../data-model.md). Every byte and written-unit span below was verified directly against `tamil-oracle.exe`.

---

## 1. Rust Crate Public APIs

### 1.1 Narrow Shared Module (`crates/tamil-norm/src/mayangoli.rs`, Rank 1)

```rust
pub use tamil_norm::mayangoli::{
    are_mayangoli_confusables, geminate_mayangoli_alternatives,
    is_homorganic_locked_cluster, mayangoli_group, single_mayangoli_alternatives,
    MayangoliGroup,
};
```

### 1.2 `crates/tamil-spell/src/lib.rs` (Rank 4, `#![forbid(unsafe_code)]`)

- `#[cfg(feature = "spelling")]` (in `default = ["spelling", "valimigum"]`):
```rust
pub fn spell_check_word(
    word: &str,
    options: &SpellWordOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<WordCheckResult, SpellError>;

pub fn spell_suggest(
    word: &str,
    options: &SpellSuggestOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<SuggestResult, SpellError>;

pub fn weighted_tamil_edit_distance(a: &str, b: &str) -> u32;
```
- `#[cfg(feature = "valimigum")]` (in `default = ["spelling", "valimigum"]`):
```rust
pub fn spell_check_valimigum(
    text: &str,
    options: &ValimigumOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<ValimigumResult, SpellError>;
```
- Available whenever `feature = "spelling"` or `feature = "valimigum"` is enabled:
```rust
pub fn spell_check_text(
    text: &str,
    options: &TextCheckOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<TextCheckResult, SpellError>;
```

### Empty & Invalid Input Behavior (Per Operation)

| Input Condition | `spell_check_word` | `spell_suggest` | `spell_check_valimigum` | `spell_check_text` |
| :--- | :--- | :--- | :--- | :--- |
| Empty or whitespace-only | `Ok(WordCheckResult { verdict: Skipped, .. })` | `Ok(SuggestResult { suggestions: [], .. })` | `Ok(ValimigumResult { checked_pairs: 0, diagnostics: [], .. })` | `Ok(TextCheckResult { token_count: 0, .. })` |
| Word `> 256` UTF-8 bytes / Text `> 65,536` UTF-8 bytes | `Err(InputTooLong)` | `Err(InputTooLong)` | `Err(InputTooLong)` | `Err(InputTooLong)` |
| Unknown `profile` | `Err(UnknownProfile)` | `Err(UnknownProfile)` | `Err(UnknownProfile)` | `Err(UnknownProfile)` |
| Non-Tamil / digits / abbreviation / internal `ZWJ`/`ZWNJ` | `Ok(verdict: Skipped)` | `Ok(suggestions: [])` | Skipped as boundary barrier | Skipped cleanly |
| Valid OOV word (pack-free or absent from pack) | `Ok(verdict: Unknown, issues: [], suggestions: [])` | `Ok(suggestions: [])` | Evaluated via closed-class / `tamil-morph` | Not emitted as spelling error |

---

## 2. Unified Dispatcher Operations (`crates/tamil-toolkit`)

Uses the existing `{ "op": string, "input": object }` envelope across Rust, CLI, `tamil-oracle`, Python, Node/Browser WASM, and Dart. Unknown keys in `"input"` are rejected with deterministic errors (matching `crates/tamil-toolkit/src/morph_dispatch.rs`). When `"use_lexicon": true` (default) and the facade's `RwLock<PackRegistry>` has mounted packs, one read guard is acquired for the duration of the call; when no packs are mounted or `"use_lexicon": false`, `lexicon = None` is passed.

| Operation | Input Fields | Output |
| :--- | :--- | :--- |
| `spell_check_word` | Required `word: string`. Optional `profile: string` (default `"senthamizh-v1"`), `max_suggestions: integer` (default `5`, cap `16`), `include_confusables: boolean` (default `false`), `use_lexicon: boolean` (default `true`). | `WordCheckResult` |
| `spell_suggest` | Required `word: string`. Optional `profile: string` (default `"senthamizh-v1"`), `max_suggestions: integer` (default `5`, cap `16`), `use_lexicon: boolean` (default `true`). | `SuggestResult` |
| `spell_check_valimigum` | Required `text: string`. Optional `profile: string` (default `"senthamizh-v1"`), `include_ambiguous: boolean` (default `false`), `max_diagnostics: integer` (default `64`, cap `256`), `use_lexicon: boolean` (default `true`). | `ValimigumResult` |
| `spell_check_text` | Required `text: string`. Optional `profile: string` (default `"senthamizh-v1"`), `check_spelling: boolean` (default `true`), `check_valimigum: boolean` (default `true`), `include_confusables: boolean` (default `false`), `include_ambiguous: boolean` (default `false`), `max_suggestions: integer` (default `5`, cap `16`), `max_diagnostics: integer` (default `64`, cap `256`), `use_lexicon: boolean` (default `true`). | `TextCheckResult` |

### Example 1: `spell_check_word` (Lexicon-Backed *Mayangoli* Misspelling)

Request:
```json
{
  "op": "spell_check_word",
  "input": { "word": "வனக்கம்", "profile": "senthamizh-v1" }
}
```

Response (with `வணக்கம்` attested in mounted `.tlpack`):
```json
{
  "profile": "senthamizh-v1",
  "surface": "வனக்கம்",
  "verdict": "likely_misspelling",
  "issues": [],
  "suggestions": [
    {
      "candidate": "வணக்கம்",
      "edit_distance": 25,
      "kind": "mayangoli",
      "attestation": "lexicon_exact",
      "mayangoli_edits": 1
    }
  ],
  "confusables": [],
  "truncated": false
}
```

### Example 2: `spell_check_valimigum` (`அந்த பையன்` — Oracle-Verified Spans)

Request:
```json
{
  "op": "spell_check_valimigum",
  "input": { "text": "அந்த பையன்", "profile": "senthamizh-v1" }
}
```

Response (`அந்த` = `[0, 12)` bytes / `[0, 3)` units; `பையன்` = `[13, 28)` bytes / `[4, 7)` units):
```json
{
  "profile": "senthamizh-v1",
  "text": "அந்த பையன்",
  "checked_pairs": 1,
  "truncated": false,
  "diagnostics": [
    {
      "kind": "missing_valimigum",
      "confidence": "high",
      "rule_id": "valimigum_demonstrative_interrogative_adj",
      "source_ref": "Nannool 163; TN Class 9; Lehmann 1993 §1.5",
      "left_surface": "அந்த",
      "right_surface": "பையன்",
      "expected_left": "அந்தப்",
      "replacement_pair": "அந்தப் பையன்",
      "left_span": { "start_byte": 0, "end_byte": 12, "start_unit": 0, "end_unit": 3 },
      "pair_span": { "start_byte": 0, "end_byte": 28, "start_unit": 0, "end_unit": 7 }
    }
  ]
}
```

### Example 3: `spell_check_valimigum` (`படித்தப் புத்தகம்` — Spurious Doubling, Oracle-Verified Spans)

Request:
```json
{
  "op": "spell_check_valimigum",
  "input": { "text": "படித்தப் புத்தகம்", "profile": "senthamizh-v1" }
}
```

Response (`படித்தப்` = `[0, 24)` bytes / `[0, 5)` units; `புத்தகம்` = `[25, 49)` bytes / `[6, 11)` units):
```json
{
  "profile": "senthamizh-v1",
  "text": "படித்தப் புத்தகம்",
  "checked_pairs": 1,
  "truncated": false,
  "diagnostics": [
    {
      "kind": "spurious_valimigum",
      "confidence": "high",
      "rule_id": "valimigaa_peyarecham",
      "source_ref": "Nannool 171; TN Class 9",
      "left_surface": "படித்தப்",
      "right_surface": "புத்தகம்",
      "expected_left": "படித்த",
      "replacement_pair": "படித்த புத்தகம்",
      "left_span": { "start_byte": 0, "end_byte": 24, "start_unit": 0, "end_unit": 5 },
      "pair_span": { "start_byte": 0, "end_byte": 49, "start_unit": 0, "end_unit": 11 }
    }
  ]
}
```

### Example 4: `spell_check_text` (`அந்த பையன் வனக்கம் சொன்னான்.` — Oracle-Verified Spans)

Request:
```json
{
  "op": "spell_check_text",
  "input": { "text": "அந்த பையன் வனக்கம் சொன்னான்.", "profile": "senthamizh-v1" }
}
```

Response (`அந்த` `[0,12)/[0,3)`, `பையன்` `[13,28)/[4,7)`, `வனக்கம்` `[29,50)/[8,13)`, `சொன்னான்` `[51,75)/[14,18)`, `.` `[75,76)/[18,19)`):
```json
{
  "profile": "senthamizh-v1",
  "text": "அந்த பையன் வனக்கம் சொன்னான்.",
  "token_count": 5,
  "truncated": false,
  "spelling_diagnostics": [
    {
      "span": { "start_byte": 29, "end_byte": 50, "start_unit": 8, "end_unit": 13 },
      "surface": "வனக்கம்",
      "verdict": "likely_misspelling",
      "issues": [],
      "suggestions": [
        {
          "candidate": "வணக்கம்",
          "edit_distance": 25,
          "kind": "mayangoli",
          "attestation": "lexicon_exact",
          "mayangoli_edits": 1
        }
      ],
      "confusables": []
    }
  ],
  "valimigum_diagnostics": [
    {
      "kind": "missing_valimigum",
      "confidence": "high",
      "rule_id": "valimigum_demonstrative_interrogative_adj",
      "source_ref": "Nannool 163; TN Class 9; Lehmann 1993 §1.5",
      "left_surface": "அந்த",
      "right_surface": "பையன்",
      "expected_left": "அந்தப்",
      "replacement_pair": "அந்தப் பையன்",
      "left_span": { "start_byte": 0, "end_byte": 12, "start_unit": 0, "end_unit": 3 },
      "pair_span": { "start_byte": 0, "end_byte": 28, "start_unit": 0, "end_unit": 7 }
    }
  ]
}
```

---

## 3. CLI Subcommands (`crates/tamil-toolkit`)

- `tamil-toolkit spell check-word <WORD> [--profile senthamizh-v1] [--max-suggestions 5] [--include-confusables] [--no-lexicon]`
- `tamil-toolkit spell suggest <WORD> [--profile senthamizh-v1] [--max-suggestions 5] [--no-lexicon]`
- `tamil-toolkit spell valimigum <TEXT> [--profile senthamizh-v1] [--include-ambiguous] [--max-diagnostics 64] [--no-lexicon]`
- `tamil-toolkit spell check <TEXT> [--profile senthamizh-v1] [--no-spelling] [--no-valimigum] [--include-confusables] [--include-ambiguous] [--max-suggestions 5] [--max-diagnostics 64] [--no-lexicon]`

---

## 4. Multi-Runtime Thin Adapter Signatures

All bindings forward directly to the single Rust JSON dispatcher (`execute`) without duplicating any linguistic logic:

- **Python** (`bindings/python/python/tamil_toolkit/{__init__.py,__init__.pyi}`):
  - `spell_check_word(word: str, *, profile: str = "senthamizh-v1", max_suggestions: int = 5, include_confusables: bool = False, use_lexicon: bool = True) -> dict[str, Any]`
  - `spell_suggest(word: str, *, profile: str = "senthamizh-v1", max_suggestions: int = 5, use_lexicon: bool = True) -> dict[str, Any]`
  - `spell_check_valimigum(text: str, *, profile: str = "senthamizh-v1", include_ambiguous: bool = False, max_diagnostics: int = 64, use_lexicon: bool = True) -> dict[str, Any]`
  - `spell_check_text(text: str, *, profile: str = "senthamizh-v1", check_spelling: bool = True, check_valimigum: bool = True, include_confusables: bool = False, include_ambiguous: bool = False, max_suggestions: int = 5, max_diagnostics: int = 64, use_lexicon: bool = True) -> dict[str, Any]`
- **TypeScript / WASM (Node + Browser identical exports in `api.ts`, `index.ts`, `web.ts`)**:
  - `spellCheckWord(word: string, options?: SpellWordOptions): WordCheckResult`
  - `spellSuggest(word: string, options?: SpellSuggestOptions): SuggestResult`
  - `spellCheckValimigum(text: string, options?: ValimigumOptions): ValimigumResult`
  - `spellCheckText(text: string, options?: TextCheckOptions): TextCheckResult`
- **Dart** (`bindings/dart-flutter/lib/tamil_toolkit.dart`):
  - `spellCheckWord(String word, {String profile = 'senthamizh-v1', int maxSuggestions = 5, bool includeConfusables = false, bool useLexicon = true})`
  - `spellSuggest(String word, {String profile = 'senthamizh-v1', int maxSuggestions = 5, bool useLexicon = true})`
  - `spellCheckValimigum(String text, {String profile = 'senthamizh-v1', bool includeAmbiguous = false, int maxDiagnostics = 64, bool useLexicon = true})`
  - `spellCheckText(String text, {String profile = 'senthamizh-v1', bool checkSpelling = true, bool checkValimigum = true, bool includeConfusables = false, bool includeAmbiguous = false, int maxSuggestions = 5, int maxDiagnostics = 64, bool useLexicon = true})`
