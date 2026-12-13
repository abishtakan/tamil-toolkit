import { describe, it, expect } from "vitest";
import { translations } from "../lib/i18n";
import {
  TOOLS,
  TOOL_GROUPS,
  filterToolsByQuery,
  getToolHref,
  isValidToolId,
  resolveLexiconViewMode,
  resolveToolFromLocation,
  resolveToolFromSearch,
} from "../lib/tools";

describe("Playground Navigation & Tool Registry", () => {
  it("registers all 17 unique tools under valid navigation groups", () => {
    expect(TOOLS).toHaveLength(17);
    const ids = TOOLS.map((tool) => tool.id);
    expect(new Set(ids).size).toBe(17);

    const validGroups = new Set(TOOL_GROUPS.map((g) => g.id));
    for (const tool of TOOLS) {
      expect(validGroups.has(tool.group)).toBe(true);
      expect(isValidToolId(tool.id)).toBe(true);
    }
    expect(isValidToolId("unknown")).toBe(false);
    expect(isValidToolId(null)).toBe(false);
  });

  it("resolves ?tool= query parameters and canonical /tools/<slug>/ paths safely", () => {
    expect(resolveToolFromSearch("")).toBe("home");
    expect(resolveToolFromSearch("?lang=ta")).toBe("home");
    expect(resolveToolFromSearch("?tool=lexicon&mode=historical")).toBe("lexicon");
    expect(resolveToolFromSearch("?tool=calendar")).toBe("calendar");
    expect(resolveToolFromSearch("?tool=morphology")).toBe("morphology");
    expect(resolveToolFromSearch("?tool=unknown")).toBe("home");

    expect(resolveToolFromLocation("/tools/bamini-to-unicode/", "")).toBe("codec");
    expect(resolveToolFromLocation("/tools/tamil-braille-converter/", "")).toBe("codec");
    expect(resolveToolFromLocation("/tools/tamil99-keyboard/", "")).toBe("translit");
    expect(resolveToolFromLocation("/tools/tamil-number-to-words/", "")).toBe("numeral");
    expect(resolveToolFromLocation("/tools/agara-varisai-sorter/", "")).toBe("sorter");
    expect(resolveToolFromLocation("/tools/tamil-hyphenation/", "")).toBe("hyphenator");
    expect(resolveToolFromLocation("/tools/tamil-panchangam/", "")).toBe("calendar");
    expect(resolveToolFromLocation("/tools/tamil-tokenizer/", "")).toBe("tokenizer");
    expect(resolveToolFromLocation("/tools/tamil-punarchi/", "")).toBe("punarchi");
    expect(resolveToolFromLocation("/", "?tool=normalizer")).toBe("normalizer");
    expect(resolveToolFromLocation("/", "?tool=morphology")).toBe("morphology");

    expect(getToolHref("home")).toBe("/");
    expect(getToolHref("codec")).toBe("/tools/bamini-to-unicode/");
    expect(getToolHref("translit")).toBe("/tools/tamil99-keyboard/");
    expect(getToolHref("tokenizer")).toBe("/tools/tamil-tokenizer/");
    expect(getToolHref("punarchi")).toBe("/tools/tamil-punarchi/");
    expect(getToolHref("morphology")).toBe("/?tool=morphology");
    expect(getToolHref("lexicon")).toBe("/?tool=lexicon");
  });

  it("filters tools by English and Tamil titles and keywords", () => {
    expect(filterToolsByQuery("", translations.en)).toHaveLength(17);

    const morphHits = filterToolsByQuery("morphology", translations.en);
    expect(morphHits.some((t) => t.id === "morphology")).toBe(true);

    const morphHitsTa = filterToolsByQuery("உருபனியல்", translations.ta);
    expect(morphHitsTa.some((t) => t.id === "morphology")).toBe(true);

    const punarchiHits = filterToolsByQuery("punarchi", translations.en);
    expect(punarchiHits.some((t) => t.id === "punarchi")).toBe(true);

    const punarchiHitsTa = filterToolsByQuery("புணர்ச்சி", translations.ta);
    expect(punarchiHitsTa.some((t) => t.id === "punarchi")).toBe(true);

    const tokenizerHits = filterToolsByQuery("tokenizer", translations.en);
    expect(tokenizerHits.some((t) => t.id === "tokenizer")).toBe(true);

    const tokenizerHitsTa = filterToolsByQuery("சொற்பிரிப்பு", translations.ta);
    expect(tokenizerHitsTa.some((t) => t.id === "tokenizer")).toBe(true);

    const baminiHits = filterToolsByQuery("bamini", translations.en);
    expect(baminiHits.some((t) => t.id === "codec")).toBe(true);

    const translitHits = filterToolsByQuery("tamil99", translations.en);
    expect(translitHits.some((t) => t.id === "translit")).toBe(true);

    const chequeHits = filterToolsByQuery("cheque", translations.en);
    expect(chequeHits.some((t) => t.id === "numeral")).toBe(true);

    const dictHitsTa = filterToolsByQuery("அகராதி", translations.ta);
    expect(dictHitsTa.some((t) => t.id === "lexicon")).toBe(true);

    const calHitsTa = filterToolsByQuery("நாட்காட்டி", translations.ta);
    expect(calHitsTa.some((t) => t.id === "calendar")).toBe(true);
  });

  it("gates unverified historical archive mode in public beta builds", () => {
    expect(resolveLexiconViewMode("?tool=lexicon&mode=historical", false)).toBe("historical");
    expect(resolveLexiconViewMode("?tool=lexicon&mode=historical", true)).toBe("verified");
    expect(resolveLexiconViewMode("?tool=lexicon", true)).toBe("verified");
  });
});
