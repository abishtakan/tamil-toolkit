import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  consumeSelectionHandoff,
  DEFAULT_LEXICON_MANIFEST_URL,
  getPreferences,
  setSelectionHandoff,
  updatePreferences,
} from "../src/shared/storage.js";

const RETIRED = "https://github.com/abishtakan/tamil-toolkit/releases/latest/download/MANIFEST.json";

const area = () => {
  const data: Record<string, unknown> = {};
  return {
    get: async (key: string) => ({ [key]: data[key] }),
    set: async (patch: Record<string, unknown>) => void Object.assign(data, patch),
    remove: async (key: string) => void delete data[key],
  };
};

beforeEach(() => {
  vi.stubGlobal("chrome", { runtime: { id: "test" }, storage: { local: area(), session: area() } });
});
afterEach(() => vi.unstubAllGlobals());

describe("Dictionary pack address", () => {
  it("defaults to the address that browsers can read", async () => {
    expect((await getPreferences()).lexiconManifestUrl).toBe(
      "https://tamil-toolkit-playground.vercel.app/lexicon-packs/MANIFEST.json"
    );
  });

  it("replaces a stored copy of the old default and keeps a custom address", async () => {
    const custom = "https://packs.example.test/MANIFEST.json";
    await (globalThis as any).chrome.storage.local.set({ prefs_v1: { lexiconManifestUrl: RETIRED } });
    expect((await getPreferences()).lexiconManifestUrl).not.toBe(RETIRED);
    expect((await getPreferences()).lexiconManifestUrl).toBe(DEFAULT_LEXICON_MANIFEST_URL);
    await updatePreferences({ lexiconManifestUrl: custom });
    expect((await getPreferences()).lexiconManifestUrl).toBe(custom);
  });
});

describe("Right-click handoff", () => {
  const payload = {
    requestId: "r1", action: "convert" as const, text: "jkpo;", tabId: 7, frameId: 0, editable: true, createdAt: Date.now(),
  };

  it("is given only to the tab it came from, and only once", async () => {
    await setSelectionHandoff({ ...payload, createdAt: Date.now() });
    expect(await consumeSelectionHandoff(8)).toBeNull();
    expect(await consumeSelectionHandoff(7)).toMatchObject({ text: "jkpo;", tabId: 7 });
    expect(await consumeSelectionHandoff(7)).toBeNull();
  });

  it("expires after a minute", async () => {
    await setSelectionHandoff({ ...payload, createdAt: Date.now() - 61_000 });
    expect(await consumeSelectionHandoff(7)).toBeNull();
  });
});
