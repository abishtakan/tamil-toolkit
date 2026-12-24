import type { EditResult, InspectionSource } from "../shared/messages.js";
import {
  focusedEditor,
  getEditorFullText,
  getSelectedText,
  replaceCharsBeforeCaret,
  replaceFieldRange,
  selectionSettled,
} from "./editor-adapter.js";

export type EditScope = "selection" | "active-editor";
export type RepairFn = (texts: string[]) => Promise<string[] | null>;

/** Content that a plain-text replacement would silently delete. */
const NON_TEXT_CONTENT = "img, picture, svg, canvas, video, audio, iframe, object, table, input, button, hr";

const isField = (el: Element): el is HTMLInputElement | HTMLTextAreaElement =>
  el.tagName === "INPUT" || el.tagName === "TEXTAREA";

export interface ContextText {
  text: string;
  source: InspectionSource;
  editable: boolean;
}

export function readContextText(mode: "auto" | "visible-page"): ContextText {
  if (mode === "visible-page") {
    return { text: (document.body?.innerText ?? "").slice(0, 120_000), source: "visible-page", editable: false };
  }
  const editor = focusedEditor();
  const selected = getSelectedText();
  if (selected.trim().length > 0) {
    return { text: selected, source: "selection", editable: editor !== null };
  }
  if (editor) {
    return { text: getEditorFullText(editor), source: "active-editor", editable: true };
  }
  return { text: "", source: "manual", editable: false };
}

/** The selection inside the focused editor, or null when it lies elsewhere or is empty. */
function editorSelection(editor: HTMLElement): Range | null {
  const sel = document.getSelection();
  if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return null;
  const range = sel.getRangeAt(0);
  return editor.contains(range.startContainer) && editor.contains(range.endContainer) ? range : null;
}

export async function insertText(text: string): Promise<EditResult> {
  const editor = focusedEditor();
  if (!editor) return { replaced: false, reason: "no-editor" };
  return (await replaceCharsBeforeCaret(editor, 0, text)) ? { replaced: true } : { replaced: false, reason: "no-editor" };
}

/** Replaces the selection, provided it still holds the text the user was shown. */
export async function replaceSelection(expected: string, text: string): Promise<EditResult> {
  const editor = focusedEditor();
  if (!editor) return { replaced: false, reason: "no-editor" };
  if (!expected || getSelectedText() !== expected) return { replaced: false, reason: "text-changed" };
  if (!isField(editor)) {
    const range = editorSelection(editor);
    if (!range) return { replaced: false, reason: "text-changed" };
    if (Array.from(editor.querySelectorAll(NON_TEXT_CONTENT)).some((node) => range.intersectsNode(node))) {
      return { replaced: false, reason: "rich-content" };
    }
  }
  return (await replaceCharsBeforeCaret(editor, 0, text)) ? { replaced: true } : { replaced: false, reason: "no-editor" };
}

interface Segment {
  index: number;
  data: string;
  start: number;
  end: number;
}

function editableTextNodes(editor: HTMLElement): Text[] {
  const walker = document.createTreeWalker(editor, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (node.parentElement?.isContentEditable) nodes.push(node as Text);
  }
  return nodes;
}

function segmentsIn(editor: HTMLElement, range: Range | null): Segment[] {
  return editableTextNodes(editor).flatMap((node, index) => {
    if (range && !range.intersectsNode(node)) return [];
    const start = range?.startContainer === node ? range.startOffset : 0;
    const end = range?.endContainer === node ? range.endOffset : node.data.length;
    return end > start ? [{ index, data: node.data, start, end }] : [];
  });
}

/**
 * Narrows a repair to the words it changes. Everything else stays as the page had it, including the
 * spaces next to a link or image, which browsers would put back as no-break spaces.
 */
function changedWords(before: string, after: string): { start: number; end: number; text: string } {
  const isSpace = (ch: string | undefined): boolean => ch !== undefined && /\s/.test(ch);
  let start = 0;
  while (start < before.length && before[start] === after[start]) start += 1;
  while (start > 0 && !isSpace(before[start - 1])) start -= 1;
  let tail = 0;
  const limit = Math.min(before.length, after.length) - start;
  while (tail < limit && before.at(-1 - tail) === after.at(-1 - tail)) tail += 1;
  while (tail > 0 && !isSpace(before.at(-tail))) tail -= 1;
  return { start, end: before.length - tail, text: after.slice(start, after.length - tail) };
}

/**
 * Repairs malformed Tamil in the focused editor. Rich text is repaired one text node at a time,
 * so links, images and character formatting around it are never touched.
 */
export async function repairInEditor(repair: RepairFn, scope: EditScope, expected?: string): Promise<EditResult> {
  const editor = focusedEditor();
  if (!editor) return { replaced: false, reason: "no-editor" };
  const current = (): string => (scope === "selection" ? getSelectedText() : getEditorFullText(editor));
  const original = current();
  if (!original || (expected !== undefined && original !== expected)) {
    return { replaced: false, reason: "text-changed" };
  }

  if (isField(editor)) {
    const start = scope === "selection" ? (editor.selectionStart ?? 0) : 0;
    const fixed = (await repair([original]))?.[0];
    if (fixed === undefined) return { replaced: false, reason: "unreachable" };
    if (focusedEditor() !== editor || current() !== original) return { replaced: false, reason: "text-changed" };
    if (fixed === original) return { replaced: true };
    const change = changedWords(original, fixed);
    return replaceFieldRange(editor, start + change.start, start + change.end, change.text)
      ? { replaced: true }
      : { replaced: false, reason: "no-editor" };
  }

  const range = scope === "selection" ? editorSelection(editor) : null;
  if (scope === "selection" && !range) return { replaced: false, reason: "text-changed" };
  const segments = segmentsIn(editor, range);
  const fixed = await repair(segments.map((s) => s.data.slice(s.start, s.end)));
  if (!fixed) return { replaced: false, reason: "unreachable" };

  // Last to first, so an edit never shifts the text nodes still to be repaired.
  for (let i = segments.length - 1; i >= 0; i -= 1) {
    const { index, data, start, end } = segments[i];
    const segment = data.slice(start, end);
    if (fixed[i] === segment) continue;
    const change = changedWords(segment, fixed[i]);
    const node = editableTextNodes(editor)[index];
    if (focusedEditor() !== editor || node?.data !== data) return { replaced: false, reason: "text-changed" };
    const settled = selectionSettled(document);
    document.getSelection()?.setBaseAndExtent(node, start + change.start, node, start + change.end);
    await settled;
    if (!(await replaceCharsBeforeCaret(editor, 0, change.text))) return { replaced: false, reason: "no-editor" };
  }
  return { replaced: true };
}
