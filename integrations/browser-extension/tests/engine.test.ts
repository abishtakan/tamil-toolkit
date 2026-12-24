import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import { windows1252Bytes } from "../../shared/windows-1252.js";
import { inspectText } from "../src/engine/inspect.js";
import {
  api,
  convertLegacyToUnicode,
  convertNumberToWords,
  getCivilDateAndHolidays,
  initTamilEngineSync,
  repairTamil,
  sortLines,
  transliterateSuggestToTamil,
  transliterateToTamil,
} from "../src/engine/tamil-engine.js";

beforeAll(() => {
  const wasmPath = path.resolve(import.meta.dirname, "..", "src", "wasm", "tamil_toolkit_bg.wasm");
  const wasmBytes = fs.readFileSync(wasmPath);
  initTamilEngineSync(wasmBytes);
});

describe("Canonical slim WASM engine adapter", () => {
  it("US1: transliterates across phonetic-v1, tamil99, anjal-phonetic, and suratha-bamini", () => {
    expect(transliterateToTamil("vaNakkam", "phonetic-v1")).toBe("\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD");
    expect(transliterateToTamil("thamizh", "phonetic-v1")).toBe("\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD");
    expect(transliterateToTamil("vaNakkam", "anjal-phonetic")).toBe("\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD");
    expect(transliterateToTamil("se", "anjal-phonetic")).toBe("\u0B9A\u0BC6");
    expect(transliterateToTamil("Se", "anjal-phonetic")).toBe("\u0BB8\u0BC6");
    expect(transliterateToTamil("se", "phonetic-v1")).toBe("\u0B9A\u0BC6");
    expect(transliterateToTamil("Se", "phonetic-v1")).toBe("\u0BB8\u0BC6");
    expect(transliterateToTamil("vettri", "anjal-phonetic")).toBe("\u0BB5\u0BC6\u0BB1\u0BCD\u0BB1\u0BBF");
    expect(transliterateToTamil("vettri", "phonetic-v1")).toBe("\u0BB5\u0BC6\u0BB1\u0BCD\u0BB1\u0BBF");
    expect(transliterateToTamil("kaarru", "phonetic-v1")).toBe("\u0B95\u0BBE\u0BB1\u0BCD\u0BB1\u0BC1");
    expect(api.transliterate("\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF", "phonetic-v1", "to_latin")).toBe("nanRi");
    expect(transliterateToTamil("h", "tamil99")).toBe("\u0B95");
    expect(transliterateToTamil("f", "suratha-bamini")).toBe("\u0B95");
    expect(transliterateToTamil("jkpo;", "suratha-bamini")).toBe("\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD");

    expect(transliterateSuggestToTamil("vanakkam", "phonetic-v1")).toEqual([
      "\u0BB5\u0BA9\u0B95\u0BCD\u0B95\u0BAE\u0BCD",
      "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD",
    ]);
    expect(transliterateSuggestToTamil("malai", "phonetic-v1")).toEqual([
      "\u0BAE\u0BB2\u0BC8",
      "\u0BAE\u0BB4\u0BC8",
      "\u0BAE\u0BB3\u0BC8",
    ]);
  });

  it("US2: inspects true Tamil letter count, category breakdown, and Unicode health", () => {
    // \u0BA4\u0BAE\u0BBF\u0BB4\u0BCD = 3 true Tamil letters (Uyirmei + Uyirmei + Mei) vs 5 UTF-16 code units
    const clean = inspectText("\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "selection", true);
    expect(clean.letterCount).toBe(3);
    expect(clean.utf16Length).toBe(5);
    expect(clean.wordCount).toBe(1);
    expect(clean.breakdown.uyirmei).toBe(2);
    expect(clean.breakdown.mei).toBe(1);
    expect(clean.health.isNfc).toBe(true);
    expect(clean.health.totalIssues).toBe(0);

    // Visual left-kombu (\u0BC6\u0B9A) + duplicate pulli (\u0BA4\u0BCD\u0BCD)
    const broken = inspectText("\u0BC6\u0B9A\u0BA9\u0BCD\u0BCD\u0BA9\u0BC8", "active-editor", true);
    expect(broken.health.visualKombus).toBeGreaterThanOrEqual(1);
    expect(broken.health.duplicatePullis).toBeGreaterThanOrEqual(1);
    expect(broken.health.totalIssues).toBeGreaterThanOrEqual(2);

    // Clean word with attached ை before consonant must report zero visual kombus
    const cleanWord = "\u0BAA\u0BB2\u0BCD\u0B95\u0BB2\u0BC8\u0B95\u0BCD\u0B95\u0BB4\u0B95\u0BAE\u0BCD";
    const ok = inspectText(cleanWord, "active-editor", true);
    expect(ok.health.visualKombus).toBe(0);
    expect(ok.health.totalIssues).toBe(0);
    expect(repairTamil(cleanWord).text).toBe(cleanWord);
  });

  it("US3: repairs Tamil while preserving ZWJ/ZWNJ, converts legacy codecs, and sorts lines", () => {
    const zwj = String.fromCodePoint(0x200d);
    const withJoiner = `\u0BC6\u0B9A\u0BA9\u0BCD\u0BCD\u0BA9\u0BC8${zwj}`;
    const repaired = repairTamil(withJoiner);
    expect(repaired.text).toContain(zwj);
    expect(repaired.text).toContain("\u0B9A\u0BC6");
    expect(repaired.diagnostics.duplicate_pulli_count).toBeGreaterThanOrEqual(1);

    const bamini = convertLegacyToUnicode("jkpo;", "bamini");
    expect(bamini.ambiguous).toBe(false);
    expect(bamini.text).toBe("\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD");

    const sample = "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD";
    const fromBytes = (bytes: number[]) => bytes.map((b) => String.fromCharCode(b & 0xff)).join("");

    expect(convertLegacyToUnicode(fromBytes(api.unicode_to_tscii_bytes(sample)), "tscii").text).toBe(sample);
    expect(convertLegacyToUnicode(fromBytes(api.unicode_to_tab_bytes(sample)), "tab").text).toBe(sample);
    expect(convertLegacyToUnicode(fromBytes(api.unicode_to_tam_bytes(sample)), "tam").text).toBe(sample);
    expect(convertLegacyToUnicode(fromBytes(api.unicode_to_anjal_bytes(sample)), "anjal").text).toBe(sample);
    expect(convertLegacyToUnicode(api.unicode_to_vanavil_text(sample), "vanavil").text).toBe(sample);
    expect(convertLegacyToUnicode(api.unicode_to_lt_tm_text(sample), "lt_tm").text).toBe(sample);

    // Auto-detect ambiguity guard on short ASCII text
    const ambiguousAuto = convertLegacyToUnicode("abc", "auto");
    expect(ambiguousAuto.ambiguous).toBe(true);

    const sortedAgara = sortLines("\u0B95\u0BAE\u0BB2\u0BAE\u0BCD\n\u0B85\u0BAE\u0BCD\u0BAE\u0BBE\n\u0B86\u0B9F\u0BC1", "agara-v1");
    expect(sortedAgara.split("\n")).toEqual([
      "\u0B85\u0BAE\u0BCD\u0BAE\u0BBE",
      "\u0B86\u0B9F\u0BC1",
      "\u0B95\u0BAE\u0BB2\u0BAE\u0BCD",
    ]);

    const sortedUyirmei = sortLines("\u0B95\u0BCD\n\u0B95\n\u0B95\u0BBE", "uyirmei-first-v1");
    expect(sortedUyirmei.split("\n")).toEqual(["\u0B95", "\u0B95\u0BBE", "\u0B95\u0BCD"]);
  });

  it("US4: converts TN/SL numerals & currencies and loads active civil date / holidays", () => {
    const inr = convertNumberToWords("2500", "TN", "INR");
    expect(inr.words.length).toBeGreaterThan(5);

    const lkr = convertNumberToWords("2500", "SL", "LKR");
    expect(lkr.words.length).toBeGreaterThan(5);

    const supported = getCivilDateAndHolidays(2026, 4, 14, "TN");
    expect(supported.civilDateLabel.length).toBeGreaterThan(3);
    expect(supported.supportedYear).toBe(true);
    expect(supported.holidays.length).toBeGreaterThan(0);
    expect(supported.holidays[0].date).toMatch(/^\d{4}-\d{2}-\d{2}$/);

    const unsupported = getCivilDateAndHolidays(1800, 1, 1, "TN");
    expect(unsupported.supportedYear).toBe(false);
    expect(unsupported.holidays).toEqual([]);
  });
});

/** The WHATWG windows-1252 characters for 0x80..0x9F. Node's own decoder is not reliable for these. */
const HIGH_CHARACTERS =
  "\u20AC\u0081\u201A\u0192\u201E\u2026\u2020\u2021\u02C6\u2030\u0160\u2039\u0152\u008D\u017D\u008F" +
  "\u0090\u2018\u2019\u201C\u201D\u2022\u2013\u2014\u02DC\u2122\u0161\u203A\u0153\u009D\u017E\u0178";
/** Legacy bytes as a browser shows them. */
const shown = (bytes: ArrayLike<number>): string =>
  Array.from(bytes, (b) => (b >= 0x80 && b <= 0x9f ? HIGH_CHARACTERS[b - 0x80] : String.fromCharCode(b))).join("");

const RAJA = "\u0BB0\u0BBE\u0B9C\u0BBE";
const PUTHAKAM = "\u0BAA\u0BC1\u0BA4\u0BCD\u0BA4\u0B95\u0BAE\u0BCD";
const KUDUMBAM = "\u0B95\u0BC1\u0B9F\u0BC1\u0BAE\u0BCD\u0BAA\u0BAE\u0BCD";

const JAFFNA = "\u0B87\u0BB2\u0B99\u0BCD\u0B95\u0BC8 \u0BAF\u0BBE\u0BB4\u0BCD\u0BAA\u0BCD\u0BAA\u0BBE\u0BA3\u0BAE\u0BCD";
const SENTENCE =
  "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD \u0BAE\u0BCA\u0BB4\u0BBF \u0BAE\u0BBF\u0B95\u0BB5\u0BC1\u0BAE\u0BCD " +
  "\u0BAA\u0BB4\u0BC8\u0BAE\u0BC8\u0BAF\u0BBE\u0BA9\u0BA4\u0BC1";

describe("Legacy bytes shown as Windows-1252 characters", () => {
  it("maps characters to the bytes of the WHATWG windows-1252 table", () => {
    // https://encoding.spec.whatwg.org/index-windows-1252.txt
    expect(windows1252Bytes("\u20AC\u201A\u0192\u2026\u02C6\u2039\u2122\u0178")).toEqual([
      0x80, 0x82, 0x83, 0x85, 0x88, 0x8b, 0x99, 0x9f,
    ]);
    expect(windows1252Bytes("a\u00FF\u0081\u008D\u008F\u0090\u009D")).toEqual([
      0x61, 0xff, 0x81, 0x8d, 0x8f, 0x90, 0x9d,
    ]);
    expect(windows1252Bytes("a\u0BA4")).toBeNull();
  });

  it("converts TSCII whose bytes fall in 0x80..0x9F", () => {
    // TSCII 1.7: 0x80 is Tamil digit zero and 0x83 is ja (lexicon/tscii.toml).
    expect(convertLegacyToUnicode("\u00C3\u00A1\u0192\u00A1", "tscii").text).toBe(RAJA);
    expect(convertLegacyToUnicode("\u20AC", "tscii").text).toBe("\u0BE6");
  });

  it.each([
    ["tscii", (t: string) => api.unicode_to_tscii_bytes(t)],
    ["tab", (t: string) => api.unicode_to_tab_bytes(t)],
    ["tam", (t: string) => api.unicode_to_tam_bytes(t)],
    ["anjal", (t: string) => api.unicode_to_anjal_bytes(t)],
  ] as const)("restores %s text copied from a page", (encoding, encode) => {
    for (const word of [RAJA, PUTHAKAM, KUDUMBAM]) {
      expect(convertLegacyToUnicode(shown(encode(word)), encoding).text).toBe(word);
    }
    expect(convertLegacyToUnicode(shown(encode(SENTENCE)), "auto")).toMatchObject({
      text: SENTENCE, detectedEncoding: encoding, ambiguous: false,
    });
  });

  it("refuses text that cannot be in the encoding instead of changing it", () => {
    expect(() => convertLegacyToUnicode("\u00C3\u0BA4", "tscii")).toThrow(/do not exist in this legacy encoding/);
  });

  it("never reads Vanavil or LT-TM text as an 8-bit encoding", () => {
    for (const [encoding, encode] of [
      ["vanavil", (t: string) => api.unicode_to_vanavil_text(t)],
      ["lt_tm", (t: string) => api.unicode_to_lt_tm_text(t)],
    ] as const) {
      // Every character of this text also exists in Windows-1252, some of them above 0xFF.
      expect(windows1252Bytes(encode(SENTENCE))).not.toBeNull();
      expect(convertLegacyToUnicode(encode(SENTENCE), "auto")).toMatchObject({ text: SENTENCE, detectedEncoding: encoding });
      for (const word of [RAJA, PUTHAKAM, KUDUMBAM, JAFFNA]) {
        const auto = convertLegacyToUnicode(encode(word), "auto");
        // Short text may leave the choice to the user, but is never converted wrongly.
        expect(auto.ambiguous || auto.text === word).toBe(true);
      }
    }
  });
});

it("counts a consonant whose pulli is followed by a joiner as mei", () => {
  for (const joiner of [0x200c, 0x200d]) {
    const counts = inspectText(`\u0B95\u0BCD${String.fromCodePoint(joiner)}\u0BB7`, "manual", false).breakdown;
    expect(counts.mei).toBe(1);
    expect(counts.uyirmei + counts.grantha).toBe(1);
  }
});
