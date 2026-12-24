import { getBrowserApi } from "../../shared/browser-api.js";
import type { UiStrings } from "../../shared/i18n.js";
import type {
  LegacyEncoding,
  NoticeId,
  SelectionHandoffPayload,
  SortProfile,
} from "../../shared/messages.js";
import { getPreferences, updatePreferences } from "../../shared/storage.js";

export interface FixTabContext {
  strings: () => UiStrings;
  getActiveTabId: () => Promise<number | undefined>;
  notify: (notice?: NoticeId) => void;
}

type FixMode = "convert" | "repair" | "sort";

export function mountFixTab(container: HTMLElement, ctx: FixTabContext): {
  loadHandoff: (handoff: SelectionHandoffPayload) => Promise<void>;
  rerenderLabels: () => void;
} {
  const api = getBrowserApi();
  let mode: FixMode = "convert";
  let encoding: LegacyEncoding = "auto";
  let sortProfile: SortProfile = "agara-v1";
  let inputText = "";
  let outputText = "";
  let ambiguous = false;
  /** The page selection the text came from. Replacing is only offered, and only done, there. */
  let origin: SelectionHandoffPayload | null = null;
  let latestRequest = 0;

  function render(): void {
    const s = ctx.strings();
    container.innerHTML = `
      <div class="segmented">
        <button class="seg-btn ${mode === "convert" ? "active" : ""}" data-mode="convert" type="button">${s.modeConvert}</button>
        <button class="seg-btn ${mode === "repair" ? "active" : ""}" data-mode="repair" type="button">${s.modeRepair}</button>
        <button class="seg-btn ${mode === "sort" ? "active" : ""}" data-mode="sort" type="button">${s.modeSort}</button>
      </div>

      ${
        mode === "convert"
          ? `<select id="fix-encoding">
              <option value="auto">${s.encodingAuto}</option>
              <option value="bamini">Bamini</option>
              <option value="tscii">TSCII</option>
              <option value="tab">TAB</option>
              <option value="tam">TAM</option>
              <option value="anjal">Anjal</option>
              <option value="vanavil">Vanavil</option>
              <option value="lt_tm">LT-TM</option>
            </select>`
          : ""
      }

      ${
        mode === "sort"
          ? `<select id="fix-sort-profile">
              <option value="agara-v1">${s.sortAgara}</option>
              <option value="uyirmei-first-v1">${s.sortUyirmei}</option>
            </select>`
          : ""
      }

      <textarea id="fix-input" rows="4" placeholder="${s.fixPlaceholder}"></textarea>

      <div class="warn-text" id="fix-ambiguous" style="font-size:12px" hidden>${s.ambiguousPrompt}</div>

      <div class="output-box" id="fix-output"></div>

      <div class="row">
        ${
          origin?.editable
            ? `<button class="btn primary sm" id="fix-replace-btn" type="button">${s.replaceInPage}</button>`
            : "<span></span>"
        }
        <button class="btn sm ${origin?.editable ? "" : "primary"}" id="fix-copy-btn" type="button">${s.copy}</button>
      </div>
    `;

    container.querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        mode = (btn as HTMLElement).dataset.mode as FixMode;
        ambiguous = false;
        render();
        void recompute();
      });
    });

    const encSel = container.querySelector("#fix-encoding") as HTMLSelectElement | null;
    if (encSel) {
      encSel.value = encoding;
      encSel.addEventListener("change", () => {
        encoding = encSel.value as LegacyEncoding;
        void recompute();
      });
    }

    const sortSel = container.querySelector("#fix-sort-profile") as HTMLSelectElement | null;
    if (sortSel) {
      sortSel.value = sortProfile;
      sortSel.addEventListener("change", async () => {
        sortProfile = sortSel.value as SortProfile;
        await updatePreferences({ sortProfile });
        void recompute();
      });
    }

    const inputEl = container.querySelector("#fix-input") as HTMLTextAreaElement;
    inputEl.value = inputText;
    inputEl.addEventListener("input", () => {
      inputText = inputEl.value;
      void recompute();
    });

    paintResult();

    container.querySelector("#fix-copy-btn")?.addEventListener("click", async (e) => {
      if (!outputText || ambiguous) return;
      await navigator.clipboard.writeText(outputText);
      const btn = e.target as HTMLButtonElement;
      btn.textContent = s.copied;
      window.setTimeout(() => {
        btn.textContent = s.copy;
      }, 1400);
    });

    container.querySelector("#fix-replace-btn")?.addEventListener("click", async () => {
      if (!outputText || ambiguous || !origin) return;
      if ((await ctx.getActiveTabId()) !== origin.tabId) {
        ctx.notify("other-tab");
        return;
      }
      const res = await api.runtime.sendMessage({
        type: "PANEL_REPLACE_TAB_TEXT",
        tabId: origin.tabId,
        frameId: origin.frameId,
        expected: origin.text,
        text: outputText,
      });
      ctx.notify(res?.replaced ? undefined : (res?.reason ?? "unreachable"));
    });
  }

  /** Shows the result without rebuilding the form, so the input keeps its focus and caret. */
  function paintResult(): void {
    const outputEl = container.querySelector("#fix-output");
    if (outputEl) outputEl.textContent = outputText;
    const ambiguousEl = container.querySelector("#fix-ambiguous") as HTMLElement | null;
    if (ambiguousEl) ambiguousEl.hidden = !ambiguous;
    for (const id of ["#fix-replace-btn", "#fix-copy-btn"]) {
      const btn = container.querySelector(id) as HTMLButtonElement | null;
      if (btn) btn.disabled = ambiguous;
    }
  }

  async function recompute(): Promise<void> {
    const request = ++latestRequest;
    ctx.notify();
    if (!inputText) {
      outputText = "";
      ambiguous = false;
      paintResult();
      return;
    }
    const res = await api.runtime.sendMessage(
      mode === "convert"
        ? { type: "ENGINE_DETECT_AND_CONVERT", text: inputText, encoding }
        : mode === "repair"
          ? { type: "ENGINE_REPAIR", text: inputText, stripJoiners: false }
          : { type: "ENGINE_SORT_LINES", text: inputText, profile: sortProfile }
    );
    if (request !== latestRequest) return;
    ambiguous = Boolean(res?.ok && res.ambiguous);
    outputText = res?.ok && !ambiguous ? res.text : "";
    if (!res?.ok) ctx.notify(mode === "convert" ? "wrong-encoding" : "unreachable");
    paintResult();
  }

  void getPreferences().then((p) => {
    sortProfile = p.sortProfile;
    render();
  });

  return {
    async loadHandoff(handoff: SelectionHandoffPayload) {
      mode = "convert";
      encoding = "auto";
      inputText = handoff.text;
      origin = handoff;
      render();
      await recompute();
    },
    rerenderLabels: render,
  };
}
