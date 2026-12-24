/**
 * OOXML Run-Aware Processor for Microsoft Word (Office.js)
 *
 * Transforms text inside <w:t> elements per <w:r> run while strictly preserving
 * inline character formatting (<w:rPr> bold, italic, underline, size, color),
 * tables, hyperlinks, and English/Latin run fonts.
 */

export function escapeXml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

export function unescapeXml(xmlText: string): string {
  const named: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };
  return xmlText.replace(/&(#x[0-9a-fA-F]+|#\d+|amp|lt|gt|quot|apos);/g, (_m, ref: string) =>
    ref[0] === "#"
      ? String.fromCodePoint(Number.parseInt(ref.slice(ref[1] === "x" ? 2 : 1), ref[1] === "x" ? 16 : 10))
      : named[ref]
  );
}

/** A <w:t> element with content; the self-closing <w:t/> is deliberately not matched. */
const TEXT_NODE = /(<w:t(?:\s[^>]*)?(?<!\/)>)([\s\S]*?)(<\/w:t>)/g;
/** Text nodes, native soft hyphens, and elements that end a word. */
const WORD_TOKEN =
  /(<w:t(?:\s[^>]*)?(?<!\/)>)([\s\S]*?)(<\/w:t>)|<w:softHyphen\s*\/>|<\/w:p>|<w:(?:tab|br|cr|sym|noBreakHyphen|drawing|footnoteReference|endnoteReference)\b[^>]*>/g;
const TAMIL_CHAR = /[\u0B80-\u0BFF]/;
const BREAK_OR_JOINER = /[\u00AD\u200B\p{Join_Control}]/u;

/** Removes soft hyphens and zero-width spaces that sit inside a Tamil word; all others stay. */
export function removeTamilBreaks(text: string): string {
  return text.replace(
    /(?<=[\u0B80-\u0BFF]\p{Join_Control}*)[\u00AD\u200B]+(?=\p{Join_Control}*[\u0B80-\u0BFF])/gu,
    ""
  );
}

/** Visible text of a payload, used to decide whether a paragraph really changed. */
export function ooxmlTextSignature(ooxml: string): string {
  let out = "";
  for (const m of ooxml.matchAll(WORD_TOKEN)) {
    if (m[1]) out += unescapeXml(m[2]);
    else if (m[0].startsWith("<w:softHyphen")) out += "\u00AD";
    else out += "\n";
  }
  return out;
}

const REVIEW_MARKUP =
  /<w:(?:ins|del|moveFrom|moveTo|rPrChange|pPrChange|commentRangeStart|commentRangeEnd|commentReference)\b/;

function documentBody(ooxml: string): string {
  const start = ooxml.indexOf("<w:body>");
  return start < 0 ? ooxml : ooxml.slice(start, ooxml.lastIndexOf("</w:body>"));
}

/** True when the document part holds comments or tracked changes. */
export function hasReviewMarkup(ooxml: string): boolean {
  return REVIEW_MARKUP.test(documentBody(ooxml));
}

/** Joins adjacent <w:r> runs with identical <w:rPr>, and adjacent <w:t> nodes, so words stay whole. */
export function mergeAdjacentRuns(ooxml: string): string {
  let merged = ooxml.replace(/<w:proofErr\b[^>]*\/>/g, "");
  let prev = "";
  while (merged !== prev) {
    prev = merged;
    merged = merged.replace(
      /(<w:t(?:\s[^>]*)?(?<!\/)>)((?:(?!<\/w:t>)[\s\S])*)<\/w:t><w:t(?:\s[^>]*)?(?<!\/)>((?:(?!<\/w:t>)[\s\S])*)(<\/w:t>)/g,
      (_m, openTag: string, a: string, b: string, closeTag: string) =>
        `${preserveSpace(openTag, unescapeXml(a + b))}${a}${b}${closeTag}`
    );
    merged = merged.replace(
      /<w:r(?:\s[^>]*)?(?<!\/)>(\s*<w:rPr>(?:(?!<\/w:rPr>)[\s\S])*<\/w:rPr>)?\s*(<w:t(?:\s[^>]*)?(?<!\/)>(?:(?!<\/w:t>)[\s\S])*<\/w:t>)\s*<\/w:r>\s*<w:r(?:\s[^>]*)?(?<!\/)>(\s*<w:rPr>(?:(?!<\/w:rPr>)[\s\S])*<\/w:rPr>)?\s*(<w:t(?:\s[^>]*)?(?<!\/)>(?:(?!<\/w:t>)[\s\S])*<\/w:t>)\s*<\/w:r>/g,
      (match, rPr1: string | undefined, t1: string, rPr2: string | undefined, t2: string) => {
        const norm1 = (rPr1 || "").trim();
        if (norm1 !== (rPr2 || "").trim()) return match;
        return `<w:r>${norm1}${t1}${t2}</w:r>`;
      }
    );
  }
  return merged;
}

function preserveSpace(openTag: string, text: string): string {
  return /^\s|\s$/.test(text) && !openTag.includes("xml:space=")
    ? openTag.replace("<w:t", '<w:t xml:space="preserve"')
    : openTag;
}

/** Why a sort was refused; thrown before anything is written. */
function refuse(reason: string): never {
  throw new Error(`Sorting stopped, nothing was changed: ${reason}.`);
}

const XML_TAG = /<(\/?)([\w:.-]+)(?:\s+[\w:.-]+\s*=\s*(?:"[^"]*"|'[^']*'))*\s*(\/?)>/g;

/** Splits the inner XML of an element into its direct child elements. */
function childElements(inner: string): Array<{ name: string; xml: string }> {
  const children: Array<{ name: string; xml: string }> = [];
  let depth = 0;
  let start = 0;
  for (const m of inner.matchAll(XML_TAG)) {
    const [tag, closing, name, selfClosing] = m;
    if (closing) {
      depth--;
    } else {
      if (depth === 0) start = m.index;
      if (!selfClosing) depth++;
    }
    if (depth === 0) children.push({ name, xml: inner.slice(start, m.index + tag.length) });
  }
  return children;
}

function assertMovable(xml: string): void {
  if (REVIEW_MARKUP.test(xml)) refuse("it contains comments or tracked changes");
  if (/<w:(?:footnoteReference|endnoteReference)\b/.test(xml)) refuse("it contains footnotes or endnotes");
  if (/<w:sdt\b/.test(xml)) refuse("it contains content controls");
  if (/<w:sectPr\b/.test(xml)) refuse("it contains a section break");
  const count = (re: RegExp) => (xml.match(re) ?? []).length;
  if (count(/w:fldCharType="begin"/g) !== count(/w:fldCharType="end"/g)) {
    refuse("a field continues across the items being sorted");
  }
  const ids = (tag: string) =>
    [...xml.matchAll(new RegExp(`<w:${tag}\\b[^>]*?w:id="([^"]*)"`, "g"))].map((m) => m[1]).sort().join();
  if (ids("bookmarkStart") !== ids("bookmarkEnd")) refuse("a bookmark spans several of the items being sorted");
}

function bodyRange(ooxml: string): { start: number; end: number } {
  const open = ooxml.indexOf("<w:body>");
  const end = ooxml.lastIndexOf("</w:body>");
  if (open < 0 || end < 0) refuse("Word did not return the document structure");
  return { start: open + "<w:body>".length, end };
}

/** Moves whole <w:p> elements: the paragraph at position i becomes the old paragraph order[i]. */
export function reorderOoxmlParagraphs(ooxml: string, order: number[]): string {
  const { start, end } = bodyRange(ooxml);
  const children = childElements(ooxml.slice(start, end)).filter((c) => c.name !== "w:proofErr");
  if (children.some((c) => c.name !== "w:p" && c.name !== "w:sectPr")) {
    refuse("the selection includes a table, content control or bookmark between paragraphs");
  }
  const paragraphs = children.filter((c) => c.name === "w:p");
  const extra = paragraphs.slice(order.length);
  if (paragraphs.length < order.length || extra.length > 1 || extra.some((p) => /<w:r\b/.test(p.xml))) {
    refuse("the selected paragraphs could not be matched to the document structure");
  }
  paragraphs.slice(0, order.length).forEach((p) => assertMovable(p.xml));
  const body = [
    ...order.map((i) => paragraphs[i].xml),
    ...extra.map((p) => p.xml),
    ...children.filter((c) => c.name === "w:sectPr").map((c) => c.xml),
  ].join("");
  return ooxml.slice(0, start) + body + ooxml.slice(end);
}

/** Moves whole <w:tr> elements of the single table in the payload. */
export function reorderOoxmlRows(ooxml: string, order: number[]): string {
  const { start, end } = bodyRange(ooxml);
  const tables = childElements(ooxml.slice(start, end)).filter((c) => c.name === "w:tbl");
  if (tables.length !== 1) refuse("the table could not be read");
  const table = tables[0].xml;
  const open = table.indexOf(">") + 1;
  const children = childElements(table.slice(open, table.lastIndexOf("</w:tbl>")));
  if (children.some((c) => !["w:tblPr", "w:tblGrid", "w:tr"].includes(c.name))) {
    refuse("the table has content controls or bookmarks between rows");
  }
  const rows = children.filter((c) => c.name === "w:tr");
  if (rows.length !== order.length) refuse("the table rows could not be matched");
  if (/<w:vMerge\b/.test(table)) refuse("the table has vertically merged cells");
  rows.forEach((r) => assertMovable(r.xml));
  const reordered =
    table.slice(0, open) +
    children.filter((c) => c.name !== "w:tr").map((c) => c.xml).join("") +
    order.map((i) => rows[i].xml).join("") +
    "</w:tbl>";
  return ooxml.replace(table, () => reordered);
}

function updateRunFont(runXml: string, fontFamily: string): string {
  if (!fontFamily.trim()) return runXml;
  const safeFont = escapeXml(fontFamily.trim());
  const rFontsTag = `<w:rFonts w:ascii="${safeFont}" w:hAnsi="${safeFont}" w:cs="${safeFont}" w:eastAsia="${safeFont}"/>`;

  if (/<w:rFonts\b[^>]*\/>/.test(runXml)) {
    return runXml.replace(/<w:rFonts\b[^>]*\/>/g, rFontsTag);
  }
  if (/<w:rPr>/.test(runXml)) {
    return runXml.replace("<w:rPr>", `<w:rPr>${rFontsTag}`);
  }
  // Inject <w:rPr> immediately after opening <w:r ...>
  return runXml.replace(/(<w:r\b[^>]*>)/, `$1<w:rPr>${rFontsTag}</w:rPr>`);
}

/**
 * Applies a pure text transformation to every <w:t> node in an OOXML payload,
 * preserving xml:space="preserve" and all sibling XML structure.
 */
export function transformOoxmlTextNodes(
  ooxml: string,
  transformText: (plainText: string) => string
): string {
  return ooxml.replace(
    TEXT_NODE,
    (_full, openTag: string, innerXml: string, closeTag: string) => {
      const decoded = unescapeXml(innerXml);
      const updated = transformText(decoded);
      if (updated === decoded) {
        return `${openTag}${innerXml}${closeTag}`;
      }
      const needsPreserve = /^\s|\s$/.test(updated);
      const normalizedOpen =
        needsPreserve && !openTag.includes("xml:space=")
          ? openTag.replace("<w:t", '<w:t xml:space="preserve"')
          : openTag;
      return `${normalizedOpen}${escapeXml(updated)}${closeTag}`;
    }
  );
}

/**
 * Run-aware OOXML transformation: transforms <w:t> inside each <w:r> independently
 * and ONLY updates <w:rFonts> on runs whose text actually changed and contains
 * Tamil Unicode characters—leaving English/Latin/number runs in their original font.
 */
export function transformOoxmlRunsWithFont(
  ooxml: string,
  transformText: (plainText: string) => string,
  unicodeFont?: string
): { xml: string; runsChanged: number } {
  let runsChanged = 0;

  const xml = ooxml.replace(/<w:r\b[^>]*>[\s\S]*?<\/w:r>/g, (runXml) => {
    let changedInRun = false;
    let hasTamilResult = false;

    const updatedRun = runXml.replace(
      TEXT_NODE,
      (_full, openTag: string, innerXml: string, closeTag: string) => {
        const decoded = unescapeXml(innerXml);
        const updated = transformText(decoded);
        if (updated === decoded) {
          return `${openTag}${innerXml}${closeTag}`;
        }
        changedInRun = true;
        if (/[\u0B80-\u0BFF]/.test(updated)) {
          hasTamilResult = true;
        }
        const needsPreserve = /^\s|\s$/.test(updated);
        const normalizedOpen =
          needsPreserve && !openTag.includes("xml:space=")
            ? openTag.replace("<w:t", '<w:t xml:space="preserve"')
            : openTag;
        return `${normalizedOpen}${escapeXml(updated)}${closeTag}`;
      }
    );

    if (!changedInRun) return runXml;
    runsChanged++;
    if (unicodeFont && hasTamilResult) {
      return updateRunFont(updatedRun, unicodeFont);
    }
    return updatedRun;
  });

  return { xml, runsChanged };
}

/** The text of a payload as one string, with <w:softHyphen/> as U+00AD. */
function flatText(ooxml: string): string {
  let flat = "";
  for (const m of ooxml.matchAll(WORD_TOKEN)) {
    if (m[1]) flat += unescapeXml(m[2]);
    else if (m[0].startsWith("<w:softHyphen")) flat += "\u00AD";
    else flat += "\n";
  }
  return flat;
}

// Placeholder for a removed <w:softHyphen/> (a noncharacter, so never present in input).
const GONE = "\uFFFF";

/** Drops runs that held nothing but removed soft hyphens, then the placeholders. */
function dropGone(ooxml: string): string {
  return ooxml
    .replace(/<w:r(?:\s[^>]*)?(?<!\/)>[\s\S]*?<\/w:r>/g, (runXml) => {
      const content = runXml
        .replace(/^<w:r\b[^>]*>/, "")
        .replace(/<\/w:r>$/, "")
        .replace(/<w:rPr>[\s\S]*?<\/w:rPr>/, "")
        .trim();
      return content === GONE ? "" : runXml;
    })
    .replaceAll(GONE, "");
}

/**
 * Replaces the spans that `findSpans` returns for the payload's text. A span may cross
 * runs and soft hyphens; everything outside it keeps its text, breaks and formatting.
 */
export function replaceOoxmlSpans(
  ooxml: string,
  findSpans: (text: string) => Array<[number, number]>,
  replacement: string
): string {
  const spans = findSpans(flatText(ooxml));
  if (spans.length === 0) return ooxml;
  const spanAt = (i: number) => spans.find(([start, end]) => i >= start && i < end);

  let pos = 0;
  const marked = ooxml.replace(WORD_TOKEN, (full, openTag?: string, inner?: string, closeTag?: string) => {
    if (openTag) {
      const decoded = unescapeXml(inner!);
      let updated = "";
      for (let i = 0; i < decoded.length; i++, pos++) {
        const span = spanAt(pos);
        if (!span) updated += decoded[i];
        else if (pos === span[0]) updated += replacement;
      }
      return updated === decoded ? full : `${preserveSpace(openTag, updated)}${escapeXml(updated)}${closeTag}`;
    }
    const inSpan = spanAt(pos++);
    return inSpan && full.startsWith("<w:softHyphen") ? GONE : full;
  });
  return dropGone(marked);
}

/**
 * Removes the soft hyphens (<w:softHyphen/> or U+00AD) and zero-width spaces that sit
 * inside Tamil words, then rejoins the split runs. Breaks in other words are left alone,
 * and a payload without any Tamil break is returned unchanged.
 */
export function removeOoxmlHyphens(ooxml: string): string {
  // Flatten the text so each break can see its neighbours across runs.
  const flat = flatText(ooxml);

  const neighbour = (from: number, step: number): string => {
    let i = from + step;
    while (BREAK_OR_JOINER.test(flat[i] ?? "")) i += step;
    return flat[i] ?? "";
  };
  const drop = (i: number) => TAMIL_CHAR.test(neighbour(i, -1)) && TAMIL_CHAR.test(neighbour(i, 1));

  let pos = 0;
  let removed = false;
  const marked = ooxml.replace(WORD_TOKEN, (full, openTag?: string, inner?: string, closeTag?: string) => {
    if (openTag) {
      const decoded = unescapeXml(inner!);
      let kept = "";
      for (let i = 0; i < decoded.length; i++, pos++) {
        if ((decoded[i] === "\u00AD" || decoded[i] === "\u200B") && drop(pos)) removed = true;
        else kept += decoded[i];
      }
      return kept === decoded ? full : `${preserveSpace(openTag, kept)}${escapeXml(kept)}${closeTag}`;
    }
    const at = pos++;
    if (full.startsWith("<w:softHyphen") && drop(at)) {
      removed = true;
      return GONE;
    }
    return full;
  });
  if (!removed) return ooxml;

  // Drop runs that only held a removed <w:softHyphen/>, then rejoin the fragments.
  return mergeAdjacentRuns(dropGone(marked));
}

export function hasOoxmlSoftHyphens(ooxml: string): boolean {
  return /<w:softHyphen\s*\/>|\u00AD/.test(ooxml);
}

export function hasOoxmlZeroWidthWrap(ooxml: string): boolean {
  return /\u200B/.test(ooxml);
}

/**
 * Smart toggle for Word hyphenation / invisible wrap:
 * - If the target mode is ALREADY active on `ooxml`, removes it (toggles OFF).
 * - Otherwise strips any other break mode and applies the requested mode (toggles ON / switches mode).
 */
export function toggleHyphenateOoxml(
  ooxml: string,
  hyphenateFn: (plainText: string, delimiter: string) => string,
  useNativeSoftHyphen = true
): { xml: string; action: "applied" | "removed" | "unchanged" } {
  const alreadyInRequestedMode = useNativeSoftHyphen
    ? hasOoxmlSoftHyphens(ooxml) && !hasOoxmlZeroWidthWrap(ooxml)
    : hasOoxmlZeroWidthWrap(ooxml) && !hasOoxmlSoftHyphens(ooxml);

  if (alreadyInRequestedMode) {
    const cleaned = removeOoxmlHyphens(ooxml);
    return { xml: cleaned, action: cleaned !== ooxml ? "removed" : "unchanged" };
  }

  const applied = hyphenateOoxml(ooxml, hyphenateFn, useNativeSoftHyphen);
  return { xml: applied, action: applied !== ooxml ? "applied" : "unchanged" };
}

/**
 * Applies Tamil syllabic hyphenation to an OOXML payload.
 * When `useNativeSoftHyphen` is true, injects Word's native `<w:softHyphen/>`
 * elements between split `<w:t>` fragments so Word shows `-` only on wrap.
 * When false, injects Zero-Width Space (`\u200B`) for clean wrap without `-`.
 * A payload whose text would not change is returned unchanged.
 */
export function hyphenateOoxml(
  ooxml: string,
  hyphenateFn: (plainText: string, delimiter: string) => string,
  useNativeSoftHyphen = true
): string {
  const cleaned = mergeAdjacentRuns(removeOoxmlHyphens(ooxml));
  let result: string;
  if (!useNativeSoftHyphen) {
    result = transformOoxmlTextNodes(cleaned, (txt) => hyphenateFn(txt, "\u200B"));
  } else {
    // A noncharacter marker keeps soft hyphens the user typed in other words as text.
    const MARK = "\uFFFF";
    result = cleaned.replace(TEXT_NODE, (full, openTag: string, innerXml: string, closeTag: string) => {
      const withMarker = hyphenateFn(unescapeXml(innerXml), MARK);
      if (!withMarker.includes(MARK)) return full;
      return withMarker
        .split(MARK)
        .map((part) => `${preserveSpace(openTag, part)}${escapeXml(part)}${closeTag}`)
        .join("<w:softHyphen/>");
    });
  }
  return ooxmlTextSignature(result) === ooxmlTextSignature(ooxml) ? ooxml : result;
}

/**
 * Legacy export kept for compatibility: applies font family across all runs.
 * Prefer `transformOoxmlRunsWithFont` so non-Tamil runs keep their fonts.
 */
export function applyOoxmlUnicodeFont(ooxml: string, fontFamily: string): string {
  if (!fontFamily.trim()) return ooxml;
  return ooxml.replace(/<w:r\b[^>]*>[\s\S]*?<\/w:r>/g, (runXml) =>
    updateRunFont(runXml, fontFamily)
  );
}
