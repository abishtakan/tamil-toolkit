# Specification: Automatic Legacy Tamil Encoding Detection (`detect_encoding`)

## Overview

The `detect_encoding` feature in `tamil-codec` and `tamil-toolkit` provides automatic, deterministic, zero-dependency identification of legacy Tamil text encodings from raw byte slices or 16-bit CID code unit sequences. It reliably identifies 7 legacy encodings alongside native UTF-8:
- **8-bit byte-stream encodings**: Bamini (`bamini-v1`), TSCII 1.7 (`tscii-1.7-v1`), TAB (`tab-v1`), TAM (`tam-v1`), Anjal (`anjal-v1`), and native UTF-8 (`utf-8`).
- **16-bit CID code unit encodings**: LT-TM (`lt-tm-cid-v1`) and Vanavil Avvaiyar (`vanavil-avvaiyar-cid-v1`).

When detection succeeds with high confidence, `detect_and_decode` transparently converts the input to standardized Unicode NFC Tamil text.

---

## Architectural Principles & Guarantees

1. **Zero External Dependencies**:
   Detection is implemented using static prefix tables, bitmasks, transition matrices, and n-gram frequency lookup arrays compiled directly into the binary.
2. **Bounded Resource Consumption**:
   To prevent denial-of-service on large files, detection inspects a maximum of 4,096 bytes or 16-bit code units (`MAX_SAMPLE_BYTES`). The sample never cuts a UTF-8 character or a legacy word in two.
3. **Uncertain Beats Wrong**:
   A wrong profile turns text into plausible-looking nonsense, so weak evidence returns `status: "uncertain"`. English prose, single English words, source code, and other languages return reason `"no legacy tamil patterns detected"`. The English guarantee is tested on every line, word, word pair, and word triple of a real prose sample (18,698 samples, as UTF-8 and as Windows-1252), with zero detections allowed.
4. **Short Buffer Rejection**:
   Buffers shorter than 4 bytes or code units cannot establish statistical confidence and return `status: "uncertain"` with reason `"insufficient input length"`. Empty buffers return reason `"empty input"`.
5. **Delta Margin Enforcement**:
   A winning candidate must score confidence $\ge 0.60$ and maintain a separation margin $\ge 0.15$ over the runner-up candidate. If the top two candidates are tied or separated by $< 0.15$, the result is designated `status: "uncertain"` with reason `"conflicting candidates"`. A top score below $0.60$ gives `"low confidence"`, or `"no legacy tamil patterns detected"` when nothing decodes to Tamil words.
6. **Classical Tamil Orthographic Invariants**:
   - Virama (`\u{0BCD}`) must never follow a vowel sign (`\u{0BBE}..\u{0BCC}`) or independent vowel (`\u{0B85}..\u{0B94}`).
   - Tamil numerals (`\u{0BE6}..\u{0BF2}`) attached directly to Tamil consonants indicate font glyph mojibake.
   - Punctuation quotes must not appear inside word tokens sandwiched between Tamil characters.
   - Poetic elongation (Uyiralapedai, where an independent vowel follows a long vowel, e.g. `தூஉம்`) is explicitly recognized as valid Classical Tamil and not penalized.

7. **Valid UTF-8 Is UTF-8**:
   Input with a multibyte character that is valid UTF-8 never competes with the 8-bit profiles, because legacy byte runs almost never form valid UTF-8. If the sample holds any Tamil scalar the result is `utf-8` with confidence `1.0`, whatever the spelling: Grantha letters (`விஜய்`, `ஸ்டாலின்`), loans, and mostly-English text included. Otherwise it is uncertain. An incomplete last character, from a cut sample or a partial read, does not count against UTF-8.

---

## Evidence That Decoded Text Is Tamil

Every legacy table maps ordinary bytes to Tamil letters, so Tamil letters in the output prove nothing. How the consonants join does. A legacy decoding scores only if it passes this test; `lexicon/codec-detection.toml` holds the rules and says which come from Nannūl and which this project added.

- **Support**: a doubled consonant (`க்க`, `ற்ற`) inside a word counts 2, any other permitted cluster 1, a word ending in `ண் ம் ய் ர் ல் ழ் ள் ன்` 1, sandhi doubling across a space (`உலகத் தமிழ்`) 2, and a listed common word 1.
- **Malformed words**: a word that mixes scripts, begins with a vowel sign, a pulli consonant, or a letter that begins no word (Nannūl 102, 106), holds a cluster outside the table (Nannūl 110-118), or has a vowel letter inside it other than poetic lengthening. Its support does not count. Clusters with a Grantha letter are neutral.
- **Decision**: support of at least 3, at least half the number of words, and at most one malformed word in six.

One or two short words often fall below this and are uncertain. The check only judges a decoding. It never changes text.

---

## Profile Disambiguation

- **TAB vs TAM**: TAM possesses compatibility mappings covering decomposed high bytes (`0xA0..0xFF`) used natively by TAB. When a byte buffer contains high-byte decomposed markers without TAM's characteristic precomposed points (`0x41..0x7E`, `0x80..0x9F`), TAM's score is adjusted by factor $0.70$, allowing TAB to win decisively.
- **LT-TM vs Vanavil Avvaiyar**: LT-TM assigns short *i* uyirmei to `0x00C0..=0x00CF` and *lī* to `0x00E4`. Vanavil assigns short *i* uyirmei to `0x00E0..=0x00EF` and *lī* to `0x00C4`. The ranges are not uniform: `சி தி பி` are `0x00E1..=0x00E3` in LT-TM and `0x00C1..=0x00C3` in Vanavil, where the other table has `ஞி ணி நி`. A code range therefore cannot decide. The two decodings are compared by support, minus malformed words and syllables that Tamil hardly uses (`ஙி`, `ஞி`, and long *ī* after the first syllable); common words break a tie. Text that reads equally well both ways is uncertain.
- **Unified String Evaluation**: In `tamil-toolkit`, callers can pass raw strings or byte arrays. 16-bit CID profiles are evaluated only when non-ASCII (`> 0x007F`) or PUA code units (`0xE000..=0xF8FF`) are present, ensuring typewriter profiles like Bamini are not misidentified as CIDs.
- **What a String Holds**: a string whose scalars are all at most `U+00FF` may be legacy bytes read as Latin-1, so the 8-bit profiles are given those scalar values as bytes. A string with a higher scalar holds no byte stream, so only UTF-8 and the CID profiles apply. The string's own UTF-8 encoding is never passed to an 8-bit decoder. Legacy bytes read as Windows-1252 are not mapped back; pass the original bytes instead.

---

## Public API Contract

### Rust (`crates/tamil-codec`)

```rust
pub enum DetectionStatus {
    Detected,
    Uncertain,
}

pub struct EncodingCandidate {
    pub encoding: String,
    pub confidence: f64,
}

pub struct DetectionResult {
    pub status: DetectionStatus,
    pub encoding: Option<String>,
    pub confidence: f64,
    pub reason: Option<String>,
    pub candidates: Vec<EncodingCandidate>,
}

pub fn detect_encoding(bytes: &[u8]) -> DetectionResult;
pub fn detect_encoding_cids(codes: &[u16]) -> DetectionResult;
pub fn detect_encoding_text(text: &str) -> DetectionResult;
pub fn detect_and_decode(bytes: &[u8]) -> Result<String, String>;
pub fn detect_and_decode_cids(codes: &[u16]) -> Result<String, String>;
pub fn detect_and_decode_text(text: &str) -> Result<String, String>;
```

### Unified Dispatcher (`crates/tamil-toolkit`)

Operations registered in `OPERATIONS`:
- `"detect_encoding"`: accepts `{"bytes": [...]}` or `{"codes": [...]}` or `{"text": "..."}`. Returns `DetectionResult` JSON.
- `"detect_and_decode"`: accepts `{"bytes": [...]}` or `{"codes": [...]}` or `{"text": "..."}`. Returns `{"text": "..."}` or error JSON.

### Multi-Runtime Bindings

- **Python (`tamil_toolkit`)**:
  - `detect_encoding(data: Union[bytes, str, Sequence[int]]) -> Dict[str, Any]`
  - `detect_and_decode(data: Union[bytes, str, Sequence[int]]) -> str`
- **WebAssembly / TypeScript (`tamil-toolkit`)**:
  - `detectEncoding(input: Uint8Array | Uint16Array | number[] | string): DetectionResult`
  - `detectAndDecode(input: Uint8Array | Uint16Array | number[] | string): string`
- **Dart (`tamil_toolkit`)**:
  - `detectEncoding(dynamic input): DetectionResult`
  - `detectAndDecode(dynamic input): String`
