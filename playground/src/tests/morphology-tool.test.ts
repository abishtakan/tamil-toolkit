import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, it, expect, beforeAll } from "vitest";
import { ensureToolkitInitialized } from "./setup";
import {
  morphAnalyze,
  morphGenerate,
  morphSplitCompound,
  morphStem,
} from "../lib/engine";
import { LanguageProvider } from "../lib/i18n";
import {
  MORPH_ANALYZE_EXAMPLES,
  MORPH_COMPOUND_EXAMPLES,
  MORPH_GENERATE_PRESETS,
  MORPH_STEM_EXAMPLES,
  MorphologyTool,
  buildGenerateRequest,
  type GenerateFormState,
} from "../components/public-tools/MorphologyTool";

describe("Dedicated Morphology Tool & WASM Integration", () => {
  beforeAll(async () => {
    await ensureToolkitInitialized();
  });

  it("evaluates all Analyze examples through real browser WASM", () => {
    for (const ex of MORPH_ANALYZE_EXAMPLES) {
      const res = morphAnalyze(ex.word, { profile: "senthamizh-v1", max_analyses: 8 });
      expect(res.profile).toBe("senthamizh-v1");
      expect(res.surface).toBe(ex.word);
      expect(res.analyses.length, `word=${ex.word}`).toBeGreaterThan(0);
      expect(res.analyses[0].segments.length, `segments for ${ex.word}`).toBeGreaterThan(0);
    }

    const padittaarkal = morphAnalyze("படித்தார்கள்");
    expect(padittaarkal.analyses[0].lemma).toBe("படி");
    expect(padittaarkal.analyses[0].pos).toBe("verb");
    expect(padittaarkal.analyses[0].segments.map((s) => s.slot)).toEqual([
      "pakuti",
      "sandhi",
      "idainilai",
      "vikuti",
    ]);
  });

  it("evaluates all Stem examples and returns lemma and stripped affixes", () => {
    for (const ex of MORPH_STEM_EXAMPLES) {
      const res = morphStem(ex.word, { profile: "senthamizh-v1" });
      expect(res.profile).toBe("senthamizh-v1");
      expect(res.surface).toBe(ex.word);
      expect(res.lemma.length, `lemma for ${ex.word}`).toBeGreaterThan(0);
    }

    const marangalilum = morphStem("மரங்களிலும்");
    expect(marangalilum.lemma).toBe("மரம்");
    expect(marangalilum.pos).toBe("noun");
    expect(marangalilum.stripped_suffixes).toEqual(["உம்", "இல்", "கள்"]);
    expect(marangalilum.changed).toBe(true);
  });

  it("evaluates all Compound Split examples including projectable vs fused boundaries", () => {
    for (const ex of MORPH_COMPOUND_EXAMPLES) {
      const res = morphSplitCompound(ex.word, {
        profile: "senthamizh-v1",
        max_depth: 3,
        max_splits: 8,
      });
      expect(res.profile).toBe("senthamizh-v1");
      expect(res.splits.length, `splits for ${ex.word}`).toBeGreaterThan(0);
      for (const split of res.splits) {
        expect(split.constituents.length).toBeGreaterThanOrEqual(2);
        expect(split.boundaries.length).toBeGreaterThanOrEqual(1);
      }
    }

    const malarkkottu = morphSplitCompound("மலர்க்கொத்து");
    expect(malarkkottu.splits[0].constituents.map((c) => c.lemma)).toEqual([
      "மலர்",
      "கொத்து",
    ]);
    expect(malarkkottu.splits[0].boundaries[0].projectable_break).toBe(true);

    const kalladi = morphSplitCompound("கல்லடி");
    const fused = kalladi.splits.find(
      (s) =>
        s.constituents[0]?.lemma === "கல்" && s.constituents[1]?.lemma === "அடி"
    );
    expect(fused).toBeDefined();
    expect(fused?.boundaries[0].projectable_break).toBe(false);
  });

  it("evaluates all Generate presets and form-built noun/verb requests", () => {
    for (const preset of MORPH_GENERATE_PRESETS) {
      const res = morphGenerate(preset.request);
      expect(res.profile).toBe("senthamizh-v1");
      expect(res.surface.length, `preset=${preset.id}`).toBeGreaterThan(0);
      expect(res.segments.length, `preset=${preset.id}`).toBeGreaterThan(0);
    }

    const baseForm: GenerateFormState = {
      lemma: "படி",
      pos: "verb",
      verbClass: "class6",
      number: "singular",
      caseTag: "",
      postposition: "",
      construction: "periphrastic_negative_villai",
      mood: "finite",
      tense: "past",
      polarity: "negative",
      png: "third_pl_epicene",
      auxiliaries: ["படு"],
      nominalizer: "அது",
      clitics: [],
      useLexicon: false,
    };

    expect(morphGenerate(buildGenerateRequest(baseForm)).surface).toBe("படிக்கவில்லை");
    expect(
      morphGenerate(
        buildGenerateRequest({
          ...baseForm,
          construction: "non_finite",
          mood: "conditional",
          polarity: "affirmative",
          tense: "past",
        })
      ).surface
    ).toBe("படித்தால்");

    expect(() =>
      morphGenerate({
        lemma: "book",
        pos: "noun",
        features: { number: "singular", case: "nominative" },
      })
    ).toThrow(/non-Tamil lemma/i);
  });

  it("renders loading state and live results accessibly on server render", () => {
    const loadingHtml = renderToStaticMarkup(
      React.createElement(
        LanguageProvider,
        null,
        React.createElement(MorphologyTool, { engineReady: false })
      )
    );
    expect(loadingHtml).toContain('role="status"');
    expect(loadingHtml).toContain("தமிழ் உருபனியல்");

    const readyHtml = renderToStaticMarkup(
      React.createElement(
        LanguageProvider,
        null,
        React.createElement(MorphologyTool, { engineReady: true })
      )
    );
    expect(readyHtml).toContain("படித்தார்கள்");
    expect(readyHtml).toContain("படி");
    expect(readyHtml).toContain('role="tablist"');
    expect(readyHtml).toContain("morph-analyze-word");
  });
});
