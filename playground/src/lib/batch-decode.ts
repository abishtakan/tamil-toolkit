/**
 * Turns an uploaded file into Unicode text for the batch processor. Legacy byte
 * fonts are decoded from the raw bytes; anything that would lose data throws.
 */
import * as tt from "tamil-toolkit/web";
import { bytesToAnsiText } from "./engine";

export type BatchErrorCode =
  | "binary"
  | "utf8-for-byte-codec"
  | "not-utf8"
  | "wrong-encoding"
  | "undetected"
  | "unsupported"
  | "undecodable";

export class BatchInputError extends Error {
  constructor(readonly code: BatchErrorCode, detail = "") {
    super(detail || code);
    this.name = "BatchInputError";
  }
}

const BYTE_CODECS: Record<string, (bytes: Uint8Array) => string> = {
  "tscii-1.7-v1": (b) => tt.tscii_bytes_to_unicode(b),
  "tab-v1": (b) => tt.tab_bytes_to_unicode(b),
  "tam-v1": (b) => tt.tam_bytes_to_unicode(b),
  "anjal-v1": (b) => tt.anjal_bytes_to_unicode(b),
};

const TEXT_CODECS: Record<string, (line: string) => string> = {
  "utf-8": (line) => line,
  "bamini-v1": (line) => tt.bamini_to_unicode(line),
  "vanavil-avvaiyar-cid-v1": (line) => tt.vanavil_text_to_unicode(line),
  "lt-tm-cid-v1": (line) => tt.lt_tm_text_to_unicode(line),
  "senthamil-cid-v1": (line) => tt.senthamil_text_to_unicode(line),
  "shree-tam-cid-v1": (line) => tt.shree_tam_text_to_unicode(line),
  "softview-amudham-cid-v1": (line) => tt.softview_text_to_unicode(line),
  "tbo-tboomi-cid-v1": (line) => tt.tbo_text_to_unicode(line),
  "bharathi-tamil-g1-v1": (line) => tt.braille_to_unicode(line),
};

const DETECT_SAMPLE_BYTES = 64 * 1024;

function strictDecode(bytes: Uint8Array, encoding: string): string | null {
  try {
    return new TextDecoder(encoding, { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
}

function detect(bytes: Uint8Array): string | null {
  return tt.detect_encoding(bytes.subarray(0, DETECT_SAMPLE_BYTES))?.encoding ?? null;
}

/** Splits on LF, which every supported byte encoding leaves as a line feed. */
function byteLines(bytes: Uint8Array): Uint8Array[] {
  const lines: Uint8Array[] = [];
  let start = 0;
  for (let end = bytes.indexOf(10); end !== -1; end = bytes.indexOf(10, start)) {
    lines.push(bytes.subarray(start, end));
    start = end + 1;
  }
  lines.push(bytes.subarray(start));
  return lines;
}

function convertLines<T>(
  lines: T[],
  convert: (line: T) => string,
  onProgress?: (percent: number) => void
): string {
  const step = Math.max(1, Math.floor(lines.length / 10));
  return lines
    .map((line, i) => {
      let out: string;
      try {
        out = convert(line);
      } catch (err) {
        const reason = err instanceof Error ? err.message : String(err);
        throw new BatchInputError("undecodable", `line ${i + 1}: ${reason}`);
      }
      if (out.includes("\ufffd")) throw new BatchInputError("undecodable", `line ${i + 1}`);
      if (i % step === 0 || i === lines.length - 1) {
        onProgress?.(Math.round(((i + 1) / lines.length) * 100));
      }
      return out;
    })
    .join("\n");
}

export function decodeBatchFile(
  bytes: Uint8Array,
  requested: string,
  onProgress?: (percent: number) => void
): { codec: string; text: string } {
  const utf16 =
    bytes[0] === 0xff && bytes[1] === 0xfe
      ? "utf-16le"
      : bytes[0] === 0xfe && bytes[1] === 0xff
        ? "utf-16be"
        : null;
  if (!utf16 && bytes.includes(0)) throw new BatchInputError("binary");
  let text = strictDecode(bytes, utf16 ?? "utf-8");
  // Non-ASCII that is valid UTF-8/16 means an editor wrote characters, not font bytes.
  const isUnicodeFile = utf16 !== null || (text !== null && bytes.some((b) => b > 0x7f));

  let codec = requested;
  if (!codec || codec === "auto") {
    let sample = bytes;
    if (isUnicodeFile && text !== null) {
      sample = /[^\x00-\xff]/.test(text)
        ? new TextEncoder().encode(text)
        : Uint8Array.from(text, (c) => c.charCodeAt(0));
    }
    const detected = detect(sample);
    if (!detected) throw new BatchInputError("undetected");
    codec = detected;
  }

  const fromBytes = BYTE_CODECS[codec];
  if (fromBytes) {
    if (isUnicodeFile) throw new BatchInputError("utf8-for-byte-codec", codec);
    return { codec, text: convertLines(byteLines(bytes), fromBytes, onProgress) };
  }

  const fromText = TEXT_CODECS[codec];
  if (!fromText) throw new BatchInputError("unsupported", codec);
  if (text === null) {
    // Bamini is typed in Windows ANSI editors; every byte has a windows-1252 character.
    if (codec !== "bamini-v1") throw new BatchInputError("not-utf8", codec);
    const raw = detect(bytes);
    if (raw && raw in BYTE_CODECS) throw new BatchInputError("wrong-encoding", raw);
    text = bytesToAnsiText(bytes);
  }
  if (text.includes("\ufffd")) throw new BatchInputError("undecodable");
  return { codec, text: convertLines(text.split("\n"), fromText, onProgress) };
}
