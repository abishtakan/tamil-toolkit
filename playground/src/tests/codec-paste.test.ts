import { beforeAll, describe, expect, it } from "vitest";
import * as tt from "tamil-toolkit/web";
import { ensureToolkitInitialized } from "./setup";
import { ansiTextToBytes, bytesToAnsiText } from "../lib/engine";
import { decodeLegacyText } from "../components/public-tools/CodecConverter";

const TAMIL = "தமிழ் மொழி உலகின் தொன்மையான மொழிகளில் ஒன்றாகும்.";
const auto = (text: string) => decodeLegacyText(text, "auto", false, "preserve");

describe("pasted legacy text", () => {
  beforeAll(ensureToolkitInitialized);

  it("maps every byte to the character Windows shows for it and back", () => {
    const all = Uint8Array.from({ length: 256 }, (_, i) => i);
    const shown = bytesToAnsiText(all);
    expect(shown[0x80]).toBe("€");
    expect(ansiTextToBytes(shown)).toEqual(all);
    expect(ansiTextToBytes("அ")).toBeNull();
  });

  it.each([
    ["tscii-1.7-v1", tt.unicode_to_tscii_bytes],
    ["tab-v1", tt.unicode_to_tab_bytes],
    ["tam-v1", tt.unicode_to_tam_bytes],
    ["anjal-v1", tt.unicode_to_anjal_bytes],
  ] as const)("decodes %s text copied from a Windows program", (profile, encode) => {
    // Uses bytes that Windows shows as characters beyond Latin-1, which TAB does not have.
    const text = `${TAMIL} \u0B9C\u0BC2\u0BB2\u0BC8 \u0BB8\u0BCD\u0B9F\u0BBE\u0BB2\u0BBF\u0BA9\u0BCD \u0B95\u0BC2\u0B9F\u0BC1`;
    const pasted = bytesToAnsiText(encode(text));
    expect(/[^\x00-\xff]/.test(pasted)).toBe(profile !== "tab-v1");
    expect(decodeLegacyText(pasted, profile, false, "preserve").output).toBe(text);
  });

  it("refuses characters that no byte of the chosen encoding can produce", () => {
    expect(() => decodeLegacyText("அ", "tscii-1.7-v1", false, "preserve")).toThrow();
  });

  it("leaves text alone when nothing is detected", () => {
    for (const text of ["Der schnelle braune Fuchs springt.", "hello world"]) {
      expect(auto(text)).toMatchObject({ output: "", detectedProfile: null });
    }
  });

  it("returns Unicode Tamil unchanged, including Latin letters in it", () => {
    const text = `${TAMIL} film`;
    expect(auto(text)).toMatchObject({ output: text, detectedProfile: "utf-8" });
  });

  it("detects Bamini typed as text and given as hex", () => {
    const bamini = tt.unicode_to_bamini(TAMIL);
    const hex = Array.from(bamini, (ch) => ch.charCodeAt(0).toString(16).padStart(2, "0")).join(" ");
    expect(auto(bamini)).toMatchObject({ output: TAMIL, detectedProfile: "bamini-v1" });
    expect(decodeLegacyText(hex, "auto", true, "preserve")).toMatchObject({ output: TAMIL, detectedProfile: "bamini-v1" });
  });
});
