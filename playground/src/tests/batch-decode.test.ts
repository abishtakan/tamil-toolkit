import { beforeAll, describe, expect, it } from "vitest";
import { BatchInputError, decodeBatchFile } from "../lib/batch-decode";
import { ensureToolkitInitialized } from "./setup";

/** "tamizh naadu" as Tamil Unicode scalars. */
const EXPECTED = "\u0ba4\u0bae\u0bbf\u0bb4\u0bcd \u0ba8\u0bbe\u0b9f\u0bc1";
const hex = (h: string) => Uint8Array.from(h.match(/../g)!, (b) => parseInt(b, 16));
const utf8 = (s: string) => new TextEncoder().encode(s);

/** On-disk bytes of each byte-encoded legacy font file holding EXPECTED. */
const BYTE_FILES = {
  "tscii-1.7-v1": "bec1a2fa20bfa1ce",
  "tab-v1": "eef1a4f6a220efa3b4",
  "tam-v1": "ee499b20efa3b4",
  "anjal-v1": "b0c1e220b591a8",
} as const;

/** UTF-8 text files of the font-text and CID encodings holding EXPECTED. */
const TEXT_FILES = {
  "bamini-v1": "jkpo; ehL",
  "vanavil-avvaiyar-cid-v1": "j\u00e4\u0153 ehL",
  "lt-tm-cid-v1": "j\u00c4\u0153 ehL",
  "senthamil-cid-v1": ">t\u00b5 \u00e5V|",
} as const;

function errorCode(run: () => unknown): string | undefined {
  try {
    run();
  } catch (err) {
    return err instanceof BatchInputError ? err.code : String(err);
  }
  return undefined;
}

describe("Batch processor file decoding", () => {
  beforeAll(async () => {
    await ensureToolkitInitialized();
  });

  it.each(Object.entries(BYTE_FILES))("decodes raw %s bytes", (codec, bytes) => {
    expect(decodeBatchFile(hex(bytes), codec).text).toBe(EXPECTED);
  });

  it.each(Object.entries(TEXT_FILES))("decodes a %s text file", (codec, text) => {
    expect(decodeBatchFile(utf8(text), codec).text).toBe(EXPECTED);
  });

  it("auto-detects TSCII and TAB from raw bytes", () => {
    for (const codec of ["tscii-1.7-v1", "tab-v1"] as const) {
      expect(decodeBatchFile(hex(BYTE_FILES[codec]), "auto")).toEqual({ codec, text: EXPECTED });
    }
  });

  it("keeps CRLF line endings in byte files", () => {
    const line = BYTE_FILES["tscii-1.7-v1"];
    expect(decodeBatchFile(hex(`${line}0d0a${line}`), "tscii-1.7-v1").text).toBe(
      `${EXPECTED}\r\n${EXPECTED}`
    );
  });

  it("passes a Unicode Tamil file through unchanged on auto", () => {
    expect(decodeBatchFile(utf8(EXPECTED), "auto")).toEqual({ codec: "utf-8", text: EXPECTED });
  });

  it("refuses instead of losing data", () => {
    // A UTF-8 text file is not a byte-encoded font file.
    expect(errorCode(() => decodeBatchFile(utf8(EXPECTED), "tscii-1.7-v1"))).toBe("utf8-for-byte-codec");
    // Already damaged input.
    expect(errorCode(() => decodeBatchFile(utf8("abc \ufffd"), "bamini-v1"))).toBe("undecodable");
    // Unmapped TSCII byte.
    expect(errorCode(() => decodeBatchFile(hex("bec1a2a0"), "tscii-1.7-v1"))).toBe("undecodable");
    // Binary file.
    expect(errorCode(() => decodeBatchFile(hex("504b030400000000"), "auto"))).toBe("binary");
    // A CID text codec needs readable text.
    expect(errorCode(() => decodeBatchFile(hex("6ae49c20"), "vanavil-avvaiyar-cid-v1"))).toBe("not-utf8");
    // TSCII bytes forced through the Bamini text converter.
    expect(errorCode(() => decodeBatchFile(hex(BYTE_FILES["tscii-1.7-v1"]), "bamini-v1"))).toBe("wrong-encoding");
    // Nothing to detect: never fall back to Bamini.
    expect(errorCode(() => decodeBatchFile(utf8("hello world"), "auto"))).toBe("undetected");
  });
});
