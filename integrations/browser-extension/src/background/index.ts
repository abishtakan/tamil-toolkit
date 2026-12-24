import {
  BROWSER_TARGET,
  getBrowserApi,
  isRestrictedUrl,
  openSidePanelForTab,
  setLiveBadge,
} from "../shared/browser-api.js";
import { stringsFor } from "../shared/i18n.js";
import type { EditResult, NoticeId, RuntimeRequest, TypingLayout } from "../shared/messages.js";
import {
  getPreferences,
  getSiteRules,
  originPatternFromUrl,
  reconcileSiteRulesWithPermissions,
  setSelectionHandoff,
  updatePreferences,
  upsertSiteRule,
} from "../shared/storage.js";
import { inspectText } from "../engine/inspect.js";
import {
  convertLegacyToUnicode,
  convertNumberToWords,
  getCivilDateAndHolidays,
  initTamilEngine,
  repairTamil,
  sortLines,
  transliterateSuggestToTamil,
  transliterateToTamil,
} from "../engine/tamil-engine.js";
import {
  applyFontFixToTab,
  revokeOriginPermissions,
  setSiteFontFix,
  siteScriptId,
  syncDynamicSiteScripts,
} from "./font-fixer.js";

const api = getBrowserApi();

const MENU_COPY_REPAIRED = "tt-copy-repaired";
const MENU_REPAIR_REPLACE = "tt-repair-replace";
const MENU_CONVERT_SELECTION = "tt-convert-selection";
const MENU_INSPECT_SELECTION = "tt-inspect-selection";
const MENU_OPEN_PANEL = "tt-open-panel";

async function ensureContentScriptInjected(tabId: number, frameId = 0): Promise<boolean> {
  try {
    await api.tabs.sendMessage(tabId, { type: "PING_CONTENT" }, { frameId });
    return true;
  } catch {
    try {
      await api.scripting.executeScript({
        target: { tabId, frameIds: [frameId] },
        files: ["content.js"],
      });
      return true;
    } catch {
      return false;
    }
  }
}

/** Sends a message to exactly one frame, adding the content script first if needed. */
async function askFrame(tabId: unknown, frameId: number, msg: RuntimeRequest): Promise<any> {
  const unreachable = { ok: false, replaced: false, inserted: false, reason: "unreachable" satisfies NoticeId };
  if (typeof tabId !== "number" || !(await ensureContentScriptInjected(tabId, frameId))) return unreachable;
  return api.tabs.sendMessage(tabId, msg, { frameId }).catch(() => unreachable);
}

/**
 * Whether live typing is on, answered by the page itself so it stays right when this worker
 * restarts or the tab navigates. Null means the current document was never switched on or off.
 */
async function readLiveState(tabId: number): Promise<boolean | null> {
  try {
    const res = await api.tabs.sendMessage(tabId, { type: "PING_CONTENT" }, { frameId: 0 });
    return typeof res?.live === "boolean" ? res.live : null;
  } catch {
    return null;
  }
}

/** Tells the user, on the page or failing that on the toolbar button, why nothing changed. */
async function showNotice(tabId: number, notice: NoticeId): Promise<void> {
  const { uiLang } = await getPreferences();
  const text = stringsFor(uiLang).notices[notice];
  const shown = await askFrame(tabId, 0, { type: "TAB_SHOW_NOTICE", text });
  if (shown?.ok) return;
  await api.action.setTitle({ tabId, title: text });
  await api.action.setBadgeText({ tabId, text: "!" });
}

async function copyTextSilently(text: string): Promise<boolean> {
  if (BROWSER_TARGET === "firefox" && typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  if (api?.offscreen?.createDocument) {
    try {
      const hasDoc = api.offscreen.hasDocument ? await api.offscreen.hasDocument() : false;
      if (!hasDoc) {
        await api.offscreen.createDocument({
          url: "offscreen.html",
          reasons: ["CLIPBOARD"],
          justification: "Silent plain-text copy of repaired Tamil text on right-click.",
        });
      }
      const res = await api.runtime.sendMessage({ type: "OFFSCREEN_COPY_TEXT", text });
      return Boolean(res?.ok);
    } catch {
      return false;
    }
  }
  return false;
}

async function setTabLiveState(
  tabId: number,
  enabled: boolean,
  options: { layout?: TypingLayout; showConfirmToast?: boolean } = {}
): Promise<boolean> {
  const prefs = options.layout
    ? await updatePreferences({ layout: options.layout })
    : await getPreferences();
  const res = await askFrame(tabId, 0, {
    type: "TAB_SET_LIVE_STATE",
    enabled,
    layout: prefs.layout,
    uiLang: prefs.uiLang,
    showMicroCounter: prefs.showMicroCounter,
    showConfirmToast: options.showConfirmToast ?? true,
  });
  if (!res?.ok) return false;
  await setLiveBadge(tabId, enabled);
  return true;
}

async function toggleActiveTabLiveTyping(tab?: { id?: number; url?: string; windowId?: number }): Promise<void> {
  let targetTab = tab;
  if (!targetTab?.id) {
    const [active] = (await api.tabs.query({ active: true, currentWindow: true })) ?? [];
    targetTab = active;
  }
  if (!targetTab?.id) return;

  if (isRestrictedUrl(targetTab.url)) {
    await openSidePanelForTab(targetTab.id, targetTab.windowId);
    return;
  }

  const next = !(await readLiveState(targetTab.id));
  if (!(await setTabLiveState(targetTab.id, next, { showConfirmToast: true }))) {
    await showNotice(targetTab.id, "unreachable");
  }
}

function registerContextMenus(): void {
  if (!api?.contextMenus) return;
  api.contextMenus.removeAll(() => {
    api.contextMenus.create({
      id: MENU_COPY_REPAIRED,
      title: "Copy repaired Tamil / \u0B9A\u0BC0\u0BB0\u0BAE\u0BC8\u0BA4\u0BCD\u0BA4 \u0BA4\u0BAE\u0BBF\u0BB4\u0BC8 \u0BA8\u0B95\u0BB2\u0BC6\u0B9F\u0BC1",
      contexts: ["selection"],
    });
    api.contextMenus.create({
      id: MENU_REPAIR_REPLACE,
      title: "Repair & replace in place / \u0B89\u0B9F\u0BA9\u0BC7 \u0B9A\u0BC0\u0BB0\u0BAE\u0BC8\u0BA4\u0BCD\u0BA4\u0BC1 \u0BAE\u0BBE\u0BB1\u0BCD\u0BB1\u0BC1",
      contexts: ["editable"],
    });
    api.contextMenus.create({
      id: MENU_CONVERT_SELECTION,
      title: "Convert to Tamil\u2026 / \u0BA4\u0BAE\u0BBF\u0BB4\u0BBE\u0B95 \u0BAE\u0BBE\u0BB1\u0BCD\u0BB1\u0BC1\u2026",
      contexts: ["selection"],
    });
    api.contextMenus.create({
      id: MENU_INSPECT_SELECTION,
      title: "Inspect Tamil text / \u0BA4\u0BAE\u0BBF\u0BB4\u0BCD \u0B89\u0BB0\u0BC8 \u0B86\u0BAF\u0BCD\u0BB5\u0BC1",
      contexts: ["selection"],
    });
    api.contextMenus.create({
      id: MENU_OPEN_PANEL,
      title: "Open Tamil Toolkit panel / \u0BA4\u0BAE\u0BBF\u0BB4\u0BCD \u0B95\u0BB0\u0BC1\u0BB5\u0BBF\u0BAA\u0BCD \u0BAA\u0B95\u0BCD\u0B95\u0BAE\u0BCD",
      contexts: ["action", "page"],
    });
  });
}

if (api?.runtime?.onInstalled) {
  api.runtime.onInstalled.addListener(() => {
    registerContextMenus();
    void reconcileSiteRulesWithPermissions().then(syncDynamicSiteScripts);
  });
}

if (api?.runtime?.onStartup) {
  api.runtime.onStartup.addListener(() => {
    void reconcileSiteRulesWithPermissions().then(syncDynamicSiteScripts);
  });
}

if (api?.action?.onClicked) {
  api.action.onClicked.addListener((tab: { id?: number; url?: string; windowId?: number }) => {
    if (isRestrictedUrl(tab?.url)) {
      // Synchronous call for Firefox user-gesture compliance
      void openSidePanelForTab(tab?.id, tab?.windowId);
      return;
    }
    void toggleActiveTabLiveTyping(tab);
  });
}

if (api?.commands?.onCommand) {
  api.commands.onCommand.addListener((command: string) => {
    if (command === "toggle-live-typing") {
      void toggleActiveTabLiveTyping();
    }
  });
}

if (api?.contextMenus?.onClicked) {
  api.contextMenus.onClicked.addListener((info: any, tab: any) => {
    const selectedText = typeof info.selectionText === "string" ? info.selectionText : "";

    if (info.menuItemId === MENU_OPEN_PANEL) {
      void openSidePanelForTab(tab?.id, tab?.windowId);
      return;
    }

    if (info.menuItemId === MENU_CONVERT_SELECTION || info.menuItemId === MENU_INSPECT_SELECTION) {
      // Call openSidePanelForTab synchronously inside the gesture handler (Firefox requirement)
      void openSidePanelForTab(tab?.id, tab?.windowId);
      const action = info.menuItemId === MENU_CONVERT_SELECTION ? "convert" : "inspect";
      void (async () => {
        const tabId = typeof tab?.id === "number" ? tab.id : -1;
        const frameId = info.frameId ?? 0;
        // The page's own reading keeps line breaks and is what a later replacement is checked against.
        const onPage = await askFrame(tabId, frameId, { type: "TAB_GET_CONTEXT_TEXT", mode: "auto" });
        const read = onPage?.ok && onPage.source === "selection";
        await setSelectionHandoff({
          requestId: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
          tabId,
          frameId,
          action,
          text: read ? onPage.text : selectedText,
          editable: Boolean(read && onPage.editable),
          createdAt: Date.now(),
        });
      })();
      return;
    }

    if (info.menuItemId === MENU_REPAIR_REPLACE && typeof tab?.id === "number") {
      void (async () => {
        const result: EditResult = await askFrame(tab.id, info.frameId ?? 0, {
          type: "TAB_REPAIR_TEXT",
          scope: selectedText ? "selection" : "active-editor",
        });
        if (!result.replaced) await showNotice(tab.id, result.reason ?? "unreachable");
      })();
      return;
    }

    if (info.menuItemId === MENU_COPY_REPAIRED && selectedText) {
      void (async () => {
        await initTamilEngine();
        const repaired = repairTamil(selectedText).text;
        await copyTextSilently(repaired);
      })();
    }
  });
}

if (api?.tabs?.onUpdated) {
  api.tabs.onUpdated.addListener((tabId: number, changeInfo: { status?: string }, tab: { url?: string }) => {
    if (changeInfo.status !== "complete" || !tab?.url) return;
    const originPattern = originPatternFromUrl(tab.url);
    if (!originPattern) return;
    void (async () => {
      const rules = await getSiteRules();
      const rule = rules[originPattern];
      if (!rule) return;
      if (rule.improveTamilFonts) {
        await applyFontFixToTab(tabId);
      }
      if (rule.alwaysOnLiveTyping) {
        // A page that already has a state only navigated within itself: keep the user's choice.
        const live = await readLiveState(tabId);
        if (live === null) await setTabLiveState(tabId, true, { showConfirmToast: false });
        else await setLiveBadge(tabId, live);
      }
    })();
  });
}

/** Everything else is for the extension's own pages, so a compromised web page cannot ask for it. */
const CONTENT_SCRIPT_TYPES = new Set<string>([
  "ENGINE_TRANSLITERATE",
  "ENGINE_INSPECT",
  "ENGINE_REPAIR_SEGMENTS",
  "TOGGLE_LIVE_TYPING",
]);

function isExtensionPage(sender: any): boolean {
  return typeof sender?.url === "string" && sender.url.startsWith(api.runtime.getURL(""));
}

async function handleMessage(msg: RuntimeRequest, sender: any): Promise<unknown> {
  switch (msg.type) {
    case "ENGINE_TRANSLITERATE": {
      await initTamilEngine();
      const output = transliterateToTamil(msg.text, msg.scheme);
      const candidates = transliterateSuggestToTamil(msg.text, msg.scheme, 5);
      return { ok: true, output, candidates };
    }
    case "ENGINE_INSPECT": {
      await initTamilEngine();
      return { ok: true, snapshot: inspectText(msg.text, msg.source, msg.editable) };
    }
    case "ENGINE_REPAIR": {
      await initTamilEngine();
      const res = repairTamil(msg.text);
      return { ok: true, text: res.text, diagnostics: res.diagnostics };
    }
    case "ENGINE_REPAIR_SEGMENTS": {
      await initTamilEngine();
      return { ok: true, texts: msg.texts.map((text) => repairTamil(text).text) };
    }
    case "ENGINE_DETECT_AND_CONVERT": {
      await initTamilEngine();
      const res = convertLegacyToUnicode(msg.text, msg.encoding);
      return { ok: true, ...res };
    }
    case "ENGINE_SORT_LINES": {
      await initTamilEngine();
      return { ok: true, text: sortLines(msg.text, msg.profile) };
    }
    case "ENGINE_NUMERAL_WORDS": {
      await initTamilEngine();
      const res = convertNumberToWords(msg.amount, msg.locale, msg.currency);
      return { ok: true, ...res };
    }
    case "ENGINE_DATE_AND_HOLIDAYS": {
      await initTamilEngine();
      const res = getCivilDateAndHolidays(msg.year, msg.month, msg.day, msg.jurisdiction);
      return { ok: true, ...res };
    }
    case "OPEN_SIDE_PANEL": {
      const tabId = sender?.tab?.id;
      const windowId = sender?.tab?.windowId;
      if (msg.handoff) {
        await setSelectionHandoff(msg.handoff);
      } else if (msg.tab) {
        await updatePreferences({ lastTab: msg.tab });
      }
      await openSidePanelForTab(tabId, windowId);
      return { ok: true };
    }
    case "TOGGLE_LIVE_TYPING": {
      // A content script may only switch its own tab.
      const tabId = isExtensionPage(sender) ? msg.tabId : sender?.tab?.id;
      if (typeof tabId !== "number") {
        return { ok: false, error: "No active tab found." };
      }
      const nextEnabled = typeof msg.enabled === "boolean" ? msg.enabled : !(await readLiveState(tabId));
      const done = await setTabLiveState(tabId, nextEnabled, {
        layout: msg.layout,
        showConfirmToast: false,
      });
      const { layout } = await getPreferences();
      return done
        ? { ok: true, enabled: nextEnabled, layout }
        : { ok: false, enabled: false, layout, reason: "unreachable" };
    }
    case "GET_TAB_LIVE_STATE": {
      const { layout } = await getPreferences();
      return {
        ok: true,
        enabled: typeof msg.tabId === "number" && (await readLiveState(msg.tabId)) === true,
        layout,
      };
    }
    case "SET_SITE_ALWAYS_ON": {
      if (msg.enabled) {
        const hasPerm = api?.permissions?.contains
          ? await api.permissions.contains({ origins: [msg.originPattern] })
          : true;
        if (!hasPerm) return { ok: false, error: "Site permission not granted." };
        await upsertSiteRule(msg.originPattern, { alwaysOnLiveTyping: true });
        await syncDynamicSiteScripts();
        return { ok: true, enabled: true };
      }
      const remaining = await upsertSiteRule(msg.originPattern, { alwaysOnLiveTyping: false });
      try {
        await api.scripting.unregisterContentScripts({ ids: [siteScriptId(msg.originPattern)] });
      } catch {
        // Ignore if not registered
      }
      if (!remaining && api?.permissions?.remove) {
        try {
          await api.permissions.remove({ origins: [msg.originPattern] });
        } catch {
          // Ignore
        }
      }
      return { ok: true, enabled: false };
    }
    case "SET_SITE_FONT_FIX": {
      const ok = await setSiteFontFix(msg.originPattern, msg.enabled, msg.tabId);
      return { ok, enabled: msg.enabled && ok };
    }
    case "REVOKE_SITE_PERMISSIONS": {
      await revokeOriginPermissions(msg.originPattern);
      return { ok: true };
    }
    case "PANEL_GET_TAB_CONTEXT_TEXT": {
      const tab = await api.tabs.get(msg.tabId).catch(() => undefined);
      if (isRestrictedUrl(tab?.url)) {
        return { ok: false, restricted: true, error: "Cannot inspect browser-restricted pages." };
      }
      return askFrame(msg.tabId, 0, { type: "TAB_GET_CONTEXT_TEXT", mode: msg.mode });
    }
    case "PANEL_REPLACE_TAB_TEXT":
      return askFrame(msg.tabId, msg.frameId ?? 0, {
        type: "TAB_REPLACE_TEXT",
        expected: msg.expected,
        text: msg.text,
      });
    case "PANEL_REPAIR_TAB_TEXT":
      return askFrame(msg.tabId, msg.frameId ?? 0, {
        type: "TAB_REPAIR_TEXT",
        expected: msg.expected,
        scope: msg.scope,
      });
    case "PANEL_INSERT_TAB_TEXT":
      return askFrame(msg.tabId, 0, { type: "TAB_INSERT_TEXT", text: msg.text });
    default:
      return undefined;
  }
}

const HANDLED_BACKGROUND_TYPES = new Set<string>([
  "ENGINE_TRANSLITERATE",
  "ENGINE_INSPECT",
  "ENGINE_REPAIR",
  "ENGINE_REPAIR_SEGMENTS",
  "ENGINE_DETECT_AND_CONVERT",
  "ENGINE_SORT_LINES",
  "ENGINE_NUMERAL_WORDS",
  "ENGINE_DATE_AND_HOLIDAYS",
  "OPEN_SIDE_PANEL",
  "TOGGLE_LIVE_TYPING",
  "GET_TAB_LIVE_STATE",
  "SET_SITE_ALWAYS_ON",
  "SET_SITE_FONT_FIX",
  "REVOKE_SITE_PERMISSIONS",
  "PANEL_GET_TAB_CONTEXT_TEXT",
  "PANEL_REPLACE_TAB_TEXT",
  "PANEL_REPAIR_TAB_TEXT",
  "PANEL_INSERT_TAB_TEXT",
]);

if (api?.runtime?.onMessage) {
  api.runtime.onMessage.addListener((msg: RuntimeRequest, sender: any, sendResponse: (res: unknown) => void) => {
    if (!msg || typeof msg.type !== "string" || !HANDLED_BACKGROUND_TYPES.has(msg.type)) {
      return false;
    }
    if (sender?.id !== api.runtime.id || (!CONTENT_SCRIPT_TYPES.has(msg.type) && !isExtensionPage(sender))) {
      sendResponse({ ok: false, error: "Not allowed from this sender." });
      return false;
    }
    void handleMessage(msg, sender)
      .then((res) => {
        sendResponse(res ?? { ok: false, error: "Empty response." });
      })
      .catch((err) => {
        sendResponse({ ok: false, error: err instanceof Error ? err.message : String(err) });
      });
    return true;
  });
}
