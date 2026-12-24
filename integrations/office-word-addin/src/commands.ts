import { setLiveTypingSuspended, toggleLiveTyping } from "./lib/live-typing.js";
import {
  buildTamilDateStamp,
  initTamilEngine,
  numberToTamilWords,
} from "./lib/tamil-engine.js";
import {
  describeResult,
  insertAtCursor,
  readTargetText,
  runHyphenation,
  runLegacyToUnicode,
  runRemoveHyphens,
  runRepairTamil,
  runSortSelectionParagraphs,
} from "./lib/word-adapter.js";

export type RibbonStatusSink = (message: string, kind: "info" | "success" | "error") => void;

let registered = false;

export function registerRibbonCommands(onStatus?: RibbonStatusSink): void {
  if (registered) return;
  if (typeof Office === "undefined" || !Office.actions?.associate) return;
  registered = true;

  const notify: RibbonStatusSink = (msg, kind) => {
    if (onStatus) {
      onStatus(msg, kind);
    } else if (kind === "error") {
      console.error("[Tamil Toolkit Ribbon]", msg);
    }
    // A ribbon click has no visible status of its own, so open the pane for errors.
    if (kind === "error") void Office.addin?.showAsTaskpane?.();
  };

  const report = (message: string, summary: { rangesFailed: number }): void => {
    const result = describeResult(message, summary);
    notify(result.message, result.kind);
  };

  async function withEngine(
    event: Office.AddinCommands.Event,
    fn: () => Promise<void>
  ): Promise<void> {
    setLiveTypingSuspended(true);
    try {
      await initTamilEngine();
      await fn();
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      notify(`Ribbon error: ${msg}`, "error");
    } finally {
      setLiveTypingSuspended(false);
      event.completed();
    }
  }

  Office.actions.associate("toggleLiveTypingCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const isOn = await toggleLiveTyping();
      notify(
        isOn
          ? "Live Word Typing ON — click on your Word page and type."
          : "Live Word Typing OFF.",
        isOn ? "success" : "info"
      );
    });
  });

  Office.actions.associate("autoConvertUnicodeCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "paragraph";
      const summary = await runLegacyToUnicode(scope, "auto", "Nirmala UI");
      report(`Converted ${summary.rangesModified} ${scope} [${summary.detectedEncoding}] → Unicode.`, summary);
    });
  });

  Office.actions.associate("convertBaminiParagraphCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "paragraph";
      const summary = await runLegacyToUnicode(scope, "bamini", "Nirmala UI");
      report(`Converted Bamini ${scope} → Unicode (${summary.rangesModified} updated).`, summary);
    });
  });

  Office.actions.associate("repairTamilCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "paragraph";
      const summary = await runRepairTamil(scope, {
        fixDuplicatePulli: true,
        reorderVisualVowels: true,
        stripZeroWidth: false,
        stripSoftHyphens: false,
      });
      report(`Repaired ${summary.rangesModified} ${scope} (${summary.details || "NFC clean"}).`, summary);
    });
  });

  Office.actions.associate("sortAkaraVarisaiCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const res = await runSortSelectionParagraphs({
        descending: false,
        profile: "agara-v1",
        ignoreLeadingNumbers: false,
      });
      notify(
        res.sortedCount >= 2
          ? `Sorted ${res.sortedCount} paragraphs (Akara Varisai).`
          : "Select at least 2 paragraphs to sort.",
        res.sortedCount >= 2 ? "success" : "info"
      );
    });
  });

  Office.actions.associate("insertTamilDateCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const now = new Date();
      const stamp = buildTamilDateStamp(now.getFullYear(), now.getMonth() + 1, now.getDate(), {
        profile: "thirukanitham",
        region: "TN",
        includePanchangam: false,
      });
      await insertAtCursor(stamp.formatted_formal, true);
      notify("Inserted formal Tamil date header.", "success");
    });
  });

  Office.actions.associate("numberToWordsCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      let convertedText = "";
      await Word.run(async (context) => {
        const sel = context.document.getSelection();
        sel.load("text");
        await context.sync();
        const trimmed = (sel.text || "").trim();
        if (!trimmed) return;
        const mode = trimmed.includes(".") ? "decimal" : "cardinal";
        const words = numberToTamilWords(trimmed, mode, { locale: "TN" });
        const inserted = sel.insertText(words, Word.InsertLocation.replace);
        inserted.select(Word.SelectionMode.end);
        await context.sync();
        convertedText = trimmed;
      });
      notify(
        convertedText
          ? `Converted ${convertedText} to Tamil words.`
          : "Select a number first to convert to Tamil words.",
        convertedText ? "success" : "info"
      );
    });
  });

  Office.actions.associate("hyphenateSelectionCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "paragraph";
      const summary = await runHyphenation(scope, {
        leftMin: 3,
        rightMin: 3,
        useNativeSoftHyphen: true,
        toggle: false,
      });
      report(`Soft-hyphenated ${summary.rangesModified}/${summary.rangesProcessed} range(s).`, summary);
    });
  });

  Office.actions.associate("hyphenateDocumentCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const summary = await runHyphenation("document", {
        leftMin: 3,
        rightMin: 3,
        useNativeSoftHyphen: true,
        toggle: false,
      });
      report(`Soft-hyphenated ${summary.rangesModified}/${summary.rangesProcessed} paragraph(s).`, summary);
    });
  });

  Office.actions.associate("wrapWithoutHyphenCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "document";
      const summary = await runHyphenation(scope, {
        leftMin: 3,
        rightMin: 3,
        useNativeSoftHyphen: false,
        toggle: false,
      });
      report(`Applied invisible syllable wrap to ${summary.rangesModified} range(s) (no '-' shown).`, summary);
    });
  });

  Office.actions.associate("removeHyphensCommand", (event: Office.AddinCommands.Event) => {
    void withEngine(event, async () => {
      const sel = await readTargetText("selection");
      const scope = sel.trim().length > 0 ? "selection" : "document";
      const summary = await runRemoveHyphens(scope);
      report(
        `Removed Tamil word breaks from ${summary.rangesModified} ${scope === "selection" ? "selection" : "paragraph(s)"}.`,
        summary
      );
    });
  });
}

// Auto-register when loaded standalone via commands.html
if (typeof Office !== "undefined" && typeof Office.onReady === "function") {
  Office.onReady(() => {
    registerRibbonCommands();
    void initTamilEngine().catch((err) => console.error("WASM init failed:", err));
  });
}
