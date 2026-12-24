import { describe, expect, it } from "vitest";
import { isMostlyTamil, tagLanguage, type Taggable } from "../lib/tamil-lang";

function element(tagName: string, text: string): Taggable & { attrs: Map<string, string> } {
  const attrs = new Map<string, string>();
  return {
    attrs,
    tagName,
    value: tagName === "TEXTAREA" ? text : undefined,
    childNodes: tagName === "TEXTAREA" ? [] : [{ nodeType: 3, nodeValue: text }],
    hasAttribute: (n) => attrs.has(n),
    setAttribute: (n, v) => void attrs.set(n, v),
    removeAttribute: (n) => void attrs.delete(n),
  };
}

describe("lang=ta tagging (WCAG 3.1.2)", () => {
  it("treats text as Tamil when Tamil letters outnumber Latin ones", () => {
    expect(isMostlyTamil("\u0ba4\u0bae\u0bbf\u0bb4\u0bcd")).toBe(true);
    expect(isMostlyTamil("Tamil (\u0ba4)")).toBe(false);
    expect(isMostlyTamil("123")).toBe(false);
  });

  it("tags elements and fields, and untags when the text turns Latin", () => {
    for (const tagName of ["SPAN", "TEXTAREA"]) {
      const node = element(tagName, "\u0ba4\u0bae\u0bbf\u0bb4\u0bcd");
      tagLanguage(node);
      expect(node.attrs.get("lang")).toBe("ta");
      const latin = element(tagName, "tamil");
      latin.attrs.set("lang", "ta").set("data-lang-auto", "");
      tagLanguage(latin);
      expect(latin.attrs.has("lang")).toBe(false);
    }
  });

  it("leaves an authored lang attribute alone", () => {
    const node = element("SPAN", "tamil");
    node.attrs.set("lang", "ta");
    tagLanguage(node);
    expect(node.attrs.get("lang")).toBe("ta");
  });
});
