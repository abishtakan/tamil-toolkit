import { getBrowserApi } from "../../shared/browser-api.js";
import type { UiStrings } from "../../shared/i18n.js";
import {
  LIVE_INSPECT_PORT,
  type InspectionSnapshot,
  type InspectionSource,
  type LiveInspectUpdate,
  type NoticeId,
  type SelectionHandoffPayload,
} from "../../shared/messages.js";

export interface InspectTabContext {
  strings: () => UiStrings;
  getActiveTabId: () => Promise<number | undefined>;
  notify: (notice?: NoticeId) => void;
}

export function mountInspectTab(container: HTMLElement, ctx: InspectTabContext): {
  refresh: () => Promise<void>;
  loadHandoff: (handoff: SelectionHandoffPayload) => Promise<void>;
  followActiveTab: () => Promise<void>;
  afterNavigation: (tabId: number) => Promise<void>;
  stopFollowing: () => void;
  rerenderLabels: () => void;
} {
  const api = getBrowserApi();
  let currentText = "";
  let currentSource: InspectionSource = "manual";
  let currentEditable = false;
  /** Where the text on show came from. Repairs go back there or nowhere. */
  let origin: { tabId: number; frameId: number } | null = null;
  let livePort: { disconnect(): void } | null = null;
  let followedTab: number | null = null;

  function renderShell(): void {
    const s = ctx.strings();
    container.innerHTML = `
      <div class="stat-grid">
        <div class="stat-card">
          <div class="stat-val" id="ins-letters">0</div>
          <div class="stat-lbl">${s.tamilLetters}</div>
        </div>
        <div class="stat-card">
          <div class="stat-val" id="ins-words">0</div>
          <div class="stat-lbl">${s.words}</div>
        </div>
        <div class="stat-card">
          <div class="stat-val" id="ins-utf16">0</div>
          <div class="stat-lbl">${s.utf16Units}</div>
        </div>
      </div>

      <div class="card">
        <div class="row">
          <strong>${s.letterBreakdown}</strong>
          <span class="muted" id="ins-readtime">0s</span>
        </div>
        <div class="bar-track">
          <div class="seg-uyir" id="bar-uyir" style="width:0%"></div>
          <div class="seg-mei" id="bar-mei" style="width:0%"></div>
          <div class="seg-uyirmei" id="bar-uyirmei" style="width:0%"></div>
          <div class="seg-aytham" id="bar-aytham" style="width:0%"></div>
          <div class="seg-grantha" id="bar-grantha" style="width:0%"></div>
        </div>
        <div class="legend">
          <span class="legend-item"><i class="swatch seg-uyir"></i>${s.uyir} <b id="c-uyir">0</b></span>
          <span class="legend-item"><i class="swatch seg-mei"></i>${s.mei} <b id="c-mei">0</b></span>
          <span class="legend-item"><i class="swatch seg-uyirmei"></i>${s.uyirmei} <b id="c-uyirmei">0</b></span>
          <span class="legend-item"><i class="swatch seg-aytham"></i>${s.aytham} <b id="c-aytham">0</b></span>
          <span class="legend-item"><i class="swatch seg-grantha"></i>${s.grantha} <b id="c-grantha">0</b></span>
        </div>
      </div>

      <div class="card row">
        <div>
          <div id="ins-health-title" class="ok-text">${s.healthClean}</div>
          <div id="ins-health-detail" class="muted">${s.healthCleanDetail}</div>
        </div>
        <button class="btn primary sm" id="ins-repair-btn" type="button" style="display:none">${s.repairInPlace}</button>
      </div>

      <div class="card stack">
        <div class="row">
          <button class="btn sm" id="ins-refresh-btn" type="button">${s.refreshInspect}</button>
          <button class="btn sm" id="ins-page-btn" type="button">${s.inspectVisiblePage}</button>
        </div>
        <textarea id="ins-manual" rows="4" placeholder="${s.inspectPlaceholder}"></textarea>
      </div>
    `;

    const manualTa = container.querySelector("#ins-manual") as HTMLTextAreaElement;
    manualTa.value = currentText;
    manualTa.addEventListener("input", () => {
      currentText = manualTa.value;
      currentSource = "manual";
      currentEditable = false;
      origin = null;
      void runInspect(currentText, "manual", false);
    });

    container.querySelector("#ins-refresh-btn")?.addEventListener("click", () => {
      void pullFromActiveTab("auto");
    });
    container.querySelector("#ins-page-btn")?.addEventListener("click", () => {
      void pullFromActiveTab("visible-page");
    });
    container.querySelector("#ins-repair-btn")?.addEventListener("click", () => {
      void repairInPlace();
    });
  }

  function paintSnapshot(snap: InspectionSnapshot): void {
    const s = ctx.strings();
    const set = (id: string, val: string | number) => {
      const el = container.querySelector(`#${id}`);
      if (el) el.textContent = String(val);
    };
    set("ins-letters", snap.letterCount);
    set("ins-words", snap.wordCount);
    set("ins-utf16", snap.utf16Length);
    set("ins-readtime", snap.readingSeconds > 0 ? `~${snap.readingSeconds}s` : "0s");

    const { uyir, mei, uyirmei, aytham, grantha } = snap.breakdown;
    set("c-uyir", uyir);
    set("c-mei", mei);
    set("c-uyirmei", uyirmei);
    set("c-aytham", aytham);
    set("c-grantha", grantha);

    const denom = Math.max(1, snap.letterCount);
    const setW = (id: string, n: number) => {
      const el = container.querySelector(`#${id}`) as HTMLElement | null;
      if (el) el.style.width = `${(n / denom) * 100}%`;
    };
    setW("bar-uyir", uyir);
    setW("bar-mei", mei);
    setW("bar-uyirmei", uyirmei);
    setW("bar-aytham", aytham);
    setW("bar-grantha", grantha);

    const titleEl = container.querySelector("#ins-health-title") as HTMLElement | null;
    const detailEl = container.querySelector("#ins-health-detail") as HTMLElement | null;
    const repairBtn = container.querySelector("#ins-repair-btn") as HTMLButtonElement | null;

    if (snap.health.totalIssues > 0) {
      if (titleEl) {
        titleEl.className = "warn-text";
        titleEl.textContent = s.healthIssuesFound(snap.health.totalIssues);
      }
      if (detailEl) {
        const parts: string[] = [];
        if (snap.health.visualKombus > 0) parts.push(s.healthVisualKombu(snap.health.visualKombus));
        if (snap.health.duplicatePullis > 0) parts.push(s.healthDuplicatePulli(snap.health.duplicatePullis));
        if (!snap.health.isNfc) parts.push(s.healthNonNfc);
        if (snap.health.detectedLegacyEncoding) parts.push(s.healthLegacyDetected(snap.health.detectedLegacyEncoding));
        detailEl.textContent = parts.join(" \u00B7 ");
      }
      if (repairBtn) {
        repairBtn.style.display =
          (snap.editable || currentSource === "manual") && !snap.health.detectedLegacyEncoding
            ? "inline-block"
            : "none";
      }
    } else {
      if (titleEl) {
        titleEl.className = "ok-text";
        titleEl.textContent = s.healthClean;
      }
      if (detailEl) {
        detailEl.textContent =
          snap.health.zeroWidthCount > 0
            ? `${s.healthCleanDetail} (${s.healthJoinersPreserved(snap.health.zeroWidthCount)})`
            : s.healthCleanDetail;
      }
      if (repairBtn) repairBtn.style.display = "none";
    }
  }

  async function runInspect(text: string, source: InspectionSource, editable: boolean): Promise<void> {
    const res = await api.runtime.sendMessage({
      type: "ENGINE_INSPECT",
      text,
      source,
      editable,
    });
    if (res?.ok && res.snapshot) {
      paintSnapshot(res.snapshot);
    }
  }

  async function showText(
    text: string,
    source: InspectionSource,
    editable: boolean,
    from: { tabId: number; frameId: number } | null
  ): Promise<void> {
    currentText = text;
    currentSource = source;
    currentEditable = editable;
    origin = from;
    const manualTa = container.querySelector("#ins-manual") as HTMLTextAreaElement | null;
    if (manualTa) manualTa.value = text;
    await runInspect(text, source, editable);
  }

  async function pullFromActiveTab(mode: "auto" | "visible-page"): Promise<void> {
    const tabId = await ctx.getActiveTabId();
    if (typeof tabId !== "number") return;
    ctx.notify();
    const res = await api.runtime
      .sendMessage({ type: "PANEL_GET_TAB_CONTEXT_TEXT", tabId, mode })
      .catch(() => undefined);
    if (!res?.ok || typeof res.text !== "string") return; // Restricted page: the box still works by hand
    await showText(res.text, res.source ?? "manual", Boolean(res.editable), { tabId, frameId: 0 });
    follow(tabId);
  }

  /** The page sends what is typed or selected for as long as this port is open. */
  function follow(tabId: number): void {
    stopFollowing();
    const port = api.tabs.connect(tabId, { name: LIVE_INSPECT_PORT, frameId: 0 });
    livePort = port;
    followedTab = tabId;
    port.onDisconnect.addListener(() => {
      void api.runtime.lastError; // Read so that a page without the script is not reported as an error
      if (livePort === port) livePort = null;
    });
    port.onMessage.addListener((update: LiveInspectUpdate) => {
      if (livePort !== port || document.activeElement === container.querySelector("#ins-manual")) return;
      void showText(update.text, update.source, update.editable, { tabId, frameId: 0 });
    });
  }

  function stopFollowing(): void {
    livePort?.disconnect();
    livePort = null;
    followedTab = null;
  }

  async function repairInPlace(): Promise<void> {
    if (currentSource === "manual" || !currentEditable || !origin) {
      const res = await api.runtime.sendMessage({ type: "ENGINE_REPAIR", text: currentText });
      if (res?.ok) await showText(res.text, currentSource, currentEditable, origin);
      return;
    }
    if ((await ctx.getActiveTabId()) !== origin.tabId) {
      ctx.notify("other-tab");
      return;
    }
    const res = await api.runtime.sendMessage({
      type: "PANEL_REPAIR_TAB_TEXT",
      tabId: origin.tabId,
      frameId: origin.frameId,
      expected: currentText,
      scope: currentSource === "selection" ? "selection" : "active-editor",
    });
    if (res?.replaced) await pullFromActiveTab("auto");
    else ctx.notify(res?.reason ?? "unreachable");
  }

  async function followActiveTab(): Promise<void> {
    stopFollowing();
    // Text the user typed or pasted here stays; text from the previous page does not.
    if (currentSource === "manual" && currentText) return;
    await showText("", "manual", false, null);
    await pullFromActiveTab("auto");
  }

  renderShell();

  return {
    refresh: () => pullFromActiveTab("auto"),
    followActiveTab,
    /** A new document ends the connection to the old one. Navigation inside a page does not. */
    async afterNavigation(tabId: number) {
      if (followedTab === tabId && !livePort) await followActiveTab();
    },
    async loadHandoff(handoff: SelectionHandoffPayload) {
      await showText(handoff.text, "selection", handoff.editable, {
        tabId: handoff.tabId,
        frameId: handoff.frameId,
      });
    },
    stopFollowing,
    rerenderLabels() {
      renderShell();
      void runInspect(currentText, currentSource, currentEditable);
    },
  };
}
