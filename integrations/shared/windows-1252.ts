/**
 * Text in the legacy 8-bit Tamil fonts (TSCII, TAB, TAM, Anjal) reaches us as the characters a
 * browser or Office showed for each byte, which is the Windows-1252 reading of that byte.
 *
 * These are the characters for 0x80..0x9F. The five bytes without a character (0x81, 0x8D, 0x8F,
 * 0x90, 0x9D) stand for themselves, as in the WHATWG Encoding Standard. The table is spelled out
 * because some Node.js releases decode "windows-1252" as Latin-1.
 */
const WINDOWS_1252_HIGH =
  "\u20AC\u0081\u201A\u0192\u201E\u2026\u2020\u2021\u02C6\u2030\u0160\u2039\u0152\u008D\u017D\u008F" +
  "\u0090\u2018\u2019\u201C\u201D\u2022\u2013\u2014\u02DC\u2122\u0161\u203A\u0153\u009D\u017E\u0178";

/** The bytes behind `text`, or null when a character has no Windows-1252 byte. */
export function windows1252Bytes(text: string): number[] | null {
  const bytes: number[] = [];
  for (const ch of text) {
    const code = ch.codePointAt(0) ?? 0;
    // 0x80..0x9F also appear unchanged in text that was decoded as Latin-1.
    const high = WINDOWS_1252_HIGH.indexOf(ch);
    const byte = high >= 0 ? 0x80 + high : code <= 0xff ? code : undefined;
    if (byte === undefined) return null;
    bytes.push(byte);
  }
  return bytes;
}

/** The text a browser or Office shows for `bytes`. */
export function windows1252Text(bytes: number[]): string {
  return bytes
    .map((byte) => (byte >= 0x80 && byte <= 0x9f ? WINDOWS_1252_HIGH[byte - 0x80] : String.fromCharCode(byte)))
    .join("");
}
