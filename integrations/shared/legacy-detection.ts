import type { DetectionResult } from "../../bindings/js-wasm/src/api.js";
import { windows1252Bytes } from "./windows-1252.js";

/** The names under which the engine reports the encodings it detects. */
const DETECTED_ENCODINGS = {
  "bamini-v1": "bamini",
  "tscii-1.7-v1": "tscii",
  "tab-v1": "tab",
  "tam-v1": "tam",
  "anjal-v1": "anjal",
  "vanavil-avvaiyar-cid-v1": "vanavil",
  "lt-tm-cid-v1": "lt_tm",
} as const;

export type DetectedLegacyEncoding = (typeof DETECTED_ENCODINGS)[keyof typeof DETECTED_ENCODINGS];

/**
 * Detects the encoding of text as a browser or Office shows it.
 *
 * Unicode, Bamini, Vanavil and LT-TM are recognised by their characters, the 8-bit encodings by the
 * bytes behind them. Vanavil and LT-TM words often fit in bytes too, so any sign of them decides.
 */
export function detectShownText(
  detect: (input: string | number[]) => DetectionResult,
  text: string
): DetectionResult {
  const byText = detect(text);
  if (byText.confidence > 0) return byText;
  const bytes = windows1252Bytes(text);
  return bytes ? detect(bytes) : byText;
}

/** The legacy encoding a detection names, or undefined for Unicode and for uncertain results. */
export function legacyEncodingOf(result: DetectionResult): DetectedLegacyEncoding | undefined {
  if (result.status !== "detected") return undefined;
  return DETECTED_ENCODINGS[result.encoding as keyof typeof DETECTED_ENCODINGS];
}
