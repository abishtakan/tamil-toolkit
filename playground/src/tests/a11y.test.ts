import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { openTags, sourceFiles, SRC } from "./tsx-scan";

const files = sourceFiles().filter((f) => f.endsWith(".tsx") && !f.includes("/components/ui/"));

function contrast(a: string, b: string): number {
  const lum = (hex: string) => {
    const [r, g, bl] = [1, 3, 5].map((i) => {
      const c = parseInt(hex.slice(i, i + 2), 16) / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe("accessibility", () => {
  it("gives every form control an accessible name (WCAG 1.3.1, 4.1.2)", () => {
    const unnamed = files
      .flatMap((f) => openTags(f, ["input", "select", "textarea", "Textarea"]))
      .filter((tag) => {
        if (tag.insideLabel || /\baria-label(ledby)?=/.test(tag.attrs)) return false;
        if (/className="hidden"|type="hidden"/.test(tag.attrs)) return false;
        const id = tag.attrs.match(/\bid=("[^"]*"|\{[^}]*\})/)?.[1];
        return !id || !tag.source.includes(`htmlFor=${id}`);
      })
      .map((tag) => `${tag.file}:${tag.line}`);
    expect(unnamed).toEqual([]);
  });

  it("exposes the selected state of toggle buttons (WCAG 4.1.2)", () => {
    const silent = files
      .flatMap((f) => openTags(f, ["button"]))
      .filter((tag) => /className=\{`[\s\S]*?===[\s\S]*?\?/.test(tag.attrs))
      .filter((tag) => !/\baria-(pressed|selected|current|checked|expanded)=/.test(tag.attrs))
      .map((tag) => `${tag.file}:${tag.line}`);
    expect(silent).toEqual([]);
  });

  it("keeps light button text at 4.5:1 on the accent fill in both themes (WCAG 1.4.3)", () => {
    const css = readFileSync(`${SRC}index.css`, "utf-8");
    for (const token of ["--color-semman-fill", "--color-semman-fill-hover"]) {
      const values = [...css.matchAll(new RegExp(`${token}: (#[0-9a-f]{6});`, "g"))];
      expect(values).toHaveLength(2);
      for (const [, fill] of values) expect(contrast("#faf7f2", fill)).toBeGreaterThanOrEqual(4.5);
    }
    const stale = files.flatMap((f) =>
      readFileSync(f, "utf-8")
        .split("\n")
        .filter((l) => l.includes("bg-[var(--color-semman)]") && l.includes("text-[#faf7f2]"))
        .map(() => f.slice(SRC.length))
    );
    expect(stale).toEqual([]);
  });

  it("uses a dialog for the mobile drawer (WCAG 2.4.3)", () => {
    expect(readFileSync(`${SRC}App.tsx`, "utf-8")).toContain("<Dialog.Content");
  });

  it("announces copy and batch results (WCAG 4.1.3)", () => {
    for (const file of ["components/common/CopyButton.tsx", "components/developer-tools/BatchProcessor.tsx"]) {
      expect(readFileSync(`${SRC}${file}`, "utf-8")).toContain('role="status"');
    }
  });
});
