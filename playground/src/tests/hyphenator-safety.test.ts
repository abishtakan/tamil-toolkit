import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { escapeHtml } from "../lib/utils";
import { sourceFiles } from "./tsx-scan";

describe("untrusted text never becomes markup", () => {
  it("has no raw HTML sink in the app", () => {
    const sinks = sourceFiles().filter((f) =>
      /dangerouslySetInnerHTML|\.innerHTML|insertAdjacentHTML/.test(readFileSync(f, "utf-8"))
    );
    expect(sinks).toEqual([]);
  });

  it("escapes text placed in clipboard HTML", () => {
    expect(escapeHtml(`<img src=x onerror="a('b')"> & \u00ad`)).toBe(
      "&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt; &amp; \u00ad"
    );
    const tool = readFileSync(
      sourceFiles().find((f) => f.endsWith("HyphenatorTool.tsx"))!,
      "utf-8"
    );
    expect(tool).toContain("escapeHtml(textHyphenatedUnicode)");
    expect(tool).toContain("escapeHtml(textHyphenatedZwsp)");
    expect(tool).not.toContain('delimiter: "&shy;"');
  });
});
