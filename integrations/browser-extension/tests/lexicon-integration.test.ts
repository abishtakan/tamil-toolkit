import { createHash, webcrypto } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from "vitest";
import type { LexiconWordSourceRef } from "../../../bindings/js-wasm/src/api.js";
import { lexiconClient } from "../src/engine/lexicon-client.js";
import { initTamilEngineSync } from "../src/engine/tamil-engine.js";
import { mountDictionaryTab } from "../src/panel/tabs/dictionary-tab.js";
import {
  renderLexiconMeaningRights,
  renderLexiconSourceAttribution,
} from "../../shared/lexicon-attribution.js";
import { stringsFor } from "../src/shared/i18n.js";

const fixtureDir = path.resolve(
  import.meta.dirname,
  "../../../tests/fixtures/lexicon-install",
);
const fixtureBytes = new Uint8Array(
  fs.readFileSync(path.join(fixtureDir, "open/core.tlpack")),
);
const fixtureManifest = JSON.parse(
  fs.readFileSync(path.join(fixtureDir, "MANIFEST.json"), "utf8"),
) as { packs: Array<{ summary: Record<string, unknown> }> };
const originalSummary = fixtureManifest.packs[0]!.summary;

class FakeElement {
  value = "";
  open = false;
  dataset: Record<string, string> = {};
  innerHTML = "";
  textContent = "";
  private readonly listeners = new Map<string, Array<(event: Event) => void>>();

  addEventListener(
    type: string,
    listener: EventListenerOrEventListenerObject,
  ): void {
    const callback =
      typeof listener === "function"
        ? listener
        : (event: Event) => listener.handleEvent(event);
    const callbacks = this.listeners.get(type) ?? [];
    callbacks.push(callback);
    this.listeners.set(type, callbacks);
  }

  listenerCount(type: string): number {
    return this.listeners.get(type)?.length ?? 0;
  }

  dispatch(type: string): void {
    for (const listener of this.listeners.get(type) ?? [])
      listener(new Event(type));
  }

  querySelectorAll(_selector: string): FakeElement[] {
    return [];
  }
}

class FakeContainer extends FakeElement {
  private readonly nodes = new Map<string, FakeElement>();

  querySelector(selector: string): FakeElement {
    let node = this.nodes.get(selector);
    if (!node) {
      node = new FakeElement();
      this.nodes.set(selector, node);
    }
    return node;
  }
}

function internalChecksum(bytes: Uint8Array): string {
  return Buffer.from(bytes.subarray(192, 224)).toString("hex");
}

function fileChecksum(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

function makeUpdatedPack(): Uint8Array {
  const bytes = fixtureBytes.slice();
  // Update the metadata's dataset version without changing its length, then
  // recompute the internal digest to produce a valid revision of the same ID.
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const metadataOffset = Number(view.getBigUint64(176, true));
  const versionLiteral = Buffer.from('"dataset_version":"0.2.0"');
  const versionIndex = Buffer.from(bytes).indexOf(
    versionLiteral,
    metadataOffset,
  );
  if (versionIndex < 0)
    throw new Error("Fixture metadata dataset_version was not found.");
  const lastVersionDigit = versionIndex + versionLiteral.length - 2;
  bytes[lastVersionDigit] = "1".charCodeAt(0);
  const digest = createHash("sha256")
    .update(bytes.subarray(0, 192))
    .update(bytes.subarray(224))
    .digest();
  bytes.set(digest, 192);
  return bytes;
}

function responseForBytes(bytes: Uint8Array): Response {
  return new Response(bytes.slice().buffer as ArrayBuffer, {
    status: 200,
    headers: { "Content-Type": "application/octet-stream" },
  });
}

function makeManifest(
  summary: Record<string, unknown>,
  fileSha?: string,
): Response {
  return new Response(
    JSON.stringify({
      schema_version: 2,
      pack_count: 1,
      packs: [
        {
          file: "open/core.tlpack",
          ...(fileSha ? { file_sha256: fileSha } : {}),
          summary,
        },
      ],
    }),
    { status: 200, headers: { "Content-Type": "application/json" } },
  );
}

beforeAll(() => {
  const wasmPath = path.resolve(
    import.meta.dirname,
    "../src/wasm/tamil_toolkit_bg.wasm",
  );
  initTamilEngineSync(fs.readFileSync(wasmPath));
});

beforeEach(() => {
  vi.stubGlobal("crypto", webcrypto);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("browser extension lexicon follow-up", () => {
  it("rejects stale same-ID cache bytes and remounts the advertised revision", async () => {
    lexiconClient.clearAllPacks();
    const old = lexiconClient.mountBytes(fixtureBytes, "local-file");
    const updated = makeUpdatedPack();
    const expectedChecksum = internalChecksum(updated);
    const expectedFileSha = fileChecksum(updated);
    const manifestUrl = "https://example.test/MANIFEST.json";
    const packUrl = new URL("open/core.tlpack", manifestUrl).toString();
    const cacheKey = `${packUrl}?sha256=${expectedChecksum}`;
    const cached = new Map<string, Response>([
      [cacheKey, responseForBytes(fixtureBytes)],
    ]);
    const cache = {
      match: async (key: string) => cached.get(key)?.clone(),
      put: async (key: string, value: Response) =>
        void cached.set(key, value.clone()),
      delete: async (key: string) => cached.delete(key),
      keys: async () => Array.from(cached.keys(), (key) => new Request(key)),
    };
    vi.stubGlobal("caches", { open: async () => cache });

    let packFetches = 0;
    const fetchImpl: typeof fetch = async (input) => {
      const url = String(input);
      if (url === manifestUrl) {
        return makeManifest(
          {
            ...originalSummary,
            checksum_sha256: expectedChecksum,
            byte_len: updated.length,
          },
          expectedFileSha,
        );
      }
      packFetches++;
      return responseForBytes(updated);
    };

    const errors: string[] = [];
    const mounted = await lexiconClient.mountProfile("open-lite", manifestUrl, {
      fetchImpl,
      onError: ({ message }) => errors.push(message),
    });

    expect(old.checksum_sha256).not.toBe(expectedChecksum);
    expect(packFetches).toBe(1);
    expect(errors).toEqual([]);
    expect(mounted).toHaveLength(1);
    expect(mounted[0]?.checksum_sha256).toBe(expectedChecksum);
    expect(lexiconClient.getStats().packs[0]?.checksum_sha256).toBe(
      expectedChecksum,
    );
    expect(new Uint8Array(await cached.get(cacheKey)!.arrayBuffer())).toEqual(
      updated,
    );
  });

  it("does not cache or mount bytes with a mismatched optional file_sha256", async () => {
    lexiconClient.clearAllPacks();
    const manifestUrl = "https://example.test/MANIFEST.json";
    const cached = new Map<string, Response>();
    const cache = {
      match: async (key: string) => cached.get(key)?.clone(),
      put: async (key: string, value: Response) =>
        void cached.set(key, value.clone()),
      delete: async (key: string) => cached.delete(key),
      keys: async () => Array.from(cached.keys(), (key) => new Request(key)),
    };
    vi.stubGlobal("caches", { open: async () => cache });
    const fetchImpl: typeof fetch = async (input) =>
      String(input) === manifestUrl
        ? makeManifest(originalSummary, "0".repeat(64))
        : responseForBytes(fixtureBytes);
    const errors: string[] = [];

    const mounted = await lexiconClient.mountProfile("open-lite", manifestUrl, {
      fetchImpl,
      onError: ({ message }) => errors.push(message),
    });

    expect(mounted).toEqual([]);
    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain("checksum mismatch");
    expect(lexiconClient.getStats().pack_count).toBe(0);
    expect(cached.size).toBe(0);
  });

  it("keeps successful packs mounted and reports failed packs in a partial profile load", async () => {
    lexiconClient.clearAllPacks();
    const invalidSummary = {
      ...originalSummary,
      pack_id: "names_taxa",
      checksum_sha256: "0".repeat(64),
    };
    const manifestUrl = "https://example.test/MANIFEST.json";
    const fetchImpl: typeof fetch = async (input) => {
      const url = String(input);
      if (url === manifestUrl) {
        return new Response(
          JSON.stringify({
            schema_version: 2,
            pack_count: 2,
            packs: [
              { file: "open/core.tlpack", summary: originalSummary },
              { file: "open/names_taxa.tlpack", summary: invalidSummary },
            ],
          }),
          { status: 200 },
        );
      }
      return responseForBytes(fixtureBytes);
    };
    const errors: string[] = [];

    const mounted = await lexiconClient.mountProfile("full", manifestUrl, {
      fetchImpl,
      onError: ({ packId, message }) => errors.push(`${packId}: ${message}`),
    });

    expect(mounted.map((pack) => pack.pack_id)).toEqual(["core"]);
    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain("names_taxa:");
    expect(lexiconClient.getStats().packs.map((pack) => pack.pack_id)).toEqual([
      "core",
    ]);
    const firstHit = lexiconClient.searchPrefix("", { limit: 5 }).hits[0];
    expect(firstHit).toBeDefined();
    expect(lexiconClient.define(firstHit!.headword).status).toBe("matched");
  });

  it("renders rights, pack, and escaped per-record source attribution", () => {
    const source: LexiconWordSourceRef = {
      pack_id: "open/core",
      category: "dictionary",
      pack_tier: "verified_open",
      rights_status: "CC-BY-SA-4.0",
      source_id: "wiktionary",
      source_locator: "row <17>",
      permalink: "https://example.test/entry/17",
    };

    const html = renderLexiconSourceAttribution([source, source]);

    expect(html).toContain("Sources and rights (1)");
    expect(html).toContain("open/core");
    expect(html).toContain("CC-BY-SA-4.0");
    expect(html).toContain("wiktionary");
    expect(html).toContain("row &lt;17&gt;");
    expect(html).toContain('href="https://example.test/entry/17"');
  });

  it("keeps persistent dictionary input listeners single after repeated searches", async () => {
    const scheduled: Array<() => void> = [];
    vi.stubGlobal("window", {
      setTimeout: (callback: () => void) => {
        scheduled.push(callback);
        return scheduled.length;
      },
      clearTimeout: () => undefined,
    });
    const container = new FakeContainer();
    mountDictionaryTab(container as unknown as HTMLElement, {
      strings: () => stringsFor("en"),
      getActiveTabId: async () => undefined,
    });
    const input = container.querySelector("#dict-query");

    for (const query of ["first", "second", "third"]) {
      input.value = query;
      input.dispatch("input");
      scheduled.shift()?.();
      await new Promise((resolve) => setTimeout(resolve, 0));
    }

    expect(input.listenerCount("input")).toBe(1);
  });
});

it("includes the rights status of each meaning", () => {
  expect(
    renderLexiconMeaningRights({ pack_id: "local_core", rights_status: "unresolved" }),
  ).toBe("local_core · unresolved");
});
