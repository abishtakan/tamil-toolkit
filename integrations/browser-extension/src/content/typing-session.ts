import { LATIN_WORD_RE, type HybridTypingEngine, type KeyActionResult } from "./live-typing.js";

export interface KeyModifiers {
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export interface TypingTarget {
  /** Identifies the editor; a new one ends the current word. */
  readonly editor: unknown;
  textBeforeCaret(): string;
  hasSelection(): boolean;
  /** Replaces `expected`, which must sit right before the caret (or the selection when empty). */
  replace(expected: string, replacement: string): Promise<boolean>;
}

export interface CompositionView {
  rawBuffer: string;
  previewText: string;
  candidates: string[];
  selectedIndex: number;
}

interface Job {
  target: TypingTarget;
  /** The key as the user typed it, given back unconverted if the conversion is interrupted. */
  raw: string;
  /** Whether `raw` is also typed when the conversion turns out not to apply. */
  rawOnFailure: boolean;
  convert: () => Promise<{ expected: string; result: KeyActionResult }>;
}

interface HeldKey {
  key: string;
  mods: KeyModifiers;
  target: TypingTarget;
}

const COMMIT_KEY_RE = /^(?: |Enter|[.,!?;:)\]}])$/;
const RUN_KEY_RE = /^[A-Za-z_-]$/;
const CARET_KEYS = new Set([
  "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown", "Delete", "Tab",
]);
/** With Ctrl/Cmd/Alt these edit the text or move the caret. Copying and most shortcuts do not. */
const COMMAND_EDIT_KEYS = new Set([
  "a", "x", "v", "z", "y", "b", "i", "u", "k", "backspace", "delete", "enter",
  "arrowleft", "arrowright", "arrowup", "arrowdown", "home", "end",
]);
const EMPTY_VIEW: CompositionView = { rawBuffer: "", previewText: "", candidates: [], selectedIndex: 0 };

const isText = (key: string): boolean => Array.from(key).length === 1;
const lastCharacter = (text: string): string => Array.from(text).at(-1) ?? "";
const nextTask = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

/**
 * Decides which keys the extension takes and applies conversions strictly in typing order.
 *
 * Two rules protect the user's text: only characters typed since the last caret move, paste or
 * commit are ever converted, and while a conversion waits for the engine every later key is held
 * back, so an answer always lands on the text it was computed for.
 */
export class TypingSession {
  private typedRun = "";
  private held: HeldKey[] = [];
  private job: Job | null = null;

  constructor(
    private readonly engine: HybridTypingEngine,
    private readonly show: (view: CompositionView, target: TypingTarget | null) => void
  ) {}

  /** Returns true when the key was taken and must not reach the page. */
  handleKey(key: string, mods: KeyModifiers, target: TypingTarget): boolean {
    if (this.job) {
      const command = mods.ctrlKey || mods.metaKey || mods.altKey;
      if (
        this.job.target.editor === target.editor &&
        !command &&
        (isText(key) || key === "Enter" || key === "Backspace")
      ) {
        this.held.push({ key, mods, target });
        return true;
      }
      if (["Shift", "Control", "Alt", "Meta", "CapsLock"].includes(key)) return false;
      this.interrupt();
    }
    const job = this.plan(key, mods, target);
    if (!job) return false;
    void this.run(job);
    return true;
  }

  /** Commits a candidate the user clicked. */
  pick(index: number, target: TypingTarget): void {
    if (this.job) return;
    const word = this.typedWord(target);
    if (!word) return;
    void this.run({
      target,
      raw: "",
      rawOnFailure: false,
      convert: async () => ({ expected: word, result: this.engine.commitCandidateAt(index, word) }),
    });
  }

  /** Forgets the word and types any held keys as they are, before something other than typing happens. */
  interrupt(): void {
    const job = this.job;
    let text = job?.raw ?? "";
    for (const { key } of this.held) {
      if (key === "Backspace") text = Array.from(text).slice(0, -1).join("");
      else if (isText(key)) text += key;
    }
    this.job = null;
    this.held = [];
    this.reset();
    if (job && text) void job.target.replace("", text);
  }

  async refreshPreview(target: TypingTarget): Promise<void> {
    if (this.job) return;
    const state = await this.engine.updateWordPreviewFromTextBeforeCaret(this.typedWord(target));
    if (!this.job) this.show(state, target);
  }

  private reset(): void {
    this.typedRun = "";
    this.engine.resetWord();
    this.show(EMPTY_VIEW, null);
  }

  /** The Latin word before the caret, but only when the user typed all of it just now. */
  private typedWord(target: TypingTarget): string {
    if (!this.typedRun || target.hasSelection()) return "";
    const word = LATIN_WORD_RE.exec(target.textBeforeCaret())?.[1] ?? "";
    return this.typedRun.endsWith(word) ? word : "";
  }

  private plan(key: string, mods: KeyModifiers, target: TypingTarget): Job | null {
    if (mods.ctrlKey || mods.metaKey || mods.altKey) {
      if (COMMAND_EDIT_KEYS.has(key.toLowerCase())) this.reset();
      return null;
    }
    return this.engine.getState().commitMode === "word-boundary"
      ? this.planWordKey(key, mods, target)
      : this.planInstantKey(key, mods, target);
  }

  private planWordKey(key: string, mods: KeyModifiers, target: TypingTarget): Job | null {
    if (RUN_KEY_RE.test(key)) {
      if (target.hasSelection()) this.reset();
      this.typedRun += key;
      return null;
    }
    if (key === "Backspace") {
      if (target.hasSelection()) this.reset();
      else this.typedRun = this.typedRun.slice(0, -1);
      return null;
    }

    const state = this.engine.getState();
    const word = state.escapedCurrentWord ? "" : this.typedWord(target);
    const choices = word && state.rawBuffer === word ? state.candidates.length : 0;
    const convert = async (): Promise<{ expected: string; result: KeyActionResult }> => ({
      expected: word,
      result: await this.engine.handleKeyDown(key, mods, word),
    });

    if (choices > 1 && (key === "ArrowUp" || key === "ArrowDown" || key === "Tab")) {
      return { target, raw: "", rawOnFailure: false, convert };
    }
    if (/^[1-5]$/.test(key) && Number(key) <= choices) {
      return { target, raw: key, rawOnFailure: true, convert };
    }
    if (word && key === "Escape") {
      this.engine.escapeCurrentWord();
      return { target, raw: "", rawOnFailure: false, convert };
    }
    if (word && COMMIT_KEY_RE.test(key)) {
      // Enter only finishes the word; pressing it again sends the form or starts a new line.
      return { target, raw: key === "Enter" ? "" : key, rawOnFailure: true, convert };
    }
    if (isText(key) || key === "Enter" || key === "Escape" || CARET_KEYS.has(key)) this.reset();
    return null;
  }

  private planInstantKey(key: string, mods: KeyModifiers, target: TypingTarget): Job | null {
    const shown = this.engine.getState().previewText;
    if (key === "Backspace") {
      if (!shown || target.hasSelection() || !target.textBeforeCaret().endsWith(shown)) {
        this.reset();
        return null;
      }
      return {
        target,
        raw: "",
        rawOnFailure: false,
        convert: async () => ({
          expected: shown,
          result: await this.engine.handleKeyDown(key, mods, target.textBeforeCaret()),
        }),
      };
    }
    if (isText(key) && !/\s/.test(key)) {
      if (target.hasSelection()) this.reset();
      return {
        target,
        raw: key,
        rawOnFailure: false,
        convert: async () => {
          if (!target.textBeforeCaret().endsWith(this.engine.getState().previewText)) {
            // Some editors redraw a moment later. If the letter is still not there, start afresh.
            await nextTask();
            if (!target.textBeforeCaret().endsWith(this.engine.getState().previewText)) this.engine.resetWord();
          }
          const expected = this.engine.getState().previewText;
          return { expected, result: await this.engine.handleKeyDown(key, mods, target.textBeforeCaret()) };
        },
      };
    }
    if (isText(key) || key === "Enter" || key === "Escape" || CARET_KEYS.has(key)) this.reset();
    return null;
  }

  private async run(first: Job): Promise<void> {
    let job: Job | null = first;
    let typedRaw = false;
    while (job) {
      this.job = job;
      await this.perform(job);
      if (this.job !== job) return;

      const target: TypingTarget = job.target;
      const idle: Job = { target, raw: "", rawOnFailure: false, convert: job.convert };
      job = null;
      while (!job && this.held.length > 0) {
        const next = this.held.shift()!;
        job = this.plan(next.key, next.mods, next.target);
        if (job) break;
        this.job = idle;
        await this.typeHeldKey(next);
        typedRaw = true;
        if (this.job !== idle) return;
      }
      if (!job) {
        this.job = null;
        if (typedRaw) await this.refreshPreview(target);
      }
    }
  }

  private async perform(job: Job): Promise<void> {
    let done = false;
    try {
      const { expected, result } = await job.convert();
      if (this.job !== job) return;
      const raw = job.raw;
      // From here the key is being written, so an interruption must not type it a second time.
      job.raw = "";
      const writes = result.handled && result.insertText !== undefined;
      if (writes) done = await job.target.replace(expected, result.insertText!);
      if (this.job !== job) return;
      if (done || (result.handled && !writes)) {
        if (writes && !result.rawBuffer) this.typedRun = "";
        this.show(
          {
            rawBuffer: result.rawBuffer,
            previewText: result.previewText,
            candidates: result.candidates ?? [],
            selectedIndex: result.selectedIndex ?? 0,
          },
          job.target
        );
        return;
      }
      this.reset();
      if (job.rawOnFailure && raw) await job.target.replace("", raw);
    } catch {
      if (this.job !== job) return;
      const raw = job.raw;
      job.raw = "";
      this.reset();
      if (raw) await job.target.replace("", raw);
    }
  }

  private async typeHeldKey({ key, target }: HeldKey): Promise<void> {
    if (key === "Backspace") {
      const last = target.hasSelection() ? "" : lastCharacter(target.textBeforeCaret());
      if (last) await target.replace(last, "");
    } else if (isText(key)) {
      await target.replace("", key);
    }
  }
}
