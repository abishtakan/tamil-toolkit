import { afterEach, expect, it, vi } from "vitest";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

it("shows the typed amount and engine text as text, never as markup", async () => {
  const markup = `"><img src=x onerror=alert(1)>`;
  vi.stubGlobal("chrome", {
    runtime: {
      id: "test",
      sendMessage: async ({ type }: { type: string }) =>
        type === "ENGINE_NUMERAL_WORDS"
          ? { ok: false, error: `Invalid amount ${markup}` }
          : {
              ok: true, civilDateLabel: markup, sourceNote: markup, supportedYear: true,
              holidays: [{ name: markup, date: markup }],
            },
    },
  });
  const { mountToolsTab } = await import("../src/panel/tabs/tools-tab.js");
  const { stringsFor } = await import("../src/shared/i18n.js");
  const nodes = new Map<string, any>();
  const listeners = new Map<string, () => unknown>();
  const container: any = {
    innerHTML: "",
    querySelector(selector: string) {
      if (!nodes.has(selector)) {
        nodes.set(selector, {
          value: "",
          textContent: "",
          addEventListener: (type: string, fn: () => unknown) => listeners.set(`${selector} ${type}`, fn),
        });
      }
      return nodes.get(selector);
    },
  };
  const tab = mountToolsTab(container, {
    strings: () => stringsFor("en"),
    getActiveTab: async () => ({ id: 1, url: "https://example.test/" }),
  } as any);
  nodes.get("#tools-amount").value = markup;
  await listeners.get("#tools-amount input")!();
  await tab.refresh();
  expect(container.innerHTML).toContain("&lt;img");
  expect(container.innerHTML).not.toContain("<img");
});
