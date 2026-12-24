# `tamil-translit` v0.1: Orthographic Romanization & Deterministic Offline Input

Status: Phase 8 engineering contract (2026-11-22). Crate: `crates/tamil-translit`
(Rank 2, depending only on `tamil-core` Rank 0 and `tamil-norm` Rank 1).

## 1. Supported Schemes

| Scheme ID | Category | Directions | Description |
| --- | --- | --- | --- |
| `iso-15919` | Scholarly | `to_latin`, `to_tamil` | ISO 15919 Tamil orthographic romanization, lossless with the `:` separator (`ā, ī, ū, ē, ō, ḵ, ṅ, ñ, ṭ, ṇ, ṉ, ṟ, ḷ, ḻ, ś, ṣ`). |
| `madras-lexicon` | Scholarly | `to_latin`, `to_tamil` | University of Madras *Tamil Lexicon* (MTL) scheme, lossless per letter form (`ā, ī, ū, ē, ō, ḥ, ṅ, ñ, ṭ, ṇ, ṉ, ṟ, ḷ, ḻ, ś, ṣ`). |
| `itrans` | Scholarly (ASCII) | `to_latin`, `to_tamil` | ASCII ITRANS 5.3 Tamil scheme, lossless with the `_` separator (`aa, ii, uu, E, O, q, ~N, ch, ~n, T, N, ^n, R, L, zh, sh, Sh`). |
| `harvard-kyoto` | Scholarly (ASCII) | `to_latin`, `to_tamil` | ASCII Harvard-Kyoto Tamil scheme, lossless per letter form (`A, I, U, E, O, H, G, J, T, N, X, R, L, Z, M, S`). |
| `tamil99` | Keyboard Layout | `to_tamil` | Official Government of Tamil Nadu TamilNet'99 stateful keyboard layout (auto-pulli gemination & homorganic nasal+stop rules; see section 4). |
| `anjal-phonetic` | Phonetic Input | `to_tamil` | Deterministic Anjal / Murasu phonetic Roman-to-Tamil input (`s/c/ch` -> `ச`, `S` -> `ஸ`, `ee`/`oo` -> `ஏ`/`ஓ`, `w`/`W` -> `ந`/`ன`, `th/dh` -> `த`, `t/d` -> `ட`, `zh` -> `ழ`, `R, L, N`, `x/ksh` -> `க்ஷ`, homorganic clusters `nd/ndr/nt/ngg/njj`, positional `n` -> `ந`/`ன`). |
| `suratha-bamini` | Keyboard Layout | `to_tamil` | Deterministic Suratha Bamini live keystroke-to-Unicode composer (left-kombu `n`/`N`/`i` reordering, `;` pulli; see section 4). |
| `phonetic-v1` | Phonetic / Tanglish | `to_tamil`, `to_latin` | Deterministic rule-based Phonetic/Tanglish v1 input (`s/c/ch` -> `ச`, `S` -> `ஸ`, `ee`/`oo` -> `ஈ`/`ஊ`, `w/W` -> `வ`, `th/dh` -> `த`, `t/d` -> `ட`, `x/ksh` -> `க்ஷ`, homorganic clusters `nd/ndr/nt/ngg/njj`, positional `n` -> `ந`/`ன`) and readable ASCII Tamil Romanization (statistical/noisy disambiguation stays in Phase 17). |

## 2. Public Operations

- `transliterate { text, scheme, direction } -> string`
  - `text`: required string (missing/non-string -> `"expected a string input"`).
  - `scheme`: required scheme ID from the table above (unknown -> `"unsupported transliteration scheme"`).
  - `direction`: `"to_tamil"` or `"to_latin"` (unknown -> `"unsupported transliteration direction"`).
  - Requesting `"to_latin"` on keyboard-only schemes (`tamil99`, `anjal-phonetic`, `suratha-bamini`) returns `"reverse transliteration is not supported for keyboard layout"`.
- `transliterate_schemes {} -> array`
  - Returns metadata objects `{ id, category, directions }` for all 8 schemes in deterministic order.
- `transliterate_suggest { text, scheme, limit? } -> array<string>`
  - Generates the primary `to_tamil` transliteration followed by phonotactically valid Mayangoli (`ன/ண`, `ல/ள/ழ`, `ர/ற`) candidate alternatives for `phonetic-v1`, `anjal-phonetic`, or Tamil-script input, deduplicated up to `limit` (default `5`, capped at `10`; `limit <= 0` returns `"expected a positive integer limit"`).
  - Enforces Tamil phonotactic constraints: word-initial letters (`ந`, `ல`, `ர`) never mutate into illegal initials (`ண/ன/ள/ழ/ற`), homorganic nasal+stop or hard-rhotic clusters (`ந்த`, `ண்ட`, `ன்ற`, `ற்ற`) and `ர்`/`ற்` codas remain locked, geminate pairs (`ன்ன ↔ ண்ண`, `ல்ல ↔ ள்ள`) mutate as atomic units, and `ழ` never geminates.

## 3. Guarantees & Boundaries

- All Tamil outputs are NFC-normalized.
- Non-Tamil punctuation, digits, whitespace, and invisible joiners (`ZWJ`, `ZWNJ`) are preserved and never silently dropped.
- Every Tamil vowel (`அ..ஔ`), Aytham (`ஃ`), consonant (18 native + 5 Grantha), `க்ஷ`, uyirmei, and mei form round-trips losslessly across all 4 scholarly schemes (`to_tamil(to_latin(s)) == normalize_nfc(s)`).
- `iso-15919` and `itrans` also round-trip any sequence of those letters. Where two adjacent letters would read as one, `to_latin` writes the scheme's own separator between them and `to_tamil` reads it back: `அஇ` is `a:i` / `a_i`, `எம்எல்ஏ` is `em:el:ē` / `em_el_E`, and `இஸ்ஹாக்` is `is_haak` in ITRANS. No other output contains a separator.
  - Sources: the ISO 15919 colon, ["How to use ISO 15919", Notes](https://web.archive.org/web/20110513235759id_/http://homepage.ntlworld.com/stone-catend/trinotes.htm) by A. P. Stone (a guide to the standard, not the standard text); the ITRANS underscore, [ITRANS 5.3 `TRANS.TXT`](https://sources.debian.org/src/itrans/5.3-6/TRANS.TXT/).
  - A `:` or `_` anywhere else is plain text. A literal one exactly where a separator would be read gets a separator in front of it: `பெயர்:அருண்` is `peyar::aruṇ`. Hand-typed `peyar:aruṇ` therefore reads as `பெயர்அருண்`; a space after the colon keeps it.
- `madras-lexicon` and `harvard-kyoto` have no sourced separator, so some adjacent letters merge: a letter ending in `அ` before `இ` or `உ` (`மஇ` and `மை` are both `mai`), and a mei before an independent vowel (`க்அ` and `க` are both `ka`). Ordinary words contain neither; abbreviations and some names do.
- TN and SL orthography is invariant for all 8 schemes (`dialect: "COMMON"`).
- Declarative tables live in `lexicon/translit.toml` (uniform readable NFC UTF-8 Tamil per Constitution 3.0.0) and compile at build time via `crates/tamil-translit/build.rs`.

## 4. Keyboard Rules

### `tamil99`

Follows the [TamilNet 99 Annexure II keystroke rules](http://www.tamilvu.org/Tamilnet99/annex2.htm):

- The consonant symbols are the 18 Tamil consonants plus `ஸ`, `ஷ`, `ஜ`, `ஹ`, and `க்ஷ` (rule 1). A vowel after any of them gives the vowelised letter, so `Ts` is `க்ஷி` (rule 3). `ஸ்ரீ` is a letter of its own and takes no vowel.
- Repeating a consonant symbol, or typing a soft one and then its hard partner, adds the pulli automatically. That feature then rests for one stroke: `hhh` is `க்கக` and `[bhhqnkf` is `சங்ககாலம்` (rules 4, 5, 7).
- `a` after a consonant symbol only delinks it (rule 6).

### `suratha-bamini`

Agrees with every key in `lexicon/bamini.toml` and, for `#`, `@`, and `|`, with the layout's own source, [Keyman `thamizha_bamini` 2.2.2](https://github.com/keymanapp/keyboards/blob/master/release/t/thamizha_bamini/source/thamizha_bamini.kmn):

- `ூ` comes from `$` `%` `&` `^` `#` (`கூ மூ ரூ டூ சூ`), or from `+`, `}`, or `h` after any `ு` key. `ஜ ஷ ஸ ஹ` take `{` for `ு` and `_` for `ூ`.
- `s` after `n` and a consonant, or after `x`, is the `ௌ`/`ஔ` mark. When `;`, `h`, `p`, or `P` follows, it is the letter `ள` instead: `nfs` is `கௌ`, `ntsp` is `வெளி`.
- `h` before `;`, `p`, or `P` is the letter `ர`: `mth;` is `அவர்`.
- `>` types a comma, `@` a semicolon, and `|` an apostrophe. Keyman's `-` for `ு` and its doubled vowel keys are not supported: `-` stays a hyphen.
