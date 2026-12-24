import { init } from "tamil-toolkit/web";
import * as tt from "tamil-toolkit/web";

export type CalendarDisplayScript = "tamil" | "romanized";
export type CalendarDisplayDigits = tt.DigitStyle;
export type CalendarDisplayStyle = "day_month_year" | "weekday_day_month_year";
export type CalendarProfileComparisonMoment =
  | { date: tt.GregorianDate; instant_unix_seconds?: never }
  | { date?: never; instant_unix_seconds: number };
export type CalendarProfileComparisonInput = CalendarProfileComparisonMoment & {
  thirukanitham_context: tt.CalendarContext;
  vakya_context: tt.VakyaCivilContext;
};
export interface CalendarProfileComparisonResult {
  comparison_basis: "same_gregorian_civil_date" | "same_utc_instant";
  moment: CalendarProfileComparisonMoment;
  profiles: Record<string, unknown>;
  differing_fields: string[];
  accuracy_assessment: "not_assessed";
}
export interface ThiruvalluvarYearInfo {
  convention_id: "tn-thiruvalluvar-thai1-thirukanitham-v1";
  calendar_definition_id: string;
  context: tt.CalendarContext;
  gregorian_date: tt.GregorianDate;
  thiruvalluvar_year: number;
  thai1_date: tt.GregorianDate;
  boundary_status: "before_thai1" | "on_or_after_thai1";
  year_number_rule: string;
  official_equivalence: "not_established";
  scope_note: string;
  known_source_conflict: string;
  sources: Array<{
    id: string;
    url: string;
    locator: string;
  }>;
}

export const calendarDefinitions = tt.calendarDefinitions;

export interface EngineStatus {
  isReady: boolean;
  isLoading: boolean;
  error: Error | null;
}

let initPromise: Promise<void> | null = null;
let isInitialized = false;

export async function initializeEngine(): Promise<void> {
  if (isInitialized) return;
  if (!initPromise) {
    initPromise = (async () => {
      try {
        await init();
        isInitialized = true;
      } catch (err) {
        initPromise = null;
        throw err;
      }
    })();
  }
  return initPromise;
}

export function isEngineReady(): boolean {
  return isInitialized;
}

// ---------------------------------------------------------------------------
// 1. Traditional Fractions & Epigraphical Symbols Types & Data
// ---------------------------------------------------------------------------

export interface TraditionalSymbol {
  codepoint: string;
  glyph: string;
  name_ta: string;
  name_en: string;
  category: "fraction" | "land" | "volume" | "currency";
  rational: {
    numerator: number;
    denominator: number;
  } | null;
  decimal_value: number | null;
  period_usage: string;
}

export const TRADITIONAL_SYMBOLS: TraditionalSymbol[] = [
  // Fractions (பின்னங்கள்)
  { codepoint: "U+11FC0", glyph: "𑿀", name_ta: "காணி", name_en: "Kani", category: "fraction", rational: { numerator: 1, denominator: 80 }, decimal_value: 0.0125, period_usage: "Classical inscriptional land & revenue fraction" },
  { codepoint: "U+11FC1", glyph: "𑿁", name_ta: "அரைக்காணி", name_en: "Araikkani", category: "fraction", rational: { numerator: 1, denominator: 160 }, decimal_value: 0.00625, period_usage: "Half of Kani (1/160)" },
  { codepoint: "U+11FC2", glyph: "𑿂", name_ta: "முந்திரி", name_en: "Munthiri", category: "fraction", rational: { numerator: 1, denominator: 320 }, decimal_value: 0.003125, period_usage: "Standard base fraction (1/320)" },
  { codepoint: "U+11FC3", glyph: "𑿃", name_ta: "கீழ்முந்திரி", name_en: "Keezh Mundhiri", category: "fraction", rational: { numerator: 1, denominator: 102400 }, decimal_value: 0.000009765625, period_usage: "Micro-fraction (1/320 of 1/320)" },
  { codepoint: "U+11FC8", glyph: "𑿈", name_ta: "மாகாணி (வீசம்)", name_en: "Makani / Veesam", category: "fraction", rational: { numerator: 1, denominator: 16 }, decimal_value: 0.0625, period_usage: "One sixteenth (1/16)" },
  { codepoint: "U+11FC9", glyph: "𑿉", name_ta: "அரைக்கால்", name_en: "Araikkal", category: "fraction", rational: { numerator: 1, denominator: 8 }, decimal_value: 0.125, period_usage: "One eighth (1/8)" },
  { codepoint: "U+11FCA", glyph: "𑿊", name_ta: "முக்கால்வீசம்", name_en: "Mukkal Veesam", category: "fraction", rational: { numerator: 3, denominator: 16 }, decimal_value: 0.1875, period_usage: "Three sixteenths (3/16)" },
  { codepoint: "U+11FCB", glyph: "𑿋", name_ta: "முக்காணி", name_en: "Mukkani", category: "fraction", rational: { numerator: 3, denominator: 80 }, decimal_value: 0.0375, period_usage: "Three Kanis (3/80)" },
  { codepoint: "U+11FCD", glyph: "𑿍", name_ta: "அரைமா", name_en: "Araima", category: "fraction", rational: { numerator: 1, denominator: 40 }, decimal_value: 0.025, period_usage: "Half of Ma (1/40)" },
  { codepoint: "U+11FCE", glyph: "𑿎", name_ta: "மா (ஒருமா)", name_en: "Oru Ma", category: "fraction", rational: { numerator: 1, denominator: 20 }, decimal_value: 0.05, period_usage: "One twentieth (1/20)" },
  { codepoint: "U+11FCF", glyph: "𑿏", name_ta: "இருமா", name_en: "Iruma", category: "fraction", rational: { numerator: 1, denominator: 10 }, decimal_value: 0.1, period_usage: "One tenth (1/10)" },
  { codepoint: "U+11FD0", glyph: "𑿐", name_ta: "மும்மா", name_en: "Mumma", category: "fraction", rational: { numerator: 3, denominator: 20 }, decimal_value: 0.15, period_usage: "Three twentieths (3/20)" },
  { codepoint: "U+11FD1", glyph: "𑿑", name_ta: "நான்மா", name_en: "Nanma", category: "fraction", rational: { numerator: 1, denominator: 5 }, decimal_value: 0.2, period_usage: "One fifth (1/5)" },
  { codepoint: "U+11FD2", glyph: "𑿒", name_ta: "கால்", name_en: "Kal (Quarter)", category: "fraction", rational: { numerator: 1, denominator: 4 }, decimal_value: 0.25, period_usage: "One quarter (1/4)" },
  { codepoint: "U+11FD3", glyph: "𑿓", name_ta: "அரை", name_en: "Arai (Half)", category: "fraction", rational: { numerator: 1, denominator: 2 }, decimal_value: 0.5, period_usage: "One half (1/2)" },
  { codepoint: "U+11FD4", glyph: "𑿔", name_ta: "முக்கால்", name_en: "Mukkal (Three Quarters)", category: "fraction", rational: { numerator: 3, denominator: 4 }, decimal_value: 0.75, period_usage: "Three quarters (3/4)" },

  // Land Measures (நில அளவை)
  { codepoint: "U+11FDE", glyph: "𑿞", name_ta: "குழி", name_en: "Kuzhi", category: "land", rational: null, decimal_value: null, period_usage: "Classical Tamil land survey area measure" },
  { codepoint: "U+11FDF", glyph: "𑿟", name_ta: "வேலி", name_en: "Veli", category: "land", rational: null, decimal_value: null, period_usage: "Equal to 2,000 Kuzhi (approx. 6.6 acres)" },

  // Volume Measures (முகத்தல் & தானிய அளவை)
  { codepoint: "U+11FD8", glyph: "𑿘", name_ta: "கலம்", name_en: "Kalam", category: "volume", rational: null, decimal_value: null, period_usage: "Grain dry capacity unit (approx. 34.5 kg or 12 Marakkal)" },
  { codepoint: "U+11FD9", glyph: "𑿙", name_ta: "பதக்கு", name_en: "Padhakku", category: "volume", rational: null, decimal_value: null, period_usage: "Dry capacity unit (2 Thooni or 1/3 Kalam)" },
  { codepoint: "U+11FDA", glyph: "𑿚", name_ta: "தூணி", name_en: "Thooni", category: "volume", rational: null, decimal_value: null, period_usage: "Dry capacity unit (approx. 4 Marakkal)" },
  { codepoint: "U+11FDB", glyph: "𑿛", name_ta: "நாழி", name_en: "Nazhi", category: "volume", rational: null, decimal_value: null, period_usage: "Daily domestic liquid/grain measure (4 Uzhakku)" },
  { codepoint: "U+11FDC", glyph: "𑿜", name_ta: "உழக்கு", name_en: "Uzhakku", category: "volume", rational: null, decimal_value: null, period_usage: "Domestic capacity unit (2 Aazhakku)" },
  { codepoint: "U+11FDD", glyph: "𑿝", name_ta: "ஆழாக்கு", name_en: "Aazhakku", category: "volume", rational: null, decimal_value: null, period_usage: "Base dry volume measure (approx. 168 ml)" },

  // Currency & Weights (நாணயம் & எடைகள்)
  { codepoint: "U+11FE0", glyph: "𑿠", name_ta: "நெல்", name_en: "Nel", category: "currency", rational: null, decimal_value: null, period_usage: "Base grain weight unit in Chola metallurgy" },
  { codepoint: "U+11FE1", glyph: "𑿡", name_ta: "கழஞ்சு", name_en: "Kazhanju", category: "currency", rational: null, decimal_value: null, period_usage: "Ancient gold coin weight unit (approx. 4.8 to 5.2 grams)" },
  { codepoint: "U+11FE2", glyph: "𑿢", name_ta: "காசு", name_en: "Kasu", category: "currency", rational: null, decimal_value: null, period_usage: "Chola & Pandyan coin denomination" },
  { codepoint: "U+11FE3", glyph: "𑿣", name_ta: "பணம்", name_en: "Panam", category: "currency", rational: null, decimal_value: null, period_usage: "Historic small coin fraction" },
  { codepoint: "U+11FE4", glyph: "𑿤", name_ta: "பொன்", name_en: "Pon", category: "currency", rational: null, decimal_value: null, period_usage: "Gold bullion / sovereign denomination" },
  { codepoint: "U+11FE5", glyph: "𑿥", name_ta: "வராகன்", name_en: "Varahan", category: "currency", rational: null, decimal_value: null, period_usage: "Gold pagoda sovereign coin" },
  { codepoint: "U+0BF9", glyph: "௹", name_ta: "ரூபாய்", name_en: "Rupee Sign", category: "currency", rational: null, decimal_value: null, period_usage: "Traditional Tamil rupee currency symbol" }
];

export function getSymbolInfo(char: string): TraditionalSymbol | null {
  const match = TRADITIONAL_SYMBOLS.find((s) => s.glyph === char || s.codepoint === char);
  if (match) return match;
  try {
    const raw = tt.execute({ op: "symbol_info", input: char }) as {
      codepoint: string;
      name: string;
      kind: string;
      rational?: { numerator: number; denominator: number } | null;
    };
    if (raw && raw.codepoint) {
      return {
        codepoint: raw.codepoint,
        glyph: char,
        name_ta: raw.name,
        name_en: raw.kind,
        category: "fraction",
        rational: raw.rational || null,
        decimal_value: raw.rational ? raw.rational.numerator / raw.rational.denominator : null,
        period_usage: "Unicode Tamil Supplement block"
      };
    }
  } catch {
    // Graceful fallback
  }
  return null;
}

// ---------------------------------------------------------------------------
// 2. Tamil Letter & Morphological Decomposition Types & Helpers
// ---------------------------------------------------------------------------

export type TamilCharKind =
  | "uyir"          // Pure vowel (அ, ஆ, ...)
  | "mei"           // Pure consonant with pulli (க், ங், ...)
  | "uyirmei"       // Syllabic consonant + vowel (க, கா, ...)
  | "aaytham"       // Visarga / Aytham (ஃ)
  | "grantha"       // Grantha consonant / syllable (ஜ, ஷ, ...)
  | "other";

export interface AnalyzedSyllable {
  index: number;
  raw: string;
  kind: TamilCharKind;
  quantity?: tt.LetterQuantity | null;
  maathirai?: number | null;
  cognate?: string | null;
  base_consonant: string | null;
  vowel: string | null;
  vowel_sign: string | null;
  vowel_sign_name_ta: string | null;
  codepoints: string[];
}

export interface WordAnalysisReport {
  word: string;
  syllables: AnalyzedSyllable[];
  total_letters: number;
  vowel_count: number;
  consonant_count: number;
  uyirmei_count: number;
  grantha_count: number;
}

const NFD_O = String.fromCharCode(0x0bc6, 0x0bbe);
const NFD_OO = String.fromCharCode(0x0bc7, 0x0bbe);
const NFD_AU = String.fromCharCode(0x0bc6, 0x0bd7);

const VOWEL_SIGN_NAMES: Record<string, string> = {
  "\u0BBE": "துணைக்கால் (ஆ-காரக் குறி)",
  "\u0BBF": "மேல்விலங்கு (இ-காரக் குறி)",
  "\u0BC0": "சுழித்த மேல்விலங்கு (ஈ-காரக் குறி)",
  "\u0BC1": "கீழ்விலங்கு (உ-காரக் குறி)",
  "\u0BC2": "கீழ்விலங்கு சுழி (ஊ-காரக் குறி)",
  "\u0BC6": "ஒற்றைக்கொம்பு (எ-காரக் குறி)",
  "\u0BC7": "இரட்டைக்கொம்பு (ஏ-காரக் குறி)",
  "\u0BC8": "இணைக்கொம்பு (ஐ-காரக் குறி)",
  "\u0BCA": "ஒற்றைக்கொம்பு + துணைக்கால் (ஒ-காரக் குறி)",
  "\u0BCB": "இரட்டைக்கொம்பு + துணைக்கால் (ஓ-காரக் குறி)",
  "\u0BCC": "ஒற்றைக்கொம்பு + ளகர மெய்க்கூறு (ஔ-காரக் குறி)",
  [NFD_O]: "ஒற்றைக்கொம்பு + துணைக்கால் (ஒ-காரக் குறி / NFD)",
  [NFD_OO]: "இரட்டைக்கொம்பு + துணைக்கால் (ஓ-காரக் குறி / NFD)",
  [NFD_AU]: "ஒற்றைக்கொம்பு + ளகர மெய்க்கூறு (ஔ-காரக் குறி / NFD)"
};

const GRANTHA_CHARS = new Set(["ஜ", "ஷ", "ஸ", "ஹ", "க்ஷ", "ஶ்ரீ", "ஶ"]);

export function getLetters(text: string): string[] {
  if (!text) return [];
  try {
    const letters = tt.execute({ op: "get_letters", input: text }) as string[];
    if (Array.isArray(letters)) return letters;
  } catch {
    // Fallback grapheme splitting
  }
  if (typeof Intl !== "undefined" && "Segmenter" in Intl) {
    const segmenter = new Intl.Segmenter("ta", { granularity: "grapheme" });
    return Array.from(segmenter.segment(text)).map((s) => s.segment);
  }
  return Array.from(text);
}

const PULLI_CHAR = String.fromCharCode(0x0bcd);

const TAMIL_CONSONANTS_LIST: { base: string; mei: string }[] = [
  { base: "க்ஷ", mei: "க்ஷ்" },
  { base: "க", mei: "க்" },
  { base: "ங", mei: "ங்" },
  { base: "ச", mei: "ச்" },
  { base: "ஞ", mei: "ஞ்" },
  { base: "ட", mei: "ட்" },
  { base: "ண", mei: "ண்" },
  { base: "த", mei: "த்" },
  { base: "ந", mei: "ந்" },
  { base: "ப", mei: "ப்" },
  { base: "ம", mei: "ம்" },
  { base: "ய", mei: "ய்" },
  { base: "ர", mei: "ர்" },
  { base: "ல", mei: "ல்" },
  { base: "வ", mei: "வ்" },
  { base: "ழ", mei: "ழ்" },
  { base: "ள", mei: "ள்" },
  { base: "ற", mei: "ற்" },
  { base: "ன", mei: "ன்" },
  { base: "ஜ", mei: "ஜ்" },
  { base: "ஷ", mei: "ஷ்" },
  { base: "ஸ", mei: "ஸ்" },
  { base: "ஹ", mei: "ஹ்" }
];

const VOWEL_SIGNS_MAP: [string, string][] = [
  [NFD_O, "ஒ"],
  [NFD_OO, "ஓ"],
  [NFD_AU, "ஔ"],
  ["", "அ"],
  ["\u0BBE", "ஆ"],
  ["\u0BBF", "இ"],
  ["\u0BC0", "ஈ"],
  ["\u0BC1", "உ"],
  ["\u0BC2", "ஊ"],
  ["\u0BC6", "எ"],
  ["\u0BC7", "ஏ"],
  ["\u0BC8", "ஐ"],
  ["\u0BCA", "ஒ"],
  ["\u0BCB", "ஓ"],
  ["\u0BCC", "ஔ"]
];

export function splitUyirmeiJs(syllable: string): [string, string] | null {
  if (!syllable) return null;
  if (syllable.endsWith(PULLI_CHAR)) return null;

  for (const { base, mei } of TAMIL_CONSONANTS_LIST) {
    if (syllable.startsWith(base)) {
      const remainder = syllable.slice(base.length);
      if (remainder.includes(PULLI_CHAR)) return null;
      for (const [sign, uyir] of VOWEL_SIGNS_MAP) {
        if (remainder === sign) {
          return [mei, uyir];
        }
      }
    }
  }
  return null;
}

export function splitUyirmei(syllable: string): [string, string] | null {
  if (!syllable) return null;
  try {
    const fn = (tt as any).split_uyirmei;
    if (typeof fn === "function") {
      const res = fn(syllable);
      if (res && typeof res === "object") {
        if (typeof res.mei === "string" && typeof res.uyir === "string") {
          return [res.mei, res.uyir];
        }
      }
    }
    const parts = tt.execute({ op: "split_uyirmei", input: syllable }) as any;
    if (parts && typeof parts === "object") {
      if (typeof parts.mei === "string" && typeof parts.uyir === "string") {
        return [parts.mei, parts.uyir];
      }
      if (Array.isArray(parts) && parts.length === 2) {
        return parts as [string, string];
      }
    }
  } catch {
    // Non-uyirmei fallback
  }
  return splitUyirmeiJs(syllable);
}

const COGNATES_MAP: Record<string, string> = {
  "க்": "ங்", "ங்": "க்",
  "ச்": "ஞ்", "ஞ்": "ச்",
  "ட்": "ண்", "ண்": "ட்",
  "த்": "ந்", "ந்": "த்",
  "ப்": "ம்", "ம்": "ப்",
  "ற்": "ன்", "ன்": "ற்"
};

export function getCognate(letter: string): string | null {
  if (!letter) return null;
  try {
    if (typeof (tt as any).get_cognate === "function") {
      const res = (tt as any).get_cognate(letter);
      if (res !== undefined) return res;
    }
    const res = tt.execute({ op: "get_cognate", input: letter });
    if (typeof res === "string" || res === null) return res;
  } catch {
    // JS fallback
  }
  return COGNATES_MAP[letter] || null;
}

export function getMaathirai(letter: string): number {
  if (!letter) return 0;
  try {
    if (typeof (tt as any).baseline_maathirai === "function") {
      const res = (tt as any).baseline_maathirai(letter);
      if (typeof res === "number") return res;
    }
    const res = tt.execute({ op: "baseline_maathirai", input: letter });
    if (typeof res === "number") return res;
  } catch {
    // JS fallback
  }
  if (letter === "ஃ") return 0.5;
  if (letter.endsWith("்") || letter.includes("\u0BCD")) return 0.5;
  const nedilVowels = new Set(["ஆ", "ஈ", "ஊ", "ஏ", "ஐ", "ஓ", "ஔ"]);
  for (const v of nedilVowels) {
    if (letter.includes(v)) return 2.0;
  }
  const nedilSigns = new Set(["\u0BBE", "\u0BC0", "\u0BC2", "\u0BC7", "\u0BC8", "\u0BCB", "\u0BCC"]);
  for (let i = 0; i < letter.length; i++) {
    if (nedilSigns.has(letter[i])) return 2.0;
  }
  return 1.0;
}

export function getLetterQuantity(letter: string): tt.LetterQuantity {
  if (!letter) return "other";
  try {
    if (typeof (tt as any).classify_quantity === "function") {
      const res = (tt as any).classify_quantity(letter);
      if (res) return res;
    }
    const res = tt.execute({ op: "classify_quantity", input: letter });
    if (typeof res === "string") return res as tt.LetterQuantity;
  } catch {
    // JS fallback
  }
  if (letter === "ஃ") return "aytham";
  if (letter.endsWith("்") || letter.includes("\u0BCD")) return "mei";
  const m = getMaathirai(letter);
  if (m === 2.0) return "nedil";
  if (m === 1.0) return "kuril";
  return "other";
}

export function getOlippasai(text: string): tt.Olippasai[] {
  if (!text) return [];
  try {
    if (typeof (tt as any).get_olippasai === "function") {
      const res = (tt as any).get_olippasai(text);
      if (Array.isArray(res)) return res;
    }
    const res = tt.execute({ op: "get_olippasai", input: text });
    if (Array.isArray(res)) return res as tt.Olippasai[];
  } catch {
    // Fallback
  }
  return [];
}

export function analyzeTamilText(text: string): WordAnalysisReport {
  const letters = getLetters(text);
  const syllables: AnalyzedSyllable[] = [];

  let vowel_count = 0;
  let consonant_count = 0;
  let uyirmei_count = 0;
  let grantha_count = 0;

  letters.forEach((syl, i) => {
    const codepoints = Array.from(syl).map(
      (c) => "U+" + c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")
    );

    // Aytham ஃ
    if (syl === "ஃ") {
      syllables.push({
        index: i,
        raw: syl,
        kind: "aaytham",
        quantity: "aytham",
        maathirai: 0.5,
        cognate: null,
        base_consonant: null,
        vowel: null,
        vowel_sign: null,
        vowel_sign_name_ta: "ஆய்த எழுத்து (தனிநிலை)",
        codepoints
      });
      return;
    }

    // Grantha check
    const isGrantha = Array.from(GRANTHA_CHARS).some((g) => syl.startsWith(g) || syl.includes(g));
    if (isGrantha) {
      grantha_count++;
      syllables.push({
        index: i,
        raw: syl,
        kind: "grantha",
        quantity: getLetterQuantity(syl),
        maathirai: getMaathirai(syl),
        cognate: null,
        base_consonant: syl,
        vowel: null,
        vowel_sign: null,
        vowel_sign_name_ta: "வடமொழி கிரந்த எழுத்து",
        codepoints
      });
      return;
    }

    // Pure vowel (உயிர்)
    if (/^[அஆஇஈஉஊஎஏஐஒஓஔ]/.test(syl) && syl.length === 1) {
      vowel_count++;
      const quantity = getLetterQuantity(syl);
      const maathirai = getMaathirai(syl);
      syllables.push({
        index: i,
        raw: syl,
        kind: "uyir",
        quantity,
        maathirai,
        cognate: null,
        base_consonant: null,
        vowel: syl,
        vowel_sign: null,
        vowel_sign_name_ta: "தனி உயிரெழுத்து (முதல் எழுத்து)",
        codepoints
      });
      return;
    }

    // Pure consonant with pulli (மெய்)
    if (syl.endsWith("்") || syl.includes("\u0BCD")) {
      consonant_count++;
      const cognate = getCognate(syl);
      syllables.push({
        index: i,
        raw: syl,
        kind: "mei",
        quantity: "mei",
        maathirai: 0.5,
        cognate,
        base_consonant: syl,
        vowel: null,
        vowel_sign: "்",
        vowel_sign_name_ta: "புள்ளி (மெய்க்குறி)",
        codepoints
      });
      return;
    }

    // Uyirmei check
    const split = splitUyirmei(syl);
    if (split) {
      uyirmei_count++;
      const [mei, uyir] = split;
      // Extract vowel diacritic sign: base consonant is mei without pulli
      const baseChar = mei.endsWith(PULLI_CHAR) ? mei.slice(0, -PULLI_CHAR.length) : mei[0];
      const signPart = syl.startsWith(baseChar) ? syl.slice(baseChar.length) : "";
      const vowelSignName = (signPart && VOWEL_SIGN_NAMES[signPart]) || (uyir === "அ" ? "அகர உயிர்மெய் (இயல்பு வடிவம்)" : null);
      const quantity = getLetterQuantity(syl);
      const maathirai = getMaathirai(syl);
      const cognate = getCognate(mei);

      syllables.push({
        index: i,
        raw: syl,
        kind: "uyirmei",
        quantity,
        maathirai,
        cognate,
        base_consonant: mei,
        vowel: uyir,
        vowel_sign: signPart || null,
        vowel_sign_name_ta: vowelSignName,
        codepoints
      });
      return;
    }

    // Other / punctuation / non-Tamil
    syllables.push({
      index: i,
      raw: syl,
      kind: "other",
      quantity: "other",
      maathirai: null,
      cognate: null,
      base_consonant: null,
      vowel: null,
      vowel_sign: null,
      vowel_sign_name_ta: null,
      codepoints
    });
  });

  return {
    word: text,
    syllables,
    total_letters: syllables.length,
    vowel_count,
    consonant_count,
    uyirmei_count,
    grantha_count
  };
}

// ---------------------------------------------------------------------------
// 3. Tamil Unicode Text Normalizer Helpers & Anomaly Diagnostics
// ---------------------------------------------------------------------------

export interface NormalizationAnomaly {
  position: number;
  type: "duplicate_pulli" | "split_vowel" | "stray_format_control" | "non_nfc";
  description_ta: string;
  description_en: string;
  snippet: string;
}

export interface NormalizationResult {
  originalText: string;
  normalizedTextNFC: string;
  normalizedTextNFD: string;
  repairedText: string;
  isClean: boolean;
  isNfc: boolean;
  isNfd: boolean;
  anomalyCount: number;
  anomalies: NormalizationAnomaly[];
  decomposedVowelsCount: number;
  originalCodepoints: string[];
  nfcCodepoints: string[];
  nfdCodepoints: string[];
  repairedCodepoints: string[];
  processingLatencyMs: number;
}

export function normalizeNfc(text: string): string {
  if (!text) return "";
  try {
    const fn = (tt as any).normalize_nfc;
    if (typeof fn === "function") {
      const res = fn(text);
      if (typeof res === "string") return res;
    }
    const res = tt.execute({ op: "normalize_nfc", input: text });
    if (typeof res === "string") return res;
  } catch {
    // JavaScript fallback
  }
  return text.normalize("NFC");
}

export function normalizeNfd(text: string): string {
  if (!text) return "";
  try {
    const fn = (tt as any).normalize_nfd;
    if (typeof fn === "function") {
      const res = fn(text);
      if (typeof res === "string") return res;
    }
    const res = tt.execute({ op: "normalize_nfd", input: text });
    if (typeof res === "string") return res;
  } catch {
    // JavaScript fallback
  }
  return text.normalize("NFD");
}

export function repairTamilTextWithDiagnostics(
  rawText: string,
  options?: tt.RepairOptions
): tt.RepairResult {
  if (!rawText) {
    return {
      text: "",
      diagnostics: {
        duplicate_pulli_count: 0,
        visual_kombu_count: 0,
        stripped_control_count: 0,
        total_repairs: 0,
      },
    };
  }
  const effectiveOpts: tt.RepairOptions = {
    collapse_duplicate_pulli: options?.collapse_duplicate_pulli ?? true,
    reorder_visual_kombu: options?.reorder_visual_kombu ?? true,
    strip_soft_hyphens: options?.strip_soft_hyphens ?? true,
    strip_joiners: options?.strip_joiners ?? true,
  };
  try {
    if (typeof (tt as any).repair_tamil_text === "function") {
      const res = (tt as any).repair_tamil_text(rawText, effectiveOpts);
      if (res && typeof res.text === "string" && res.diagnostics) {
        return res;
      }
    }
    const res = tt.execute({
      op: "repair_tamil_text",
      input: { text: rawText, options: effectiveOpts },
    }) as tt.RepairResult;
    if (res && typeof res.text === "string" && res.diagnostics) {
      return res;
    }
  } catch {
    // JS fallback
  }

  let duplicate_pulli_count = 0;
  let visual_kombu_count = 0;
  let stripped_control_count = 0;

  // 1. Collapse duplicate consecutive pulli marks (U+0BCD U+0BCD+ -> U+0BCD)
  let repaired = rawText.replace(new RegExp(PULLI_CHAR + "{2,}", "g"), (m) => {
    duplicate_pulli_count += m.length - 1;
    return PULLI_CHAR;
  });

  // 2. Remove stray invisible format controls outside legitimate sequences (ZWJ 0x200D, ZWNJ 0x200C, BOM 0xFEFF, ZWSP 0x200B, SHY 0x00AD)
  let cleaned = "";
  for (let i = 0; i < repaired.length; i++) {
    const cp = repaired.charCodeAt(i);
    if (cp === 0x200b || cp === 0x200c || cp === 0x200d || cp === 0xfeff || cp === 0x00ad) {
      stripped_control_count++;
      continue;
    }
    cleaned += repaired[i];
  }

  const text = normalizeNfc(cleaned);
  return {
    text,
    diagnostics: {
      duplicate_pulli_count,
      visual_kombu_count,
      stripped_control_count,
      total_repairs: duplicate_pulli_count + visual_kombu_count + stripped_control_count,
    },
  };
}

export function repairTamilText(
  rawText: string,
  options?: tt.RepairOptions
): string {
  return repairTamilTextWithDiagnostics(rawText, options).text;
}

export function foldForSearch(
  text: string,
  profile: tt.FoldingProfile = "comprehensive"
): string {
  if (!text) return "";
  try {
    if (typeof (tt as any).fold_for_search === "function") {
      const res = (tt as any).fold_for_search(text, profile);
      if (typeof res === "string") return res;
    }
    const res = tt.execute({
      op: "fold_for_search",
      input: { text, profile },
    });
    if (typeof res === "string") return res;
  } catch {
    // JS fallback
  }

  let out = normalizeNfc(text);
  if (profile === "mayangoli" || profile === "comprehensive") {
    out = out.replace(/[ழள]/g, "ல")
             .replace(/[ணன]/g, "ந")
             .replace(/ற/g, "ர");
  }
  if (profile === "grantha" || profile === "comprehensive") {
    out = out.replace(/ஜ/g, "ச")
             .replace(/[ஷஸ]/g, "ச")
             .replace(/ஹ/g, "")
             .replace(/க்ஷ/g, "க")
             .replace(/ஸ்ரீ/g, "சீ");
  }
  return out;
}

export function auditAndNormalizeTamil(rawText: string): NormalizationResult {
  const t0 = performance.now();
  const nfc = normalizeNfc(rawText);
  const nfd = normalizeNfd(rawText);
  const repaired = repairTamilText(rawText);
  const anomalies: NormalizationAnomaly[] = [];

  // Check 1: Duplicate pulli marks
  const dupPulliRegex = new RegExp(PULLI_CHAR + "{2,}", "g");
  let match: RegExpExecArray | null;
  while ((match = dupPulliRegex.exec(rawText)) !== null) {
    anomalies.push({
      position: match.index,
      type: "duplicate_pulli",
      description_ta: "இரட்டைப் புள்ளி (Duplicate Pulli) கண்டறியப்பட்டது",
      description_en: "Consecutive duplicate pulli (virama) marks detected",
      snippet: rawText.substring(Math.max(0, match.index - 2), Math.min(rawText.length, match.index + 3))
    });
  }

  // Check 2: Stray invisible format controls (ZWJ / ZWNJ / BOM / ZWSP)
  for (let i = 0; i < rawText.length; i++) {
    const cp = rawText.charCodeAt(i);
    if (cp === 0x200b || cp === 0x200c || cp === 0x200d || cp === 0xfeff) {
      const code = "U+" + cp.toString(16).toUpperCase().padStart(4, "0");
      anomalies.push({
        position: i,
        type: "stray_format_control",
        description_ta: `தேவையற்ற மறைமுகக் குறியீடு (${code}) கண்டறியப்பட்டது`,
        description_en: `Stray invisible format control (${code}) detected`,
        snippet: rawText.substring(Math.max(0, i - 2), Math.min(rawText.length, i + 3))
      });
    }
  }

  // Check 3: Raw != NFC difference
  if (rawText !== nfc && anomalies.length === 0) {
    anomalies.push({
      position: 0,
      type: "non_nfc",
      description_ta: "உரை நியம ஒருங்குறி வடிவில் (NFC) இல்லை; இணைத்துச் சீரமைக்கப்பட்டது",
      description_en: "Text was in decomposed / non-canonical sequence; normalized to canonical NFC",
      snippet: rawText.substring(0, Math.min(rawText.length, 12))
    });
  }

  // Check 4: Count two-part vowel decompositions in text
  let decomposedVowelsCount = 0;
  for (let i = 0; i < nfd.length; i++) {
    const cp = nfd.charCodeAt(i);
    if (cp === 0x0bc6 || cp === 0x0bc7) {
      if (i + 1 < nfd.length) {
        const nextCp = nfd.charCodeAt(i + 1);
        if (nextCp === 0x0bbe || nextCp === 0x0bd7) {
          decomposedVowelsCount++;
        }
      }
    }
  }

  const toCodepoints = (str: string) =>
    Array.from(str).map((c) => "U+" + c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0"));

  const elapsed = performance.now() - t0;

  return {
    originalText: rawText,
    normalizedTextNFC: nfc,
    normalizedTextNFD: nfd,
    repairedText: repaired,
    isClean: anomalies.length === 0 && rawText === nfc,
    isNfc: rawText === nfc,
    isNfd: rawText === nfd,
    anomalyCount: anomalies.length,
    anomalies,
    decomposedVowelsCount,
    originalCodepoints: toCodepoints(rawText),
    nfcCodepoints: toCodepoints(nfc),
    nfdCodepoints: toCodepoints(nfd),
    repairedCodepoints: toCodepoints(repaired),
    processingLatencyMs: elapsed
  };
}

// ---------------------------------------------------------------------------
// 4. Tamil Syllabic Hyphenation & Responsive Line Wrapping
// ---------------------------------------------------------------------------

export interface HyphenationPoint {
  point_index: number;
  letter_index: number;
  byte_offset: number;
}

export interface HyphenationResult {
  word: string;
  syllables: string[];
  hyphenated: string;
}

export interface WrapResult {
  lines: string[];
  wrapped: string;
}

export interface HyphenationOptions {
  delimiter?: string;
  left_min?: number;
  right_min?: number;
}

function isTamilWord(str: string): boolean {
  for (let i = 0; i < str.length; i++) {
    const cp = str.charCodeAt(i);
    if (cp >= 0x0b80 && cp <= 0x0bff) return true;
  }
  return false;
}

export function getTamilSyllables(word: string): string[] {
  const cleanWord = word.replace(/[\u00AD\u001F\u200B]/g, "");
  const letters = getLetters(cleanWord);
  if (letters.length === 0) return [];

  const isCoda = (l: string) => l.endsWith("\u0BCD") || l === "\u0B83";
  const isNucleus = (l: string) => !isCoda(l) && isTamilWord(l);

  const rawSyllables: string[] = [];
  let current: string[] = [];

  for (let i = 0; i < letters.length; i++) {
    const l = letters[i];
    if (isNucleus(l)) {
      if (current.length > 0) {
        rawSyllables.push(current.join(""));
        current = [];
      }
      current.push(l);
    } else {
      current.push(l);
    }
  }

  if (current.length > 0) {
    rawSyllables.push(current.join(""));
  }

  return rawSyllables;
}

export function getAsaiSegments(
  word: string,
  leftMin = 2,
  rightMin = 2
): string[] {
  const cleanWord = word.replace(/[\u00AD\u001F\u200B]/g, "");
  const letters = getLetters(cleanWord);
  if (letters.length === 0) return [];

  const isCoda = (l: string) => l.endsWith("\u0BCD") || l === "\u0B83";
  const isNucleus = (l: string) => !isCoda(l) && isTamilWord(l);
  const isKurriyalUorI = (syl: string[]) =>
    syl.length === 1 &&
    syl[0].length === 2 &&
    (syl[0].charCodeAt(1) === 0x0bbf || syl[0].charCodeAt(1) === 0x0bc1);

  const rawSyllables: string[][] = [];
  let current: string[] = [];

  for (let i = 0; i < letters.length; i++) {
    const l = letters[i];
    if (isNucleus(l)) {
      if (current.length > 0) {
        rawSyllables.push(current);
        current = [];
      }
      current.push(l);
    } else {
      current.push(l);
    }
  }

  if (current.length > 0) {
    rawSyllables.push(current);
  }

  const totalLetters = rawSyllables.reduce((acc, s) => acc + s.length, 0);
  const minSegLetters = Math.min(leftMin, rightMin);
  if (totalLetters < leftMin + rightMin || rawSyllables.length < 2) {
    return rawSyllables.length > 0 ? [rawSyllables.map((s) => s.join("")).join("")] : [];
  }
  if (minSegLetters <= 1) {
    return rawSyllables.map((s) => s.join(""));
  }

  const asais: string[][] = [];
  let i = 0;

  // Step 1: Word-initial CVC + -u/-i participle stem (e.g. கண்டு, இன்றி, சுதந், கன்னி)
  if (rawSyllables.length >= 3 && rawSyllables[0].length === 2 && isKurriyalUorI(rawSyllables[1])) {
    asais.push(rawSyllables[0].concat(rawSyllables[1]));
    i = 2;
  }

  // Step 2: Classical forward Nirai-asai grouping (any 1-letter open syllable joins with next syllable)
  while (i < rawSyllables.length) {
    if (rawSyllables[i].length === 1 && i + 1 < rawSyllables.length) {
      asais.push(rawSyllables[i].concat(rawSyllables[i + 1]));
      i += 2;
    } else if (rawSyllables[i].length === 1 && i === rawSyllables.length - 1 && asais.length > 0) {
      asais[asais.length - 1] = asais[asais.length - 1].concat(rawSyllables[i]);
      i += 1;
    } else {
      asais.push(rawSyllables[i]);
      i += 1;
    }
  }

  // Step 3: Never leave < rightMin on the next line (Tail merge)
  while (asais.length >= 2 && asais[asais.length - 1].length < rightMin) {
    const last = asais.pop()!;
    asais[asais.length - 1] = asais[asais.length - 1].concat(last);
  }

  // Step 4: Never leave < leftMin before the first break (Head merge)
  while (asais.length >= 2 && asais[0].length < leftMin) {
    const first = asais.shift()!;
    asais[0] = first.concat(asais[0]);
  }

  // Step 5: Merge any internal < minSegLetters segment into its neighbor
  let k = 1;
  while (k < asais.length - 1) {
    if (asais[k].length < minSegLetters) {
      const prevEndsMei = isCoda(asais[k - 1][asais[k - 1].length - 1]);
      if (!prevEndsMei) {
        asais[k - 1] = asais[k - 1].concat(asais[k]);
        asais.splice(k, 1);
      } else {
        asais[k + 1] = asais[k].concat(asais[k + 1]);
        asais.splice(k, 1);
      }
    } else {
      k++;
    }
  }

  return asais.map((a) => a.join(""));
}

export function fallbackHyphenateWord(
  word: string,
  options?: HyphenationOptions
): HyphenationResult {
  const cleanWord = word.replace(/[\u00AD\u001F\u200B]/g, "");
  const delimiter = options?.delimiter ?? "\u00AD";
  const leftMin = options?.left_min ?? 3;
  const rightMin = options?.right_min ?? 3;
  const minWordLetters = Math.max(2, leftMin + rightMin);

  const totalLetters = getLetters(cleanWord).length;
  const syllables = getTamilSyllables(cleanWord);

  if (totalLetters < minWordLetters || syllables.length <= 1) {
    return {
      word: cleanWord,
      syllables: syllables.length > 0 ? syllables : [cleanWord],
      hyphenated: cleanWord,
    };
  }

  const asais = getAsaiSegments(cleanWord, leftMin, rightMin);
  return {
    word: cleanWord,
    syllables,
    hyphenated: asais.length > 1 ? asais.join(delimiter) : cleanWord,
  };
}

export function hyphenateWord(
  word: string,
  options?: HyphenationOptions
): HyphenationResult {
  if (!word) return { word: "", syllables: [], hyphenated: "" };
  try {
    const fn = (tt as any).hyphenate_word;
    if (typeof fn === "function") {
      const res = fn(
        word,
        options?.delimiter ?? "\u00AD",
        options?.left_min ?? 3,
        options?.right_min ?? 3
      );
      if (res && (Array.isArray(res.syllables) || Array.isArray(res.segments))) {
        return {
          word: res.original || res.word || word,
          syllables: getTamilSyllables(word),
          hyphenated: res.hyphenated,
        };
      }
    }
    const res = tt.execute({
      op: "hyphenate_word",
      input: {
        word,
        delimiter: options?.delimiter ?? "\u00AD",
        left_min: options?.left_min ?? 3,
        right_min: options?.right_min ?? 3,
      },
    }) as any;
    if (res && res.hyphenated) {
      return {
        word: res.original || res.word || word,
        syllables: getTamilSyllables(word),
        hyphenated: res.hyphenated,
      };
    }
  } catch {
    // Fallback
  }
  return fallbackHyphenateWord(word, options);
}

export function getHyphenationPoints(
  word: string,
  options?: { left_min?: number; right_min?: number }
): HyphenationPoint[] {
  if (!word) return [];
  const leftMin = options?.left_min ?? 3;
  const rightMin = options?.right_min ?? 3;
  try {
    const fn = (tt as any).hyphenation_points;
    if (typeof fn === "function") {
      const res = fn(word, leftMin, rightMin);
      if (Array.isArray(res)) return res;
    }
    const res = tt.execute({
      op: "hyphenation_points",
      input: {
        word,
        left_min: leftMin,
        right_min: rightMin,
      },
    }) as any;
    if (Array.isArray(res)) return res;
  } catch {
    // Fallback
  }

  const cleanWord = word.replace(/[\u00AD\u001F\u200B]/g, "");
  const minWordLetters = Math.max(2, leftMin + rightMin);
  const asais = getAsaiSegments(cleanWord, leftMin, rightMin);
  const totalLetters = getLetters(cleanWord).length;
  if (totalLetters < minWordLetters || asais.length <= 1) {
    return [];
  }

  const encoder = new TextEncoder();
  const points: HyphenationPoint[] = [];
  let cumulativeLetters = 0;
  let cumulativeBytes = 0;
  let pointIndex = 0;

  for (let i = 0; i < asais.length - 1; i++) {
    const asai = asais[i];
    cumulativeLetters += getLetters(asai).length;
    cumulativeBytes += encoder.encode(asai).length;
    points.push({
      point_index: pointIndex++,
      letter_index: cumulativeLetters,
      byte_offset: cumulativeBytes,
    });
  }

  return points;
}

export function hyphenateText(
  text: string,
  options?: HyphenationOptions
): string {
  if (!text) return "";
  const delimiter = options?.delimiter ?? "\u00AD";
  const cleaned = text.split("\u00AD").join("");
  return cleaned.replace(/[\u0B80-\u0BFF]+/g, (match) => {
    return hyphenateWord(match, { ...options, delimiter }).hyphenated;
  });
}

export function wrapText(
  text: string,
  maxWidth: number,
  options?: HyphenationOptions
): WrapResult {
  if (!text) return { lines: [], wrapped: "" };
  try {
    const fn = (tt as any).wrap_text;
    if (typeof fn === "function") {
      const res = fn(
        text,
        maxWidth,
        options?.delimiter ?? "-",
        options?.left_min ?? 3,
        options?.right_min ?? 3
      );
      if (res && Array.isArray(res.lines)) return res;
    }
    const res = tt.execute({
      op: "wrap_text",
      input: {
        text,
        max_width: maxWidth,
        delimiter: options?.delimiter ?? "-",
        left_min: options?.left_min ?? 3,
        right_min: options?.right_min ?? 3,
      },
    }) as WrapResult;
    if (res && Array.isArray(res.lines)) return res;
  } catch {
    // Fallback
  }
  const words = text.split(/\s+/);
  const lines: string[] = [];
  let currentLine: string[] = [];
  let currentLen = 0;

  for (const w of words) {
    const wLen = getLetters(w).length;
    if (currentLen + (currentLine.length > 0 ? 1 : 0) + wLen <= maxWidth) {
      currentLine.push(w);
      currentLen += (currentLine.length > 1 ? 1 : 0) + wLen;
    } else {
      if (currentLine.length > 0) {
        lines.push(currentLine.join(" "));
      }
      currentLine = [w];
      currentLen = wLen;
    }
  }
  if (currentLine.length > 0) {
    lines.push(currentLine.join(" "));
  }

  return {
    lines,
    wrapped: lines.join("\n"),
  };
}

// ---------------------------------------------------------------------------
// 5. Thin Rust Lexicon Engine Wrappers (No Second Linguistic Logic)
// ---------------------------------------------------------------------------

const EMBEDDED_V1_PACK_IDS = new Set(["core", "names_taxa", "regional"]);

export interface LexiconV2Stats extends tt.LexiconStatsResult {
  category_counts?: Record<string, number>;
  pos_counts?: Record<string, number>;
  domain_counts?: Record<string, number>;
  region_counts?: Record<string, number>;
  register_counts?: Record<string, number>;
  has_english_index?: boolean;
}

export type V2Stats = LexiconV2Stats;

export interface LexiconV2QueryScope {
  packs?: readonly string[];
  tier?: tt.LexiconTierFilter;
  category?: tt.LexiconCategory | "all" | string;
  pos?: string;
  domain?: string;
  region?: string;
  register?: string;
  folded?: boolean;
}

export interface LexiconV2SearchOptions extends LexiconV2QueryScope {
  limit?: number;
  after_key?: string;
}

function cleanLexiconSearchOptions(
  options?: LexiconV2SearchOptions
): tt.LexiconSearchOptions | undefined {
  if (!options) return undefined;
  const cleaned: tt.LexiconSearchOptions = {};
  if (options.packs && options.packs.length > 0) {
    cleaned.packs = [...options.packs];
  }
  if (options.tier && options.tier !== "all") {
    cleaned.tier = options.tier;
  }
  if (
    options.category &&
    options.category.trim() &&
    options.category !== "all" &&
    options.category !== "ALL"
  ) {
    cleaned.category = options.category.trim();
  }
  if (options.pos && options.pos.trim() && options.pos !== "ALL") {
    cleaned.pos = options.pos.trim();
  }
  if (options.domain && options.domain.trim() && options.domain !== "ALL") {
    cleaned.domain = options.domain.trim();
  }
  if (options.region && options.region.trim() && options.region !== "ALL") {
    cleaned.region = options.region.trim();
  }
  if (options.register && options.register.trim() && options.register !== "ALL") {
    cleaned.register = options.register.trim();
  }
  if (options.folded !== undefined) {
    cleaned.folded = options.folded;
  }
  if (options.limit !== undefined) {
    cleaned.limit = options.limit;
  }
  if (options.after_key !== undefined && options.after_key !== "") {
    cleaned.after_key = options.after_key;
  }
  return Object.keys(cleaned).length > 0 ? cleaned : undefined;
}

/**
 * Returns compiled lexicon pack metadata directly from the Rust WASM engine.
 * Returns `[]` safely when built in slim default mode (zero embedded v1 bytes).
 */
export function getLexiconPacks(): tt.LexiconPackInfo[] {
  try {
    const packs = tt.lexicon_packs();
    return Array.isArray(packs) ? packs : [];
  } catch {
    return [];
  }
}

/**
 * Returns true if the active WASM build includes embedded v1 dictionary packs.
 */
export function hasEmbeddedLexiconPacks(): boolean {
  return getLexiconPacks().length > 0;
}

/**
 * Performs an exact Rust-dispatched lexicon lookup, preserving query text
 * (including whitespace, joiners, and NFD sequences) and explicit options verbatim.
 * In slim default WASM builds with no embedded v1 packs, requests targeting
 * default/embedded packs return an empty `not_found` response instead of throwing.
 */
export function lookupLexicon(
  query: string,
  options?: tt.LexiconLookupOptions
): tt.LexiconLookupResponse {
  if (!hasEmbeddedLexiconPacks()) {
    const requestedPacks = options?.packs;
    const targetsEmbeddedOnly =
      requestedPacks === undefined ||
      (Array.isArray(requestedPacks) &&
        requestedPacks.length > 0 &&
        requestedPacks.every((id) => EMBEDDED_V1_PACK_IDS.has(id)));
    if (targetsEmbeddedOnly) {
      return {
        schema_version: 1,
        status: "not_found",
        canonical_query: normalizeNfc(query),
        packs: [],
        entries: [],
      };
    }
  }
  return tt.lexicon_lookup(query, options);
}

export type LexiconUnloadResult =
  | { pack_id: string; removed: boolean }
  | { cleared: boolean };

/**
 * Mounts a compiled `.tlpack` v1 or v2 binary image into the Rust WASM runtime registry.
 */
export function loadLexiconPackBytes(
  bytes: Uint8Array
): tt.LexiconCompactPackSummary {
  return tt.lexicon_load_pack_bytes(bytes);
}

/**
 * Unmounts one runtime pack by ID, or clears all runtime packs when `packId` is null/omitted.
 */
export function unloadLexiconPack(
  packId?: string | null
): LexiconUnloadResult {
  return tt.lexicon_unload_pack(packId);
}

/**
 * Returns aggregate statistics and facet counts for all `.tlpack` packs currently mounted in Rust.
 */
export function getLexiconStats(): LexiconV2Stats {
  return tt.lexicon_stats() as LexiconV2Stats;
}

export type {
  LexiconCategory,
  LexiconFuzzySearchHit,
  LexiconFuzzySearchOptions,
  LexiconFuzzySearchResult,
  LexiconLongestPrefixResult,
  LexiconProfile,
  LexiconQueryOptions,
  LexiconSearchOptions,
  LexiconWordDefinition,
  LexiconWordMeaning,
  LexiconWordRelationsGroup,
  LexiconWordSourceRef,
} from "tamil-toolkit/web";

/**
 * Returns a unified, deduplicated, provenance-preserving word definition across mounted `.tlpack` packs.
 */
export async function defineLexiconV2(
  word: string,
  options?: tt.LexiconQueryOptions
): Promise<tt.LexiconWordDefinition> {
  return tt.lexicon_define(word, options);
}

/**
 * Performs exact NFC (or opt-in Mayangoli-folded) lookup across mounted `.tlpack` v2/v1 packs.
 */
export function queryLexiconV2(
  text: string,
  options?: tt.LexiconQueryOptions
): tt.LexiconCompactLookupResult {
  return tt.lexicon_query(text, options);
}

/**
 * Performs FST prefix search / autocomplete across mounted `.tlpack` packs in Rust.
 */
export function searchLexiconV2(
  prefix: string,
  options?: tt.LexiconSearchOptions
): tt.LexiconPrefixSearchResult {
  return tt.lexicon_search(prefix, options);
}

/**
 * Performs reverse English-to-Tamil gloss/definition lookup across mounted `.tlpack` v2 packs.
 * Calls `wasm.lexiconSearchEnglish` / `lexicon_search_english` if exported, or falls back to
 * the shared `execute` JSON dispatcher (`op: "lexicon_search_english"`).
 */
export function searchLexiconEnglishV2(
  query: string,
  options?: LexiconV2SearchOptions
): tt.LexiconPrefixSearchResult {
  const cleaned = cleanLexiconSearchOptions(options);
  const ttAny = tt as Record<string, unknown>;
  if (typeof ttAny.lexiconSearchEnglish === "function") {
    return (
      ttAny.lexiconSearchEnglish as (
        q: string,
        opts?: tt.LexiconSearchOptions
      ) => tt.LexiconPrefixSearchResult
    )(query, cleaned);
  }
  if (typeof ttAny.lexicon_search_english === "function") {
    return (
      ttAny.lexicon_search_english as (
        q: string,
        opts?: tt.LexiconSearchOptions
      ) => tt.LexiconPrefixSearchResult
    )(query, cleaned);
  }
  const req: tt.Request & Record<string, unknown> = cleaned
    ? { ...cleaned, op: "lexicon_search_english", input: query }
    : { op: "lexicon_search_english", input: query };
  return tt.execute(req) as tt.LexiconPrefixSearchResult;
}

/**
 * Returns deterministic Tanglish-to-Tamil phonetic suggestions (including Mayangoli variants).
 */
export function transliterateSuggest(
  text: string,
  scheme: string = "phonetic-v1",
  limit: number = 5
): string[] {
  if (!text.trim()) return [];
  try {
    const ttAny = tt as Record<string, unknown>;
    if (typeof ttAny.transliterate_suggest === "function") {
      const res = (
        ttAny.transliterate_suggest as (
          input: string,
          s: string,
          lim: number
        ) => unknown
      )(text, scheme, limit);
      if (Array.isArray(res)) return res.filter((x): x is string => typeof x === "string");
    }
    const res = tt.execute({
      op: "transliterate_suggest",
      input: { text, scheme, limit },
    });
    return Array.isArray(res) ? res.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/**
 * Performs Levenshtein edit-distance fuzzy search across mounted `.tlpack` packs in Rust.
 */
export function fuzzySearchLexiconV2(
  word: string,
  options?: tt.LexiconFuzzySearchOptions
): tt.LexiconFuzzySearchResult {
  return tt.lexicon_fuzzy_search(word, options);
}

/**
 * Returns all mounted lexicon headwords that are prefixes of `word` (longest first).
 */
export function getLexiconLongestPrefixes(
  word: string,
  options?: Pick<tt.LexiconQueryOptions, "packs" | "tier" | "category">
): tt.LexiconLongestPrefixResult {
  return tt.lexicon_longest_prefix(word, options);
}

/**
 * Queries indexed semantic relations (`SYNONYM`, `ANTONYM`, `RELATED`, `HYPERNYM`) in Rust.
 */
export function getLexiconRelations(
  text: string,
  options?: Pick<tt.LexiconQueryOptions, "packs" | "tier" | "category">
): tt.LexiconRelationsResult {
  return tt.lexicon_relations(text, options);
}

// ---------------------------------------------------------------------------
// 6. Extended Typed Dispatcher & Byte Encoding Helpers
// ---------------------------------------------------------------------------

const THIRUKANITHAM_DEF = "thirukanitham-astro-2.0.0-lahiri-p03-apparent-v2";

export function formatTamilDate(
  date: tt.GregorianDate,
  context: tt.CalendarContextInput,
  script: CalendarDisplayScript = "tamil",
  digits: CalendarDisplayDigits = "latin",
  style: CalendarDisplayStyle = "weekday_day_month_year",
  definition_id: string = THIRUKANITHAM_DEF
): string {
  return tt.execute({
    op: "format_tamil_date",
    input: { definition_id, date, context, script, digits, style },
  }) as string;
}

export function compareCalendarProfiles(
  input: CalendarProfileComparisonInput
): CalendarProfileComparisonResult {
  return tt.execute({
    op: "compare_calendar_profiles",
    input,
  }) as CalendarProfileComparisonResult;
}

export function getThiruvalluvarYearInfo(
  date: tt.GregorianDate,
  context: tt.CalendarContext,
  convention_id: ThiruvalluvarYearInfo["convention_id"] = "tn-thiruvalluvar-thai1-thirukanitham-v1"
): ThiruvalluvarYearInfo {
  return tt.execute({
    op: "thiruvalluvar_year_info",
    input: { date, context, convention_id },
  }) as ThiruvalluvarYearInfo;
}

// Programs show a legacy font's bytes as Windows-1252 characters, which is also what they copy.
// Spelled out because Node 23's TextDecoder leaves 0x80-0x9F undecoded, which would hide errors in tests.
const ANSI_HIGH_CONTROLS =
  "\u20AC\u0081\u201A\u0192\u201E\u2026\u2020\u2021\u02C6\u2030\u0160\u2039\u0152\u008D\u017D\u008F" +
  "\u0090\u2018\u2019\u201C\u201D\u2022\u2013\u2014\u02DC\u2122\u0161\u203A\u0153\u009D\u017E\u0178";
const ANSI_CHARACTERS = Array.from({ length: 256 }, (_, byte) =>
  byte >= 0x80 && byte <= 0x9f ? ANSI_HIGH_CONTROLS[byte - 0x80] : String.fromCharCode(byte)
);
const BYTE_BY_ANSI_CHARACTER = new Map(ANSI_CHARACTERS.map((ch, byte) => [ch, byte]));

/** The bytes behind pasted legacy text, or null when a character stands for no byte. */
export function ansiTextToBytes(text: string): Uint8Array | null {
  const bytes: number[] = [];
  for (const ch of text) {
    // 0x80-0x9F also appear unchanged in text that was decoded as ISO 8859-1.
    const code = ch.codePointAt(0)!;
    const byte = BYTE_BY_ANSI_CHARACTER.get(ch) ?? (code <= 0xff ? code : undefined);
    if (byte === undefined) return null;
    bytes.push(byte);
  }
  return Uint8Array.from(bytes);
}

export function bytesToAnsiText(bytes: Uint8Array | readonly number[]): string {
  return Array.from(bytes, (byte) => ANSI_CHARACTERS[byte & 0xff]).join("");
}

export function bytesToHex(bytes: Uint8Array | readonly number[]): string {
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i++) {
    parts.push((bytes[i] & 0xff).toString(16).toUpperCase().padStart(2, "0"));
  }
  return parts.join(" ");
}

export function hexToBytes(hex: string): Uint8Array | null {
  const cleaned = hex.replace(/[^0-9a-fA-F]/g, "");
  if (cleaned.length === 0 || cleaned.length % 2 !== 0) return null;
  const out = new Uint8Array(cleaned.length / 2);
  for (let i = 0; i < out.length; i++) {
    const val = parseInt(cleaned.slice(i * 2, i * 2 + 2), 16);
    if (Number.isNaN(val)) return null;
    out[i] = val;
  }
  return out;
}

export function morphStem(
  word: string,
  options: tt.MorphOptions = {}
): tt.MorphStemResult {
  return tt.morphStem(word, options);
}

export function morphAnalyze(
  word: string,
  options: tt.MorphAnalyzeOptions = {}
): tt.MorphAnalyzeResult {
  return tt.morphAnalyze(word, options);
}

export function morphSplitCompound(
  word: string,
  options: tt.MorphCompoundOptions = {}
): tt.MorphSplitCompoundResult {
  return tt.morphSplitCompound(word, options);
}

export function morphGenerate(
  request: tt.MorphGenerateRequest
): tt.MorphGenerateResult {
  return tt.morphGenerate(request);
}

export { tt };
