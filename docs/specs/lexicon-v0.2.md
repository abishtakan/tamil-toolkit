# Lexicon v0.2: Rank 2 `tamil-lexicon` Crate, `TMLPACK2` Compact Runtime Format & `LexiconStore`

Status: specification for Rank 2 crate extraction (`crates/tamil-lexicon`) and compact external `.tlpack` v2 runtime packs (`TMLPACK2`). Supersedes neither `docs/specs/lexicon-v0.1.md` nor the `TMLPACK1` audit-provenance contract; both `TMLPACK1` and `TMLPACK2` are supported side-by-side.

## 1. Crate Boundary & Architectural Invariants

- **Crate**: `crates/tamil-lexicon` (`Rank 2`, `Apache-2.0`, `#![forbid(unsafe_code)]`).
- **Allowed internal dependencies**: `tamil-core` (`Rank 0`) and `tamil-norm` (`Rank 1`) only.
- **Forbidden inside `tamil-lexicon`**:
  - No `build.rs` and no `include_bytes!` of `CC-BY-SA-4.0` or unresolved historical datasets.
  - No `csv` crate, no `source_records` raw-CSV exporter, and no network I/O.
  - Published `crates.io`, `PyPI`, and `npm` packages remain strictly slim `Apache-2.0` reader-only packages (`0` embedded third-party/unresolved bytes by default).
- **WASM safety**: All compression/decompression uses pure-Rust `flate2` (`rust_backend` / `miniz_oxide`), zero C FFI, and zero `unsafe`. Native filesystem helpers (`load_pack_file`, `load_pack_dir`) are gated behind the additive `std-fs` feature (`default = ["std-fs"]`).

## 2. Provenance & Rights Tiers

Every `TMLPACK2` pack declares two classification fields in its metadata. They are claims made by whoever built the pack. Nothing in the file proves them, and the checksum does not either: anyone can write a pack with a matching SHA-256. Trust a pack's tier only as far as you trust the place it came from.

- **`pack_tier`**:
  - `"verified_open"`: Verified open-licensed datasets (e.g., `en.wiktionary.org` and `ta.wiktionary.org` under `CC-BY-SA-4.0`).
  - `"local_historical"`: Cleaned, deduplicated, categorized packs derived from the owner-supplied 307,243-row historical bundle (`data/sources/tamil-lexicon/`) for local/self-hosted use only.
- **`rights_status`**:
  - `"CC-BY-SA-4.0"` (or other verified SPDX identifier) for `"verified_open"` packs.
  - `"unresolved"` for `"local_historical"` packs.

The builder and the loader reject a pack whose fields contradict each other. A `"verified_open"` pack must not have a blank or `"unresolved"` `rights_status`, nor a `license` that is blank or starts with `UNRESOLVED`. A `"local_historical"` pack must have the `rights_status` `"unresolved"`.

`TMLPACK1` metadata has no such fields, only a free-text `reuse_basis` for each source that starts with a licence identifier. A `TMLPACK1` pack is `"verified_open"` under `CC-BY-SA-4.0` only if it names at least one source and every `reuse_basis` starts with exactly that identifier. Any other `TMLPACK1` pack is `"local_historical"` and `"unresolved"`.

Consumers MUST NEVER present `"local_historical"` records as `"verified_open"` or fabricate human approval / third-party redistribution licenses. Callers may filter queries by `tier`: `"open"`, `"local"`, or `"all"` (default `"all"` across whatever packs the caller explicitly loaded into their `PackRegistry`).

## 3. Binary Format `TMLPACK2` (`index_format_version = 2`)

Deterministic little-endian binary container. A pack is untrusted input. Loading validates its structure completely (section 3.3), so that queries can rely on it.

### 3.1 Header (`224` bytes, little-endian)

| Offset | Size | Field | Description |
|---:|---:|---|---|
| `0` | 8 | `magic` | ASCII `TMLPACK2` |
| `8` | 4 | `index_format_version` | `2u32` |
| `12` | 4 | `schema_version` | `2u32` |
| `16` | 4 | `flags` | Bit 0: `DEFLATE_BLOCKS (1)`, Bit 1: `HAS_FOLDED_INDEX (2)`, Bit 2: `HAS_RELATIONS (4)`, Bit 3: `HAS_ENGLISH_INDEX (8)` |
| `20` | 4 | `key_count` | Distinct exact NFC FST keys |
| `24` | 4 | `posting_count` | Total `(key -> entry_ord)` postings |
| `28` | 4 | `entry_count` | Total `CompactEntry` records |
| `32` | 4 | `block_count` | Compressed payload block count |
| `36` | 4 | `relation_count` | Total `CompactRelation` records |
| `40` | 4 | `folded_key_count` | Distinct *Mayangoli*-folded FST keys (`0` if flag bit 1 unset) |
| `44` | 4 | `reserved` | Must be `0` |
| `48..192` | `9 * 16` | Section table | Contiguous `(offset: u64, len: u64)` pairs for: `fst`, `ranges`, `postings`, `entry_loc`, `block_index`, `blocks`, `folded_index`, `relations`, `metadata` |
| `192..224` | 32 | `checksum_sha256` | SHA-256 of `bytes[0..192] || bytes[224..]`. Detects corruption; it is not a signature |

### 3.2 Sections

1. **`fst`**: `fst::Map` mapping sorted UTF-8 NFC exact keys (canonical `headword` plus any `forms` with `role == "variant"`) to key ordinals `0..key_count`.
2. **`ranges`**: `key_count * 8` bytes of `(start: u32, count: u32)` into `postings`.
3. **`postings`**: `posting_count * 4` bytes of strictly increasing `entry_ord: u32` per key.
4. **`entry_loc`**: `entry_count * 12` bytes of `(block_idx: u32, offset_in_block: u32, byte_len: u32)`.
5. **`block_index`**: `block_count * 16` bytes of `(compressed_offset: u64, compressed_len: u32, raw_len: u32)`.
6. **`blocks`**: Concatenated deterministic raw-deflate compressed payload blocks (~32 KiB uncompressed target per block, fixed level 6). Point lookup decompresses only the single block containing the requested entry.
7. **`folded_index`** (optional, flag bit 1): Framed `[fst_len: u64, ranges_len: u64, postings_len: u64, fst, ranges, postings]` indexed by `tamil_norm::fold_for_search(key, FoldingProfile::Mayangoli)`.
8. **`relations`** (optional, flag bit 2): Framed `[fst_len: u64, loc_len: u64, block_index_len: u64, blocks_len: u64, fst, loc, block_index, blocks]` mapping NFC `source_headword` to a JSON array of `CompactRelation`. `loc` holds one row per key in the format of `entry_loc`.
9. **`english_index`** (optional, flag bit 3): Framed like `folded_index` and keyed by lowercase ASCII words of English glosses, English definitions, and scientific names. It lies between `relations` and `metadata` and has no slot in the section table; the metadata fields `en_index_offset`, `en_index_len`, and `en_key_count` describe it. Stopwords and one-letter words are left out of the index unless a text contains nothing else, in which case all its words are indexed.
10. **`metadata`**: Compact UTF-8 JSON `CompactPackMeta`. Its `pos_counts`, `domain_counts`, `region_counts`, and `register_counts` must name every facet value in the pack, because a filtered search skips a pack whose counts lack the requested value.

### 3.3 Load validation

Loading fails unless all of the following hold. The checks take time and memory linear in the size of the pack.

- The magic, versions, flags, section bounds, section contiguity, and checksum are valid, and a section is present exactly when its flag is set.
- Every FST is a well-formed acyclic `fst` version 3 map from as many nonempty keys as its header count states to the ranks `0..count`.
- The ranges of each index divide its postings exactly and in order. Each key has at least one posting, in strictly increasing order and below `entry_count`.
- Compressed blocks fill their section in order. No block decompresses to more than 8 MiB.
- The `entry_loc` and relation `loc` rows divide the decompressed blocks exactly and in order, so no two entries share a byte.
- `pack_tier` agrees with `rights_status` and `license` (section 2).

`TMLPACK1` packs get the same FST, posting, and entry-span checks. The JSON of an entry is parsed when it is read; an invalid entry makes that query fail.

## 4. `LexiconStore` Trait & `PackRegistry`

`tamil-lexicon` exposes `pub trait LexiconStore` for Rank 3–5 crates (`tamil-morph`, `tamil-dialect`, `tamil-spell`, `pg_tamil`, `tamil-toolkit`):

- `list_packs() -> Vec<CompactPackSummary>`
- `contains_word(word, scope) -> bool` (O(key_len) FST probe, zero block decompression)
- `has_word_with_pos(word, pos, scope) -> bool`
- `lookup_compact(word, scope) -> Result<CompactLookupResult, String>` (exact NFC, or *Mayangoli* folded when `scope.folded == true`)
- `prefix_search(prefix, options) -> Result<PrefixSearchResult, String>` (FST prefix scan with optional `folded`, `pos`, `domain`, `region`, `register`, `tier`, `packs`, and `limit` in `1..=200`)
- `search_english(query, options) -> Result<PrefixSearchResult, String>` (reverse search over the English index)
- `fuzzy_search(word, max_distance, options) -> Result<FuzzySearchResult, String>` (section 4.1)
- `lookup_relations(word, scope) -> Result<RelationsResult, String>`

`PackRegistry` implements `LexiconStore` over any combination of dynamically mounted `TMLPACK1` and `TMLPACK2` packs loaded from bytes (`load_pack_bytes`), files (`load_pack_file`), or directories (`load_pack_dir`). A directory load mounts every selected file or, on error, none. If two files share a `pack_id`, the later path in sorted order is mounted and reported.

### 4.1 Fuzzy search

`fuzzy_search` finds every exact index key within `max_distance` (1 or 2) of the NFC query, counting insertions, deletions, substitutions, and swaps of adjacent scalars at any position, the first included. Filters apply before the limit, and the limit counts headwords. Hits are ordered by distance, then by the indexed spelling that matched, then by headword. `TMLPACK1` packs are not searched.

### 4.2 Work limits

A valid pack can still be expensive to read, so each query has fixed limits on the index entries it walks, the bytes it decompresses, and the size of the entries it decodes.

- `prefix_search` divides its limits among the packs it searches. When a limit stops it, the page has `has_more: true` and a `next_cursor` that continues without loss. Such a page can hold fewer than `limit` hits, or none.
- `search_english` and `fuzzy_search` set `truncated: true` when a limit left out possible matches. `search_english` also sets it when the query has more than 32 distinct words, of which only the first 32 are used, or when more entries match than its candidate window holds. The field is absent when it is false.
- The entries of one key cannot be divided. A lookup, definition, or relation query whose entries exceed the limits of a single key fails with an error, and the builder rejects a pack that contains such a key.

## 5. Exact Normalization & Error Rules

- Exact lookup applies canonical NFC (`tamil_norm::normalize_nfc`) only. Whitespace, case, punctuation, ZWJ (`U+200D`), ZWNJ (`U+200C`), and soft hyphen (`U+00AD`) are preserved verbatim.
- Folded lookup (`folded: true`) is strictly opt-in and uses `tamil_norm::fold_for_search(..., FoldingProfile::Mayangoli)`.
- Maximum input length is `65,536` UTF-8 bytes; inputs exceeding the bound fail closed rather than truncating.
- A pack that fails any check in section 3.3 is not mounted. Invalid UTF-8 or invalid entry JSON fails the query that reads it.

## 6. Intuitive Ergonomics: Profiles, Categories, Unified `define`, and Auto-Discovery

To make both local CLI/SDK development and browser Playground UX intuitive without hiding licensing tiers:

1. **Named Loading Profiles (`LexiconProfile`)**:
   - `"open-lite"`: Lightweight verified open bundle (`core`, `names_taxa`, `regional`; ~2.9 MB, `CC-BY-SA-4.0`).
   - `"open"`: Full verified open bundle (`open-lite` + `ta_wiktionary`; ~15.3 MB, 90k+ headwords, `CC-BY-SA-4.0`).
   - `"local"`: Only local/self-hosted historical archive packs (~30.2 MB, `unresolved`).
   - `"full"` (default): Complete combined bundle (`open` + `local`; ~45.6 MB, 241k+ unique headwords + 19.8k relations).
2. **Conceptual Categories (`LexiconCategory`)**:
   - Every pack maps deterministically via `pack_category(pack_id)` to one of 7 logical categories:
     - `dictionary` (`core`, `ta_wiktionary`, `local_core`)
     - `terminology` (`terminology`, `local_terminology`)
     - `phrases` (`local_phrases`)
     - `regional` (`regional`, `local_dialect`)
     - `names_taxa` (`names_taxa`, `local_names_taxa`)
     - `heritage` (`local_literary`, `local_loans`)
     - `relations` (`local_relations`)
   - `QueryScope.category` filters lookups, prefix searches, and unified definitions by category across both open and local tracks.
3. **Unified `WordDefinition` (`LexiconStore::define` / `op = "lexicon_define"`)**:
   - Merges raw `CompactEntry` matches across all mounted packs into one deduplicated, provenance-preserving word view containing `pos`, `meanings_en`, `meanings_ta`, `examples`, `variants`, `domains`, `regions`, `registers`, `standard_equivalents`, `pure_tamil_equivalents`, `origin_languages`, `scientific_names`, `literary_sources`, grouped `relations` (`synonyms`, `antonyms`, `related`, `hypernyms`), explicit `has_verified_open` / `has_local_historical` flags, and per-pack `sources`.
   - Every `WordMeaning` and `WordSourceRef` preserves its owning `pack_id`, `category`, `pack_tier`, and `rights_status`.
4. **Zero-Config Pack Auto-Discovery (`auto_discover_pack_dir` / `op = "lexicon_init"`)**:
   - Searches in deterministic order: `TAMIL_LEXICON_DIR` → `./dist/lexicon-packs` & `./lexicon-packs` (walking up to 3 parent directories) → `~/.tamil-toolkit/lexicon-packs`.
   - `tamil-toolkit lexicon doctor` reports discovered directory, available profiles, categories, counts, and setup hints.


## Pack scope, verification, and search continuation

Definition relations respect explicit pack selection and the selected rights
tier. Each returned relation contributes provenance from the pack and source
that supplied it. Manifest pack checksums use the binary format's internal
digest. An optional file digest covers the complete download.

Prefix search advances from the supplied cursor for both pack versions.
A selective filter must not imply that another page is available without
providing a way to reach it. English search uses its relevance order when
continuing ranked results. Supply a nonempty cursor from the previous page.
Candidate collection stays bounded per pack and uses the same bound on each page.

An English query is searched by its ordinary words, and each also matches longer
words that start with it. A query made only of stopwords, such as `this` or
`to be`, matches whole indexed words only. Packs built before stopword-only
glosses were indexed return nothing for such a query.

## Wiktionary label aliases

The English Wiktionary importer accepts `lbl` with the same Tamil language,
qualifier, and negation rules as `label`. A label on a definition applies to
that sense. A label on a headword line applies to its part-of-speech section.
For the three pinned Sri Lanka recoveries, the regional pack adds only the
attested senses. The existing core senses for page 8371722 retain their
separate entry and source attribution.

## Reviewed technical spacing variants

The shared-meaning review ledger contains source-specific display
alignments backed by matching headwords and glosses in two source
collections or by a redirect in the pinned Tamil Wiktionary snapshot.
Full pack builds check the recorded witness entries. These alignments
preserve the source record and index its previous spelling on both the
aligned entry and its recorded witnesses for lookup.

The corroborated spacing ledger aligns selected historical terminology and
generated phrase headwords with an attested primary lemma or terminology
spelling. Each decision records both source locators, the shared English
gloss evidence, and the spacing-only Tamil and transliteration match.
The organizer validates both records against the pinned source build.
The affected record retains its own senses, forms and source attribution,
and its original headword remains searchable as a variant.

The sense review ledger records exact duplicate senses within individual
packs, including across reviewed whitespace variants. The organizer checks
both source records and sense positions before retaining the reviewed copy.
A redundant record with no unique sense is omitted from the compiled pack.
Its searchable spelling and forms are carried forward, and the ledger
preserves its source attribution.

Generated phrase source rows covered by `lexicon/phrase-spacing-corrections.csv`
use the attested terminology spelling before phrase entries are constructed.
Each correction names both frozen source rows, their IDs, the original phrase,
the replacement, and the phrase's English gloss, domain, and generation source.
Both files must match their recorded source pins. Only ASCII space placement
may change, and the two source records must have the same normalized English
gloss and domain. Reviewed gloss differences limited to ampersand encoding,
a parenthesized abbreviation, or an inverted two-word index term also require
matching transliterations apart from spaces. The phrase keeps its original
row identity and rights. Its
original spelling is retained as a raw source form and searchable variant.
For a `glued_phrase_deconstruction` row whose gloss simply repeats its
generated spelling, a unique terminology row with the same non-space Tamil
scalars and matching non-space transliteration supplies the spelling instead.
That witness must have a substantive English gloss and domain. The
terminology source supplies the corrected transliteration. Unlisted rows
keep their existing processing. This curation applies across recorded domains.

The local phrase and terminology packs share one display headword for each
reviewed spacing pair in `lexicon/technical-spacing-reviews.toml`. The review
names the frozen source rows and witnesses their English glosses. Each row
retains its entry ID, category, senses, rights, and source locator. Both Tamil
forms remain searchable through the exact index. This is a local historical
curation rule with no dialect-specific inference. Terms that share an English
gloss retain separate headwords unless a source-reviewed pair covers them.

Tamil prefix pages follow the matching index key and then canonical headword.
A continuation may resume within one index key when it matches several
headwords. Pass the returned cursor back unchanged.

Definition relations keep the requested category. A sense must satisfy all
selected domain, region, and register filters together. A sense without its own
facet value inherits that value from its entry. English fallback results rank
greater query-token overlap before tier and headword when match scores tie at zero.
