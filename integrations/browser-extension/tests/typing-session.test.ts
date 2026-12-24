import { describe, expect, it } from "vitest";
import { HybridTypingEngine } from "../src/content/live-typing.js";
import { TypingSession, type CompositionView, type TypingTarget } from "../src/content/typing-session.js";
import type { TypingLayout } from "../src/shared/messages.js";

const NO_MODS = { ctrlKey: false, metaKey: false, altKey: false, shiftKey: false };
const settle = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 5));

/** A plain-text field with an engine that answers only when the test lets it. */
function setup(layout: TypingLayout, initial = "") {
  const field = { text: initial, writes: true };
  const waiting: Array<() => void> = [];
  let answerAtOnce = true;
  const answer = <T>(value: T): Promise<T> =>
    answerAtOnce
      ? Promise.resolve(value)
      : new Promise((resolve) => waiting.push(() => resolve(value)));
  const views: CompositionView[] = [];
  const engine = new HybridTypingEngine(
    layout,
    (raw) => answer(`<${raw}>`),
    (raw) => answer([`<${raw}>`, `<${raw}2>`])
  );
  const session = new TypingSession(engine, (view) => views.push({ ...view }));
  const target: TypingTarget = {
    editor: field,
    textBeforeCaret: () => field.text,
    hasSelection: () => false,
    replace: async (expected, replacement) => {
      if (!field.writes || !field.text.endsWith(expected)) return false;
      field.text = field.text.slice(0, field.text.length - expected.length) + replacement;
      return true;
    },
  };
  const press = (key: string): boolean => {
    const taken = session.handleKey(key, NO_MODS, target);
    if (!taken && key === "Backspace") field.text = field.text.slice(0, -1);
    if (!taken && key.length === 1) field.text += key;
    if (!taken) void session.refreshPreview(target);
    return taken;
  };
  return {
    field, session, target, views, press,
    type: async (keys: string) => {
      for (const key of keys) {
        press(key);
        await settle();
      }
    },
    holdAnswers: () => { answerAtOnce = false; },
    release: async () => {
      answerAtOnce = true;
      while (waiting.length > 0) waiting.shift()!();
      await settle();
    },
  };
}

describe("TypingSession", () => {
  it("converts a word the user typed", async () => {
    const t = setup("phonetic-v1");
    await t.type("tamil ");
    expect(t.field.text).toBe("<tamil> ");
  });

  it("leaves text alone that was already there or was pasted", async () => {
    const existing = setup("phonetic-v1", "hello");
    await existing.type(" ");
    expect(existing.field.text).toBe("hello ");

    const extended = setup("phonetic-v1", "hel");
    await extended.type("lo ");
    expect(extended.field.text).toBe("hello ");

    const pasted = setup("phonetic-v1");
    await pasted.type("ab");
    pasted.session.interrupt();
    pasted.field.text += "cd";
    await pasted.type(" ");
    expect(pasted.field.text).toBe("abcd ");
  });

  it("keeps keys in order while a slow conversion is running", async () => {
    const t = setup("phonetic-v1");
    await t.type("one");
    t.session.interrupt();
    t.field.text = "";
    t.holdAnswers();
    for (const key of "one two ") t.press(key);
    expect(t.field.text).toBe("one");
    await t.release();
    await settle();
    expect(t.field.text).toBe("<one> <two> ");
  });

  it("applies Tamil99 keys one after another even when answers are late", async () => {
    const t = setup("tamil99");
    t.holdAnswers();
    for (const key of "abc") t.press(key);
    await t.release();
    await settle();
    expect(t.field.text).toBe("<abc>");
  });

  it("types held keys as they are when the conversion is interrupted", async () => {
    const t = setup("phonetic-v1");
    t.holdAnswers();
    for (const key of "one two") t.press(key);
    t.session.interrupt();
    await t.release();
    expect(t.field.text).toBe("one two");
  });

  it("does not lose the key when the page refuses the edit", async () => {
    const t = setup("phonetic-v1");
    await t.type("tamil");
    const replace = t.target.replace;
    let calls = 0;
    t.target.replace = async (expected, text) => (calls++ === 0 ? false : replace(expected, text));
    await t.type(" ");
    expect(t.field.text).toBe("tamil ");
  });

  it("never commits a candidate that belongs to an earlier word", async () => {
    const t = setup("phonetic-v1");
    await t.type("aa");
    t.holdAnswers();
    t.press("b");
    // The suggestions for "aab" have not arrived, so "1" is just a digit.
    expect(t.press("1")).toBe(false);
    expect(t.field.text).toBe("aab1");
    await t.release();
  });

  it("passes Escape on to the page when no word is being typed", async () => {
    const t = setup("phonetic-v1", "hello");
    expect(t.press("Escape")).toBe(false);
    await t.type(" ta");
    expect(t.press("Escape")).toBe(true);
    await settle();
    await t.type(" ");
    expect(t.field.text).toBe("hello ta ");
  });
});
