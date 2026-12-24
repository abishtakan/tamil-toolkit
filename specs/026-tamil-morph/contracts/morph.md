# Interface Contract: Tamil Morphological Engine (`tamil-morph`)

**Status**: Proposed Phase 11 interface for `senthamizh-v1` (shared written literary Tamil baseline, Rank 3). All entities, alignment rules, and work budgets are defined in [data-model.md](../data-model.md).

---

## 1. Rust Crate Public API (`crates/tamil-morph/src/lib.rs`)

### Always-On API (available with `--no-default-features`, identical output across all Cargo feature combinations)

```rust
pub fn morph_stem(
    surface: &str,
    profile: MorphProfile,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<StemResult, MorphError>;
```

### Independent Additive Feature APIs

- `#[cfg(feature = "analyze")]` (in `default = ["analyze", "compound"]`):
```rust
pub fn morph_analyze(
    surface: &str,
    options: &AnalyzeOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<AnalyzeResult, MorphError>;
```
- `#[cfg(feature = "compound")]` (in `default = ["analyze", "compound"]`):
```rust
pub fn morph_split_compound(
    surface: &str,
    options: &CompoundOptions,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<CompoundSplitResult, MorphError>;
```
- `#[cfg(feature = "generate")]` (optional additive feature):
```rust
pub fn morph_generate(
    request: &GenerateRequest,
    lexicon: Option<&dyn tamil_lexicon::LexiconStore>,
) -> Result<GenerateResult, MorphError>;
```

### Empty & Invalid Input Behavior (Per Operation)

| Input Condition | `morph_stem` | `morph_analyze` | `morph_split_compound` | `morph_generate` |
| :--- | :--- | :--- | :--- | :--- |
| Empty or whitespace-only | `Ok(StemResult { lemma: input, pos: Unknown, stem_source: Passthrough, changed: false, .. })` | `Ok(AnalyzeResult { analyses: [], truncated: false, .. })` | `Ok(CompoundSplitResult { splits: [], truncated: false, .. })` | `Err(MorphError::EmptyInput)` |
| `> 256` UTF-8 bytes | `Err(InputTooLong)` | `Err(InputTooLong)` | `Err(InputTooLong)` | `Err(InputTooLong)` |
| Unknown `profile` | `Err(UnknownProfile)` | `Err(UnknownProfile)` | `Err(UnknownProfile)` | `Err(UnknownProfile)` |
| Non-Tamil / internal `ZWJ`/`ZWNJ` | `Ok(Passthrough, changed: false)` | `Ok(single Passthrough/Unknown analysis)` | `Ok(splits: [])` | `Err(UnsupportedInflection)` |

---

## 2. Unified Dispatcher Operations (`crates/tamil-toolkit`)

Uses the existing `{ "op": string, "input": object }` envelope across Rust, CLI, `tamil-oracle`, Python, Node/Browser WASM, and Dart. When `"use_lexicon": true` (default) and the facade's `RwLock<PackRegistry>` has mounted packs, one read guard is acquired for the duration of the call; when no packs are mounted or `"use_lexicon": false`, `lexicon = None` is passed. If a facade build omits an optional feature, the dispatcher returns the standard `unsupported operation: <op>` error.

| Operation | Input Fields | Output |
| :--- | :--- | :--- |
| `morph_stem` | Required `word: string`. Optional `profile: string` (default `"senthamizh-v1"`), optional `use_lexicon: boolean` (default `true`). | `StemResult` |
| `morph_analyze` | Required `word: string`. Optional `profile: string` (default `"senthamizh-v1"`), optional `max_analyses: integer` (default `8`, cap `32`), optional `use_lexicon: boolean` (default `true`). | `AnalyzeResult` |
| `morph_split_compound` | Required `word: string`. Optional `profile: string` (default `"senthamizh-v1"`), optional `max_depth: integer` (default `3`, cap `4`), optional `max_splits: integer` (default `8`, cap `32`), optional `poetic: boolean` (default `false`), optional `use_lexicon: boolean` (default `true`). | `CompoundSplitResult` |
| `morph_generate` | Required `lemma: string`, `pos: string`, `features: object`. Optional `verb_class: string` (exact `VerbSubClass` snake_case e.g. `"class6"`), optional `profile: string` (default `"senthamizh-v1"`), optional `use_lexicon: boolean` (default `true`). | `GenerateResult` |

### Example 1: `morph_stem`

Request:
```json
{
  "op": "morph_stem",
  "input": { "word": "மரங்களிலும்", "profile": "senthamizh-v1" }
}
```

Response:
```json
{
  "profile": "senthamizh-v1",
  "surface": "மரங்களிலும்",
  "lemma": "மரம்",
  "pos": "noun",
  "stem_source": "lexicon_verified",
  "stripped_suffixes": ["உம்", "இல்", "கள்"],
  "changed": true,
  "truncated": false
}
```

### Example 2: `morph_analyze` (`படித்தார்கள்` — Oracle-Verified 36 Bytes, 7 Written Units, Fused Unit 3 `தா`)

Request:
```json
{
  "op": "morph_analyze",
  "input": { "word": "படித்தார்கள்", "profile": "senthamizh-v1" }
}
```

Response:
```json
{
  "profile": "senthamizh-v1",
  "surface": "படித்தார்கள்",
  "truncated": false,
  "analyses": [
    {
      "lemma": "படி",
      "pos": "verb",
      "stem_source": "curated_verb_table",
      "features": {
        "construction": "simple_finite",
        "verb_class": { "graul_class": 6, "sub_class": "class6", "madras_class": 11, "irregular": false },
        "verb_class_source": "curated_verb_table",
        "tense": "past",
        "polarity": "affirmative",
        "mood": "finite",
        "png": "third_pl_epicene"
      },
      "segments": [
        { "slot": "pakuti", "underlying": "படி", "surface": "படி", "gloss": "root", "start_byte": 0, "end_byte": 9, "start_unit": 0, "end_unit": 2, "fused_left": false, "fused_right": false },
        { "slot": "sandhi", "underlying": "த்", "surface": "த்", "gloss": "strong_sandhi", "start_byte": 9, "end_byte": 15, "start_unit": 2, "end_unit": 3, "fused_left": false, "fused_right": false },
        { "slot": "idainilai", "underlying": "த்", "surface": "தா", "gloss": "past", "start_byte": 15, "end_byte": 21, "start_unit": 3, "end_unit": 4, "fused_left": false, "fused_right": true },
        { "slot": "vikuti", "underlying": "ஆர்கள்", "surface": "தார்கள்", "gloss": "third_pl_epicene", "start_byte": 15, "end_byte": 36, "start_unit": 3, "end_unit": 7, "fused_left": true, "fused_right": false }
      ],
      "punarchi_rules": ["nannool_204_udalmel_uyir"]
    }
  ]
}
```

### Example 3: `morph_split_compound` (`மலர்க்கொத்து` — Oracle-Verified Byte 12, Unit 3, `nannool_224_ya_ra_zha_valimigal`)

Request:
```json
{
  "op": "morph_split_compound",
  "input": { "word": "மலர்க்கொத்து", "profile": "senthamizh-v1" }
}
```

Response:
```json
{
  "profile": "senthamizh-v1",
  "surface": "மலர்க்கொத்து",
  "whole_word_attested": false,
  "truncated": false,
  "splits": [
    {
      "constituents": [
        { "lemma": "மலர்", "surface": "மலர்", "pos": "noun", "lexicon_verified": true, "inflection_stripped": [], "start_byte": 0, "end_byte": 12, "start_unit": 0, "end_unit": 3 },
        { "lemma": "கொத்து", "surface": "க்கொத்து", "pos": "noun", "lexicon_verified": true, "inflection_stripped": [], "start_byte": 12, "end_byte": 36, "start_unit": 3, "end_unit": 7 }
      ],
      "boundaries": [
        { "rule_id": "nannool_224_ya_ra_zha_valimigal", "sutra": 224, "projectable_break": true, "break_byte": 12, "break_unit": 3 }
      ],
      "all_lexicon_verified": true
    }
  ]
}
```
*(Contrast `கல்லடி` → `["கல்", "அடி"]`: `boundaries[0].projectable_break = false`, `break_byte = null`, `break_unit = null` because `ல் + அ` fuses into written unit `ல`, preventing Phase 12 hyphenation from splitting inside a fused ligature.)*

### Example 4: `morph_generate` (`மரங்களிலும்` — 33 Bytes, 7 Written Units, Fused Boundary Units Marked)

Request:
```json
{
  "op": "morph_generate",
  "input": {
    "lemma": "மரம்",
    "pos": "noun",
    "features": {
      "number": "plural",
      "case": "locative",
      "clitics": ["உம்"]
    }
  }
}
```

Response:
```json
{
  "profile": "senthamizh-v1",
  "surface": "மரங்களிலும்",
  "alternatives": [],
  "truncated": false,
  "segments": [
    { "slot": "pakuti", "underlying": "மரம்", "surface": "மரங்", "gloss": "stem_m_to_ng", "start_byte": 0, "end_byte": 12, "start_unit": 0, "end_unit": 3, "fused_left": false, "fused_right": false },
    { "slot": "plural", "underlying": "கள்", "surface": "களி", "gloss": "plural", "start_byte": 12, "end_byte": 21, "start_unit": 3, "end_unit": 5, "fused_left": false, "fused_right": true },
    { "slot": "case", "underlying": "இல்", "surface": "ளிலு", "gloss": "locative", "start_byte": 15, "end_byte": 27, "start_unit": 4, "end_unit": 6, "fused_left": true, "fused_right": true },
    { "slot": "clitic", "underlying": "உம்", "surface": "லும்", "gloss": "um", "start_byte": 21, "end_byte": 33, "start_unit": 5, "end_unit": 7, "fused_left": true, "fused_right": false }
  ],
  "punarchi_rules": ["nannool_219_magara_nasal_assimilation", "nannool_204_udalmel_uyir"]
}
```
*(Exact byte/unit coordinates for every golden fixture are checked directly against the live Rust `tamil-oracle` / `tamil_core::Letters` iterator.)*

---

## 3. CLI, Multi-Language Adapters & `pg_tamil` FTS Surface

| Runtime | Function / Command |
| :--- | :--- |
| **CLI (`tamil-toolkit`)** | `tamil-toolkit morph stem <word>`, `tamil-toolkit morph analyze <word>`, `tamil-toolkit morph split <word>`, `tamil-toolkit morph generate --lemma <w> --pos <p> ...` |
| **Python (`tamil_toolkit`)** | `morph_stem(word, ...)`, `morph_analyze(word, ...)`, `morph_split_compound(word, ...)`, `morph_generate(lemma, pos, features, ...)` |
| **JS/TS WASM (`tamil-toolkit`)** | `morphStem(word, ...)`, `morphAnalyze(word, ...)`, `morphSplitCompound(word, ...)`, `morphGenerate(request)` (identical exports in `index.ts` and `web.ts`) |
| **Dart (`tamil_toolkit`)** | `morphStem(word, ...)`, `morphAnalyze(word, ...)`, `morphSplitCompound(word, ...)`, `morphGenerate(lemma, pos, features, ...)` |
| **PostgreSQL (`pg_tamil`, Phase 12)** | Consumes `tamil-morph = { path = "../../crates/tamil-morph", default-features = false }`. PostgreSQL dictionary wrapper maps: stemmed Tamil word → `[lemma]`, configured stopword → `[]`, unsupported/non-Tamil/overflow token → `NULL` (pass to next dictionary in FTS config). Pins `(profile, lexicon_manifest_sha256)` between index & query paths. |
