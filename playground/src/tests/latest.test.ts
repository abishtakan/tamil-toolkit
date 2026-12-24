import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { createLatestGuard } from "../lib/latest";
import { SRC } from "./tsx-scan";

describe("stale letter bucket responses", () => {
  it("invalidates the older request when a newer one starts", () => {
    const next = createLatestGuard();
    const slow = next();
    const fast = next();
    expect(slow()).toBe(false);
    expect(fast()).toBe(true);
  });

  it("guards the lexicon letter loader", () => {
    const ui = readFileSync(`${SRC}components/public-tools/LexiconExplorer.tsx`, "utf-8");
    expect(ui).toContain("if (isLatest()) setActiveLetterItems(parsed);");
  });
});
