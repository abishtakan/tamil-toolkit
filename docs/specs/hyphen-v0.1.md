# Canonical Tamil Hyphenation Specification (`tamil-hyphen`)

## 1. Overview & Dialect Scope

This specification defines the canonical prosodic and syllabic hyphenation rules for `tamil-hyphen` across all supported runtimes (Rust, Python, WebAssembly, Playground, and the Microsoft Word Add-in).

- **Pluricentric Dialect Scope**: Orthographically invariant across **Tamil Nadu (`ta-IN`)**, **Sri Lanka (`ta-LK`, including Jaffna, Batticaloa, Vanni, and Up-Country)**, and global diaspora Tamil (`COMMON`).

---

## 2. Default Configuration (`left_min = 3, right_min = 3`)

- **Default Delimiter**: `U+00AD` (Soft Hyphen)
- **Default Leading Margin (`left_min`)**: `3` tailored Tamil letters (*Ezhuthu*)
- **Default Trailing Margin (`right_min`)**: `3` tailored Tamil letters (*Ezhuthu*)
- **Minimum Word Length (`MIN_WORD_LETTERS`)**: `left_min + right_min = 6` tailored Tamil letters. Any Tamil word with fewer than 6 tailored Tamil letters (`உலகம்`, `சமூகம்`, `வணிகம்`, `திட்டம்`, `வரலாறு`, `தலைமுறை`, `அறிவியல்`, `விவசாயம்`, `பாதுகாக்க`) remains **100% unbroken**.

---

## 3. The 5-Step Tamil *Asai* (`நேரசை` / `நிரையசை`) Partitioning Algorithm

For words with $\ge \text{left\_min} + \text{right\_min}$ tailored Tamil letters:

1. **Step 1 — Raw Phonetic Syllable Extraction (*Olippasai*)**:
   - Normalize input to Unicode NFC and strip any pre-existing soft hyphens (`U+00AD`), optional hyphens (`U+001F`), or zero-width spaces (`U+200B`). A word with no Tamil letter is not analysed, so its marks stay. `hyphenate_word` returns the cleaned word; the text functions in section 4 keep the marks.
   - Partition tailored Tamil letters into raw phonetic syllables: each vowel-bearing letter (`Uyir`, `Uyirmei`, or `AtomicGrantha` `க்ஷ` / `ஸ்ரீ` / `ஶ்ரீ`) absorbs **all** immediately following contiguous pure consonants (`Mei` ending in pulli `\u{0BCD}`) and `Aytham` (`\u{0B83}`).
2. **Step 2 — Word-Initial Participle Stem Binding (`CVC + u/i`)**:
   - If the first raw syllable is a 2-letter closed syllable (`1 Uyir/Uyirmei + 1 Mei/Aytham`, e.g., `கண்`, `இன்`, `கன்`) and the second raw syllable is a 1-letter open syllable ending in `-உ` (`\u{0BC1}`) or `-இ` (`\u{0BBF}`) (e.g., `டு`, `றி`, `னி`), bind them into a single 3-letter stem (`கண்டு-பிடிப்பு`, `இன்றி-யமையாத`, `கன்னி-யாகுமரி`).
3. **Step 3 — Forward *Nirai-asai* Grouping**:
   - Any remaining 1-letter open syllable (having no `Mei` or `Aytham` coda) joins forward with the immediately following syllable (`"குறில் தனித்து அசையாகாது"` $\rightarrow$ `கலைக்`, `கழ`, `திருச்`, `சிராப்`, `ஒருங்`, `கிணைக்`).
4. **Step 4 — Edge & Internal Segment Merging**:
   - **Next-Line Tail Merge (`< right_min`)**: While the final *Asai* has fewer than `right_min` tailored letters (`-கம்`, `-பம்`, `-றல்`, `-றம்`, `-யம்`, `-கள்`, `-கல்`, `-டிப்`), merge it into the preceding *Asai* (`கழ` + `கம்` $\rightarrow$ `கழகம்`, `நுட்` + `பம்` $\rightarrow$ `நுட்பம்`).
   - **Current-Line Head Merge (`< left_min`)**: While the first *Asai* has fewer than `left_min` tailored letters (`பல்`, `பள்`, `மட்`, `நாக`), merge it into the second *Asai* (`பல்` + `கலைக்` $\rightarrow$ `பல்கலைக்`, `பள்` + `ளிக்` $\rightarrow$ `பள்ளிக்`).
   - **Internal Segment Merge (`< min(left_min, right_min)`)**: Merge any internal *Asai* shorter than $\min(\text{left\_min}, \text{right\_min})$ with its adjacent neighbor (preferring an open neighbor over a closed *Mei* coda).
5. **Step 5 — Emit Valid Break Points**:
   - Emit break points between adjacent merged *Asai* segments where `left_count >= left_min`, `right_count >= right_min`, the following segment starts with a vowel-bearing onset (`Uyir`, `Uyirmei`, or `AtomicGrantha`), and neither boundary letter contains `ZWJ` (`U+200D`) or `ZWNJ` (`U+200C`).

---

## 4. Text, Line Wrapping, and Word Documents

These rules apply to `hyphenate_text`, `wrap_text`, and DOCX processing. They restate FR-007 and FR-008 of [`specs/009-tamil-hyphen/spec.md`](../../specs/009-tamil-hyphen/spec.md).

- **Author soft hyphens stay.** Every `U+00AD` already in the text keeps its place, including a doubled one or one that breaks a syllable rule. No delimiter is added beside one. If a soft hyphen separates the two halves of a vowel sign, the word is left as typed.
- **Links are not touched.** A whitespace-delimited token containing `://`, `www.`, or `@` is copied unchanged and never broken.
- **Wrapping.** A word that does not fit is broken at the furthest point that leaves room for the delimiter, as many times as needed. If no point fits beside the previous word, the word starts a new line and is tried again. A line exceeds `max_width` only when what is left has no break that fits. Width is counted in grapheme clusters, so an invisible `U+00AD` counts as one.
- **Breaking at an author soft hyphen.** `U+00AD` is itself a break opportunity ([UAX #14](https://www.unicode.org/reports/tr14/#BA), class BA). The character stays at the end of its line and the delimiter follows it, unless the delimiter is also `U+00AD`.
- **`broken_words_count`** counts words, not breaks.
- **DOCX size limits.** An archive entry larger than 256 MiB uncompressed, or an archive larger than 1 GiB in total, is an error. Both are measured on the bytes read, not on the size the archive declares.
- **DOCX output.** The result is written to a new, uniquely named file in the output folder and renamed into place, so an existing file is either kept or fully replaced. A read-only output is an error.
