import { getBrowserApi } from "../shared/browser-api.js";
import { stringsFor } from "../shared/i18n.js";
import {
  LIVE_INSPECT_PORT,
  type EditorKind,
  type InspectionSource,
  type LiveInspectUpdate,
  type RuntimeRequest,
  type TypingLayout,
  type UiLang,
} from "../shared/messages.js";
import {
  detectEditorKind,
  focusedEditor,
  getCaretViewportRect,
  getEditorFullText,
  getSelectedText,
  getTextBeforeCaret,
  hasNonCollapsedSelection,
  replaceCharsBeforeCaret,
  supportedEditor,
} from "./editor-adapter.js";
import { FloatingPill } from "./floating-pill.js";
import { HybridTypingEngine } from "./live-typing.js";
import { insertText, readContextText, repairInEditor, replaceSelection } from "./page-edits.js";
import { TypingSession, type TypingTarget } from "./typing-session.js";

const api = getBrowserApi();

// Compared with `true` because a page element with this id would also show up here.
if ((globalThis as Record<string, unknown>).__TAMIL_TOOLKIT_CONTENT_INIT__ !== true) {
  (globalThis as Record<string, unknown>).__TAMIL_TOOLKIT_CONTENT_INIT__ = true;

  let disposed = false;
  let enabled = false;
  /** False until the background sets a state in this document, which tells a new page from an old one. */
  let configured = false;
  let layout: TypingLayout = "phonetic-v1";
  let uiLang: UiLang = "en";
  let showMicroCounter = true;
  /** The page editor used last. The pill needs it, because a click there can take the focus. */
  let activeEl: HTMLElement | null = null;
  let activeEditorKind: EditorKind = "none";
  let inspectDebounceTimer: number | null = null;
  let liveStreamTimer: number | null = null;
  const inspectPorts = new Set<{ postMessage(update: LiveInspectUpdate): void }>();

  const cleanupCallbacks: Array<() => void> = [];

  function teardownOrphan(): void {
    if (disposed) return;
    disposed = true;
    enabled = false;
    if (inspectDebounceTimer !== null) window.clearTimeout(inspectDebounceTimer);
    if (liveStreamTimer !== null) window.clearTimeout(liveStreamTimer);
    for (const fn of cleanupCallbacks) fn();
    cleanupCallbacks.length = 0;
    pill.destroy();
    delete (globalThis as Record<string, unknown>).__TAMIL_TOOLKIT_CONTENT_INIT__;
  }

  /** An engine reply that never comes must not hold back the keys the user has typed since. */
  const ENGINE_TIMEOUT_MS = 5000;
  const askEngine = (text: string, scheme: TypingLayout): Promise<any> =>
    Promise.race([
      safeSendMessage({ type: "ENGINE_TRANSLITERATE", text, scheme }),
      new Promise((resolve) => setTimeout(resolve, ENGINE_TIMEOUT_MS)),
    ]);

  async function safeSendMessage(msg: unknown): Promise<any> {
    if (disposed || !api?.runtime?.id) {
      teardownOrphan();
      return null;
    }
    try {
      return await api.runtime.sendMessage(msg);
    } catch (err) {
      const text = err instanceof Error ? err.message : String(err);
      if (text.includes("Extension context invalidated") || !api?.runtime?.id) {
        teardownOrphan();
      }
      return null;
    }
  }

  function addDocListener<K extends keyof DocumentEventMap>(
    type: K,
    listener: (ev: DocumentEventMap[K]) => void
  ): void {
    document.addEventListener(type, listener, true);
    cleanupCallbacks.push(() => document.removeEventListener(type, listener, true));
  }

  function streamToInspect(text: string, source: InspectionSource, editable: boolean): void {
    if (disposed || inspectPorts.size === 0) return;
    if (liveStreamTimer !== null) window.clearTimeout(liveStreamTimer);
    liveStreamTimer = window.setTimeout(() => {
      for (const port of inspectPorts) port.postMessage({ text, source, editable });
    }, 120);
  }

  const targetFor = (el: HTMLElement): TypingTarget => ({
    editor: el,
    textBeforeCaret: () => getTextBeforeCaret(el),
    hasSelection: () => hasNonCollapsedSelection(el),
    replace: (expected, replacement) => replaceCharsBeforeCaret(el, expected.length, replacement, expected),
  });

  const transliterateViaBackground = async (raw: string, scheme: TypingLayout): Promise<string> => {
    const res = await askEngine(raw, scheme);
    return res?.ok && typeof res.output === "string" ? res.output : raw;
  };

  const suggestViaBackground = async (raw: string, scheme: TypingLayout): Promise<string[]> => {
    const res = await askEngine(raw, scheme);
    if (res?.ok && Array.isArray(res.candidates) && res.candidates.length > 0) {
      return res.candidates.filter((c: unknown): c is string => typeof c === "string" && c.length > 0);
    }
    if (res?.ok && typeof res.output === "string" && res.output.length > 0) {
      return [res.output];
    }
    return raw ? [raw] : [];
  };

  const typingEngine = new HybridTypingEngine(layout, transliterateViaBackground, suggestViaBackground);

  const pill = new FloatingPill({
    onToggleEnabled: () => {
      void safeSendMessage({ type: "TOGGLE_LIVE_TYPING", enabled: !enabled });
    },
    onChangeLayout: (nextLayout) => {
      layout = nextLayout;
      session.interrupt();
      typingEngine.setLayout(nextLayout);
      void safeSendMessage({ type: "TOGGLE_LIVE_TYPING", enabled, layout: nextLayout });
      activeEl?.focus();
    },
    onScratchpadTransliterate: (raw) => transliterateViaBackground(raw, layout),
    onScratchpadInsert: async (text) => {
      // Canvas editors take no text from scripts, so there the user pastes it.
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        pill.showNotice(stringsFor(uiLang).notices["no-editor"]);
        return false;
      }
      pill.showNotice(stringsFor(uiLang).pasteCopied);
      return true;
    },
    onSelectCandidate: (index) => {
      const el = focusedEditor();
      if (el) session.pick(index, targetFor(el));
    },
  });

  const session = new TypingSession(typingEngine, (view, target) => {
    if (disposed) return;
    const el = target?.editor instanceof HTMLElement ? target.editor : null;
    pill.setPreview(
      view.rawBuffer,
      view.previewText,
      view.previewText ? getCaretViewportRect(el) : null,
      view.candidates,
      view.selectedIndex
    );
    if (el) publishEditorText(el);
  });

  /** Updates the letter counter and any open Inspect view with the editor's text. */
  function publishEditorText(el: HTMLElement): void {
    if (disposed) return;
    if (inspectPorts.size > 0) streamToInspect(getEditorFullText(el), "active-editor", true);
    if (!enabled || !showMicroCounter) return;
    if (inspectDebounceTimer !== null) window.clearTimeout(inspectDebounceTimer);
    inspectDebounceTimer = window.setTimeout(() => {
      void safeSendMessage({
        type: "ENGINE_INSPECT",
        text: getEditorFullText(el),
        source: "active-editor",
        editable: true,
      }).then((res: any) => {
        if (!disposed && res?.ok && res.snapshot) {
          pill.setMicroCounter(res.snapshot.letterCount, res.snapshot.wordCount);
        }
      });
    }, 180);
  }

  /** The supported editor an event the user caused belongs to; never the pill, never a forged event. */
  function editorOf(e: Event): HTMLElement | null {
    if (disposed || !e.isTrusted || pill.ownsEvent(e) || !(e.target instanceof Element)) return null;
    return supportedEditor(e.target);
  }

  addDocListener("selectionchange", () => {
    if (inspectPorts.size === 0) return;
    const selected = getSelectedText();
    if (selected.trim().length > 0) streamToInspect(selected, "selection", focusedEditor() !== null);
  });

  addDocListener("focusin", (e) => {
    if (disposed || !e.isTrusted || pill.ownsEvent(e)) return;
    session.interrupt();
    const target = e.target instanceof Element ? e.target : document.activeElement;
    const kind = detectEditorKind(target);
    activeEl = supportedEditor(target);
    activeEditorKind = kind;
    pill.setFocused(kind !== "none", kind);
    if (activeEl) publishEditorText(activeEl);
  });

  addDocListener("focusout", (e) => {
    if (disposed || !e.isTrusted || pill.ownsEvent(e)) return;
    session.interrupt();
    window.setTimeout(() => {
      if (disposed || pill.hasFocus()) return;
      if (detectEditorKind(document.activeElement) === "none") pill.setFocused(false, "none");
    }, 60);
  });

  // The caret or the text is about to change other than by typing.
  for (const type of ["mousedown", "paste", "cut", "drop", "compositionstart"] as const) {
    addDocListener(type, (e) => {
      if (!disposed && enabled && e.isTrusted && !pill.ownsEvent(e)) session.interrupt();
    });
  }

  addDocListener("keydown", (e) => {
    if (disposed || !e.isTrusted || e.defaultPrevented) return;
    // In-page shortcut fallback (Alt+Shift+L or Alt+Shift+T) when content script is attached
    if (e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey && (e.code === "KeyL" || e.code === "KeyT")) {
      e.preventDefault();
      void safeSendMessage({ type: "TOGGLE_LIVE_TYPING", enabled: !enabled });
      return;
    }
    // 229 marks a key that an input method is still handling.
    if (!enabled || e.isComposing || e.keyCode === 229) return;
    const el = editorOf(e);
    if (!el) return;
    activeEl = el;
    activeEditorKind = detectEditorKind(el);
    pill.setFocused(true, activeEditorKind);

    const mods = { ctrlKey: e.ctrlKey, metaKey: e.metaKey, altKey: e.altKey, shiftKey: e.shiftKey };
    if (session.handleKey(e.key, mods, targetFor(el))) {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
    }
  });

  addDocListener("input", (e) => {
    const el = editorOf(e);
    if (!el) return;
    publishEditorText(el);
    if (!enabled) return;
    if (/^(history|insertFrom|insertComposition)/.test((e as InputEvent).inputType ?? "")) session.interrupt();
    else void session.refreshPreview(targetFor(el));
  });

  api.runtime.onConnect.addListener((port: any) => {
    if (disposed || port.name !== LIVE_INSPECT_PORT) return;
    inspectPorts.add(port);
    port.onDisconnect.addListener(() => inspectPorts.delete(port));
  });

  const repairViaBackground = async (texts: string[]): Promise<string[] | null> => {
    const res = await safeSendMessage({ type: "ENGINE_REPAIR_SEGMENTS", texts });
    return res?.ok && Array.isArray(res.texts) && res.texts.length === texts.length ? res.texts : null;
  };

  function setLiveState(msg: Extract<RuntimeRequest, { type: "TAB_SET_LIVE_STATE" }>): EditorKind {
    session.interrupt();
    configured = true;
    enabled = Boolean(msg.enabled);
    layout = msg.layout ?? layout;
    uiLang = msg.uiLang ?? uiLang;
    showMicroCounter = typeof msg.showMicroCounter === "boolean" ? msg.showMicroCounter : showMicroCounter;
    typingEngine.setLayout(layout);

    const kind = pill.hasFocus() ? "none" : detectEditorKind(document.activeElement);
    if (kind !== "none") {
      activeEl = focusedEditor();
      activeEditorKind = kind;
    }
    pill.updateState({
      enabled,
      layout,
      uiLang,
      showMicroCounter,
      editorKind: activeEditorKind,
      showConfirmToast: msg.showConfirmToast,
    });
    if (kind !== "none") {
      pill.setFocused(true, kind);
      if (activeEl) publishEditorText(activeEl);
    }
    return kind;
  }

  async function handleTabMessage(msg: RuntimeRequest | { type: "PING_CONTENT" }): Promise<unknown> {
    switch (msg.type) {
      case "PING_CONTENT":
        return { ok: true, live: configured ? enabled : null };
      case "TAB_SET_LIVE_STATE":
        return { ok: true, editorKind: setLiveState(msg) };
      case "TAB_GET_CONTEXT_TEXT":
        return { ok: true, ...readContextText(msg.mode) };
      case "TAB_REPLACE_TEXT":
        session.interrupt();
        return { ok: true, ...(await replaceSelection(msg.expected, msg.text)) };
      case "TAB_REPAIR_TEXT":
        session.interrupt();
        return { ok: true, ...(await repairInEditor(repairViaBackground, msg.scope, msg.expected)) };
      case "TAB_INSERT_TEXT": {
        session.interrupt();
        const { replaced, reason } = await insertText(msg.text);
        return { ok: true, inserted: replaced, reason };
      }
      case "TAB_SHOW_NOTICE":
        pill.showNotice(msg.text);
        return { ok: true };
      default:
        return undefined;
    }
  }

  api.runtime.onMessage.addListener((msg: any, _sender: any, sendResponse: (res: unknown) => void) => {
    if (disposed || typeof msg?.type !== "string" || !/^(TAB_|PING_CONTENT$)/.test(msg.type)) return false;
    handleTabMessage(msg).then(sendResponse, (err) => {
      sendResponse({ ok: false, replaced: false, inserted: false, error: String(err) });
    });
    return true;
  });
}
