import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { renderManifestXml } from "../../scripts/build-manifest.mjs";
import * as client from "../lib/lexicon-client.js";
import * as ooxml from "../lib/ooxml.js";
import * as engine from "../lib/tamil-engine.js";
import * as adapter from "../lib/word-adapter.js";
import { registerRibbonCommands } from "../commands.js";
import { windows1252Bytes, windows1252Text } from "../../../shared/windows-1252.js";
import { FakeWord, pkg, run } from "./fake-word.js";

const addinDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (rel: string) => fs.readFileSync(path.join(addinDir, rel), "utf8");

beforeAll(() => {
  engine.initTamilEngineSync(fs.readFileSync(path.join(addinDir, "src", "wasm", "tamil_toolkit_bg.wasm")));
});
afterEach(() => vi.unstubAllGlobals());

function install(paragraphs: string[]): FakeWord {
  const fake = new FakeWord(paragraphs);
  vi.stubGlobal("Word", fake.api);
  return fake;
}

async function ticks(n = 6, layout: "phonetic-v1" | "bamini" = "phonetic-v1"): Promise<void> {
  for (let i = 0; i < n; i++) await adapter.runDirectLiveTypingTick(layout, "", () => true);
}

const tamil = /[\u0B80-\u0BFF]/;
const LONG = "\u0BAA\u0BB2\u0BCD\u0B95\u0BB2\u0BC8\u0B95\u0BCD\u0B95\u0BB4\u0B95\u0BAE\u0BCD";
const hy = (txt: string, delimiter: string) => engine.hyphenateText(txt, { delimiter, leftMin: 3, rightMin: 3 });

describe("Live Typing converts only characters typed after the anchor", () => {
  it("leaves a parked cursor's existing English alone", async () => {
    for (const layout of ["phonetic-v1", "bamini"] as const) {
      adapter.resetLiveTypingCache();
      const fake = install(["Please see the annexure for details. "]);
      await ticks(6, layout);
      expect(fake.text(0)).toBe("Please see the annexure for details. ");
    }
  });

  it("converts newly typed words and keeps the text before them", async () => {
    adapter.resetLiveTypingCache();
    const fake = install(["Dear Sir. "]);
    await ticks();
    fake.type("vanakkam ");
    await ticks();
    expect(fake.text(0).startsWith("Dear Sir. ")).toBe(true);
    expect(fake.text(0).slice(10)).toMatch(tamil);
    expect(fake.text(0).slice(10)).not.toMatch(/[A-Za-z]/);
  });

  it("re-anchors when the cursor moves to another paragraph or forward", async () => {
    adapter.resetLiveTypingCache();
    const fake = install(["", "Dear Sir ", "Kind regards to all "]);
    await ticks();
    fake.moveCursor(1, 9);
    await ticks();
    fake.moveCursor(2, 5);
    await ticks();
    fake.moveCursor(2, 20);
    await ticks();
    expect([fake.text(0), fake.text(1), fake.text(2)]).toEqual(["", "Dear Sir ", "Kind regards to all "]);
  });

  it("does not convert the tail of a word the cursor was parked inside, or a paste", async () => {
    adapter.resetLiveTypingCache();
    const fake = install(["the mon"]);
    await ticks();
    fake.type("key ");
    await ticks();
    expect(fake.text(0)).toBe("the monkey ");
    const pasted = "this whole sentence was pasted from somewhere else ";
    fake.type(pasted);
    await ticks();
    expect(fake.text(0)).toBe(`the monkey ${pasted}`);
  });
});

describe("Sorting keeps formatting or refuses before changing anything", () => {
  const bold = `<w:p><w:pPr><w:pStyle w:val="H2"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>b</w:t></w:r></w:p>`;
  const link = `<w:p><w:hyperlink r:id="rId9">${run("a")}</w:hyperlink></w:p>`;

  it("moves whole paragraphs with their runs, styles and hyperlinks", async () => {
    const fake = install([bold, link]);
    fake.selectAll();
    await adapter.runSortSelectionParagraphs();
    expect(fake.xml()).toEqual([link, bold]);
  });

  it.each([
    ["footnote", `<w:p>${run("a")}<w:r><w:footnoteReference w:id="1"/></w:r></w:p>`],
    ["comment", `<w:p><w:commentRangeStart w:id="0"/>${run("a")}<w:commentRangeEnd w:id="0"/></w:p>`],
    ["tracked change", `<w:p><w:ins w:id="3">${run("a")}</w:ins></w:p>`],
    ["open field", `<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>${run("a")}</w:p>`],
  ])("refuses a paragraph with a %s", async (_name, rich) => {
    const fake = install([bold, rich]);
    fake.selectAll();
    await expect(adapter.runSortSelectionParagraphs()).rejects.toThrow(/nothing was changed/i);
    expect(fake.xml()).toEqual([bold, rich]);
    expect(fake.writes).toBe(0);
  });

  const cell = (inner: string) => `<w:tc>${inner}</w:tc>`;
  const row = (t: string, extra = "") => `<w:tr>${cell(`<w:p><w:r><w:rPr><w:i/></w:rPr><w:t>${t}</w:t></w:r>${extra}</w:p>`)}</w:tr>`;

  it("moves whole table rows with their formatting", async () => {
    const fake = install([]);
    fake.setTable([row("h"), row("b"), row("a")], [["h"], ["b"], ["a"]]);
    await adapter.runSortSelectedTable({ columnIndex: 0, hasHeader: true });
    expect(fake.tableRows()).toEqual([row("h"), row("a"), row("b")]);
  });

  it("refuses a table with vertically merged cells", async () => {
    const fake = install([]);
    const rows = [row("b"), `<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p>${run("a")}</w:p></w:tc></w:tr>`];
    fake.setTable(rows, [["b"], ["a"]]);
    await expect(adapter.runSortSelectedTable({ columnIndex: 0, hasHeader: false })).rejects.toThrow(/nothing was changed/i);
    expect(fake.writes).toBe(0);
  });
});

describe("Word breaks are only touched inside Tamil words", () => {
  const eng = `<w:p><w:r><w:t>extra</w:t></w:r><w:r><w:softHyphen/></w:r><w:r><w:t>ordinary long\u200Bword co\u00ADoperate</w:t></w:r></w:p>`;

  it("keeps breaks in non-Tamil words on hyphenate and remove", () => {
    expect(ooxml.removeOoxmlHyphens(eng)).toBe(eng);
    expect(ooxml.hyphenateOoxml(eng, hy, true)).toBe(eng);
  });

  it("removes only the Tamil breaks in mixed text", () => {
    const mixed = `<w:p>${run("co\u00ADop \u0BAA\u0BB2\u0BCD\u00AD\u0B95\u0BB2\u0BC8")}</w:p>`;
    expect(ooxml.removeOoxmlHyphens(mixed)).toContain("co\u00ADop \u0BAA\u0BB2\u0BCD\u0B95\u0BB2\u0BC8");
  });

  it("does not rewrite a paragraph whose text did not change", async () => {
    const fake = install([`<w:p><w:proofErr w:type="spellStart"/>${run("hello")}<w:proofErr w:type="spellEnd"/></w:p>`]);
    const summary = await adapter.runHyphenation("document");
    expect(fake.writes).toBe(0);
    expect(summary.rangesModified).toBe(0);
  });
});

describe("Text split across runs", () => {
  it("converts Bamini joined across identically formatted runs", async () => {
    const fake = install([`<w:p>${run("n")}<w:proofErr w:type="spellStart"/>${run("fh")}</w:p>`]);
    await adapter.runLegacyToUnicode("document", "bamini", "");
    expect(fake.plain(0)).toBe("\u0B95\u0BCA");
  });

  it("finds a word the add-in itself hyphenated", async () => {
    const hyphenated = ooxml.hyphenateOoxml(`<w:p>${run(LONG)}</w:p>`, hy, true);
    expect(hyphenated).toContain("<w:softHyphen/>");
    const fake = install([hyphenated]);
    const res = await adapter.runTamilFindAndReplace("document", LONG, "\u0B85");
    expect(res.totalReplacements).toBe(1);
    expect(fake.plain(0)).toBe("\u0B85");
  });

  it("changes only the matched span and keeps the breaks in every other word", async () => {
    const other = "<w:t>\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD\u00AD\u0BA8\u0BBE\u200B\u0B9F\u0BC1</w:t><w:softHyphen/><w:t>\u0B95\u0BB3\u0BCD</w:t>";
    const matched = "<w:t xml:space=\"preserve\">\u0BAA\u0BB2\u0BCD\u0B95\u0BB2\u0BC8\u0B95\u0BCD</w:t><w:softHyphen/><w:t xml:space=\"preserve\">\u0B95\u0BB4\u200B\u0B95\u0BAE\u0BCD </w:t>";
    const fake = install([`<w:p><w:r><w:rPr><w:b/></w:rPr>${matched}${other}</w:r></w:p>`]);
    const res = await adapter.runTamilFindAndReplace("document", LONG, "\u0B85");
    expect(res.totalReplacements).toBe(1);
    expect(fake.xml()[0]).toContain(other);
    expect(fake.xml()[0]).toContain("<w:rPr><w:b/></w:rPr>");
    expect(ooxml.ooxmlTextSignature(fake.xml()[0])).toBe(
      "\u0B85 \u0BA4\u0BAE\u0BBF\u0BB4\u0BCD\u00AD\u0BA8\u0BBE\u200B\u0B9F\u0BC1\u00AD\u0B95\u0BB3\u0BCD\n"
    );
  });

  it("handles self-closing w:t and numeric character references", () => {
    const upper = (s: string) => s.toUpperCase();
    expect(ooxml.transformOoxmlTextNodes(`<w:r><w:t/></w:r>${run("a")}`, upper)).toBe(`<w:r><w:t/></w:r>${run("A")}`);
    expect(ooxml.transformOoxmlTextNodes("<w:t>a&#x200C;b</w:t>", upper)).toBe(`<w:t>A${String.fromCodePoint(0x200c)}B</w:t>`);
  });
});

describe("Legacy bytes follow Windows-1252", () => {
  it("maps browser-decoded scalars to bytes 0x80-0x9F and back", () => {
    expect(windows1252Bytes("\u20AC\u201A\u0192\u2122\u0178\u0081\u00E9")).toEqual([0x80, 0x82, 0x83, 0x99, 0x9f, 0x81, 0xe9]);
    expect(windows1252Text([0x80, 0x99, 0x81, 0xe9])).toBe("\u20AC\u2122\u0081\u00E9");
  });

  it("rejects other scalars instead of truncating them", () => {
    expect(windows1252Bytes("\u0BA4")).toBeNull();
    expect(engine.convertLegacyToUnicode("\u0BA4", "tscii").text).toBe("\u0BA4");
  });
});

describe("Automatic encoding detection", () => {
  // Without LLA + pulli, which the Anjal source table gives the same byte as SSA + pulli.
  const sentence = "தமிழ் மொழி உலகின் பழமையான மொழிகளில் ஒன்று என்று அவர் கூறினார்";

  it.each(["bamini", "tscii", "tab", "tam", "anjal", "vanavil", "lt_tm"] as const)("converts %s text", (encoding) => {
    const shown = engine.convertUnicodeToLegacy(sentence, encoding);
    expect(shown).not.toBe(sentence);
    expect(engine.convertLegacyToUnicode(shown)).toMatchObject({ text: sentence, detectedEncoding: encoding });
  });

  it.each([
    sentence,
    "The quick brown fox jumps over the lazy dog.",
    "Invoice total: 1,250.00 (GST included)",
    "Page 3 of 12",
    "Curriculum Vitae",
    "Se\u00F1or Mu\u00F1oz \u2013 caf\u00E9 \u201Cna\u00EFve\u201D",
    "https://example.com/a?b=1&c=2",
    "support@example.com",
    "Ltd",
    "2026",
    "a",
    " ",
  ])("leaves %j alone", (text) => {
    expect(engine.convertLegacyToUnicode(text)).toMatchObject({ text, detectedEncoding: "unicode" });
  });
});

describe("Comments and tracked changes", () => {
  it("warns before rewriting, and proceeds only when repeated", async () => {
    const xml = `<w:p><w:commentRangeStart w:id="0"/>${run(LONG)}<w:commentRangeEnd w:id="0"/></w:p>`;
    const fake = install([xml]);
    await expect(adapter.runHyphenation("document")).rejects.toThrow(/comments or tracked changes/);
    expect(fake.writes).toBe(0);
    await adapter.runHyphenation("document");
    expect(fake.writes).toBe(1);
  });
});

describe("Partial failures are reported", () => {
  it("ribbon commands surface failed ranges as errors", async () => {
    const fake = install([`<w:p>${run(LONG)}</w:p>`]);
    fake.failWrites = true;
    fake.selectAll();
    const actions = new Map<string, (e: unknown) => void>();
    vi.stubGlobal("Office", { actions: { associate: (n: string, f: (e: unknown) => void) => actions.set(n, f) } });
    const seen: Array<[string, string]> = [];
    registerRibbonCommands((message, kind) => seen.push([message, kind]));
    for (const name of ["hyphenateSelectionCommand", "wrapWithoutHyphenCommand", "hyphenateDocumentCommand"]) {
      seen.length = 0;
      await new Promise<void>((done) => actions.get(name)!({ completed: done }));
      expect(seen.at(-1)?.[1], name).toBe("error");
      expect(seen.at(-1)?.[0], name).toMatch(/failed/);
    }
  });

  it("taskpane status lines all go through the failure-aware summary", () => {
    expect(adapter.describeResult("ok", { rangesFailed: 2 })).toEqual({
      message: "ok 2 range(s) failed; the document may be partly changed (Ctrl+Z to undo).",
      kind: "error",
    });
    const source = read("src/taskpane.ts");
    for (const lead of ["Converted ", "Soft-hyphenated", "Applied invisible wrap", "Removed Tamil word breaks", "Encoded", "Done:", "Replaced \\$"]) {
      expect(source).toMatch(new RegExp(`reportResult\\(\\s*\`${lead}`));
      expect(source).not.toMatch(new RegExp(`setStatus\\(\\s*\`${lead}(?!\\{payload|")`));
    }
  });
});

describe("Auto-inspect", () => {
  it("reads only the current paragraph when nothing is selected", async () => {
    install(["first paragraph", "second paragraph"]);
    expect(await adapter.readAutoInspectTarget()).toEqual({ text: "first paragraph", scope: "paragraph" });
  });
});

describe("Lexicon pack host", () => {
  const next = "https://tamil-toolkit-playground.vercel.app/lexicon-packs/MANIFEST.json";
  const old = "https://github.com/abishtakan/tamil-toolkit/releases/latest/download/MANIFEST.json";
  const storage = (value: string) => {
    const data = new Map([["tamil-toolkit-word-lexicon-manifest", value]]);
    vi.stubGlobal("window", {
      localStorage: { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => data.set(k, v), removeItem: (k: string) => data.delete(k) },
    });
  };

  it("defaults to the CORS-enabled host, migrates the old default and keeps custom URLs", () => {
    expect(client.DEFAULT_LEXICON_MANIFEST_URL).toBe(next);
    storage(old);
    expect(client.getSavedLexiconPrefs().manifestUrl).toBe(next);
    storage("https://example.org/MANIFEST.json");
    expect(client.getSavedLexiconPrefs().manifestUrl).toBe("https://example.org/MANIFEST.json");
  });
});

describe("Serving and release files", () => {
  it("binds the local server to loopback without wildcard CORS", () => {
    expect(read("server.js")).toContain('server.listen(PORT, "127.0.0.1"');
    expect(read("server.js")).not.toContain("Access-Control-Allow-Origin");
    expect(read("vite.config.ts")).not.toContain("Access-Control-Allow-Origin");
    expect(fs.existsSync(path.join(addinDir, "create_cert.ps1"))).toBe(false);
  });

  it("ships a CSP that allows office.js, WASM and the pack host", () => {
    for (const rel of ["public/vercel.json", "public/_headers"]) {
      const text = read(rel);
      expect(text).toContain("Content-Security-Policy");
      expect(text).toContain("https://appsforoffice.microsoft.com");
      expect(text).toContain("'wasm-unsafe-eval'");
      expect(text).toContain("connect-src 'self' https:");
    }
  });

  it("keeps the release manifest identical to the generated production manifest", () => {
    const expected = renderManifestXml("https://tamil-toolkit-word.vercel.app");
    for (const rel of ["manifest.xml", "release/tamil-toolkit-word-manifest.xml"]) {
      expect(read(rel).replace(/\r\n/g, "\n")).toBe(expected.replace(/\r\n/g, "\n"));
    }
  });
});
