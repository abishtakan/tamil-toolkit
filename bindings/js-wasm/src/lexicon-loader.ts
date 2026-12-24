import type {
  LexiconCompactPackSummary,
  LexiconPackTier,
  LexiconProfile,
  LexiconStatsResult,
  LexiconTierFilter,
} from "./api.js";

/** GitHub release assets send no CORS header, so browsers can only read this mirror. */
export const DEFAULT_LEXICON_MANIFEST_URL =
  "https://tamil-toolkit-playground.vercel.app/lexicon-packs/MANIFEST.json";

const DEFAULT_CACHE_NAME = "tamil-toolkit-tlpack-v2";
/** The published manifest is about 30 KB. */
const MAX_MANIFEST_BYTES = 1024 * 1024;
const OPEN_LITE_PACK_IDS = new Set(["core", "names_taxa", "regional"]);

export interface LexiconPackManifestEntry {
  file: string;
  file_sha256?: string;
  url?: string;
  summary: LexiconCompactPackSummary;
}

export interface LexiconPackManifest {
  schema_version: number;
  pack_count: number;
  packs: LexiconPackManifestEntry[];
}

export interface MountLexiconProgress {
  phase: "manifest" | "downloading" | "verifying" | "mounting" | "complete";
  packId?: string;
  completedPacks: number;
  totalPacks: number;
  bytesLoaded?: number;
  totalBytes?: number;
  cached?: boolean;
}

export interface MountLexiconResult {
  loadedPackIds: string[];
  skippedPackIds: string[];
  stats: LexiconStatsResult;
  /**
   * Why the live manifest could not be used. Present only when a cached manifest
   * replaced it, so the mounted packs may be out of date or withdrawn.
   */
  manifestError?: string;
}

export interface LexiconRuntimeAdapter {
  lexicon_load_pack_bytes: (bytes: Uint8Array) => LexiconCompactPackSummary;
  lexicon_stats: () => LexiconStatsResult;
  lexicon_unload_pack?: (packId?: string | null) => unknown;
}

export interface MountLexiconOptions {
  profile?: LexiconProfile;
  packIds?: string[];
  manifestUrl?: string;
  baseUrl?: string;
  cacheName?: string;
  useCache?: boolean;
  force?: boolean;
  fetchFn?: typeof fetch;
  onProgress?: (progress: MountLexiconProgress) => void;
  loadLexiconPackBytes?: (packId: string, bytes: Uint8Array) => LexiconCompactPackSummary;
  getStats?: () => LexiconStatsResult;
  runtime?: LexiconRuntimeAdapter;
}

export interface LexiconPackClientOptions {
  manifestUrl?: string;
  baseUrl?: string;
  cacheName?: string;
  useCache?: boolean;
  fetchFn?: typeof fetch;
  onProgress?: (progress: MountLexiconProgress) => void;
  loadLexiconPackBytes?: (packId: string, bytes: Uint8Array) => LexiconCompactPackSummary;
  getStats?: () => LexiconStatsResult;
  unloadPack?: (packId?: string | null) => unknown;
  runtime?: LexiconRuntimeAdapter;
}

export interface LexiconPackClientStatus {
  stats: LexiconStatsResult;
  loadedPackIds: string[];
  hasOpenPacks: boolean;
  hasLocalPacks: boolean;
  hasEnglishIndex: boolean;
}

function normalizeProfile(profile: string): LexiconProfile {
  const norm = profile.trim().toLowerCase().replace(/_/g, "-");
  if (norm === "open-lite" || norm === "lite") return "open-lite";
  if (norm === "open" || norm === "verified" || norm === "verified-open") return "open";
  if (norm === "local" || norm === "local-historical") return "local";
  if (norm === "full" || norm === "all") return "full";
  throw new Error(`lexicon: unknown profile '${profile}'`);
}

export function filterManifestPacks(
  manifest: LexiconPackManifest,
  profile: LexiconProfile = "open",
  packIds?: string[],
): LexiconPackManifestEntry[] {
  const entries = Array.isArray(manifest.packs) ? manifest.packs : [];
  if (packIds !== undefined) {
    const byId = new Map<string, LexiconPackManifestEntry>();
    for (const entry of entries) {
      if (entry?.summary?.pack_id) {
        byId.set(entry.summary.pack_id, entry);
      }
    }
    const selected: LexiconPackManifestEntry[] = [];
    const seen = new Set<string>();
    for (const packId of packIds) {
      if (seen.has(packId)) continue;
      seen.add(packId);
      const found = byId.get(packId);
      if (!found) {
        throw new Error(`lexicon: unknown pack '${packId}'`);
      }
      selected.push(found);
    }
    return selected;
  }

  const normalized = normalizeProfile(profile);
  if (normalized === "open-lite") {
    return entries.filter((entry) => OPEN_LITE_PACK_IDS.has(entry.summary.pack_id));
  }
  if (normalized === "open") {
    return entries.filter((entry) => entry.summary.pack_tier === "verified_open");
  }
  if (normalized === "local") {
    return entries.filter((entry) => entry.summary.pack_tier === "local_historical");
  }
  return [...entries];
}

function resolveManifestUrl(options: Pick<MountLexiconOptions, "manifestUrl" | "baseUrl">): string {
  const url =
    options.manifestUrl ||
    (options.baseUrl
      ? `${options.baseUrl.replace(/\/+$/, "")}/MANIFEST.json`
      : DEFAULT_LEXICON_MANIFEST_URL);
  try {
    // Cache keys are absolute, so a page-relative URL must be too for pruning to match.
    return new URL(url, globalThis.location?.href).toString();
  } catch {
    return url;
  }
}

/** URLs to try in order: GitHub release assets are flat, whatever folder the manifest names. */
function resolvePackUrls(entry: LexiconPackManifestEntry, manifestUrl: string): string[] {
  if (entry.url) {
    return [entry.url];
  }
  const rel = entry.file.replace(/\\/g, "/").replace(/^\/+/, "");
  const parts = rel.split("/");
  if (!rel || parts.includes("..")) {
    throw new Error(`lexicon: invalid manifest pack file path '${entry.file}'`);
  }
  const base = manifestUrl.replace(/[^/]*$/, "");
  const urls = [rel, parts[parts.length - 1]].map((path) => {
    try {
      return new URL(path, manifestUrl).toString();
    } catch {
      return `${base}${path}`;
    }
  });
  return Array.from(new Set(urls));
}

/** A manifest may not send the client to local files or downgrade it from HTTPS. */
function assertUrlAllowed(url: string, manifestUrl: string): void {
  const scheme = (value: string) => /^([a-z][a-z0-9+.-]*):/i.exec(value)?.[1].toLowerCase();
  const from = scheme(manifestUrl);
  const to = scheme(url);
  if (to === undefined || to === from || to === "https" || (from !== "https" && from !== "http")) {
    return;
  }
  throw new Error(`lexicon: manifest from ${manifestUrl} may not use ${url}`);
}

async function readAtMost(response: Response, limit: number, url: string): Promise<Uint8Array> {
  const chunks: Uint8Array[] = [];
  let length = 0;
  const append = (chunk: Uint8Array) => {
    length += chunk.byteLength;
    if (length > limit) {
      throw new Error(`lexicon: ${url} exceeds the expected size of ${limit} bytes`);
    }
    chunks.push(chunk);
  };
  if (response.body) {
    const reader = response.body.getReader();
    try {
      for (let next = await reader.read(); !next.done; next = await reader.read()) {
        append(next.value);
      }
    } catch (error) {
      void reader.cancel().catch(() => {});
      throw error;
    }
  } else {
    append(new Uint8Array(await response.arrayBuffer()));
  }
  const bytes = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return bytes;
}

async function fetchPack(
  fetchImpl: typeof fetch,
  packId: string,
  urls: string[],
  manifestUrl: string,
  byteLen: number,
): Promise<Uint8Array> {
  let failure: unknown;
  for (const url of urls) {
    assertUrlAllowed(url, manifestUrl);
    let response: Response;
    try {
      response = await fetchImpl(url);
    } catch (error) {
      failure = error;
      continue;
    }
    if (!response.ok) {
      failure = new Error(
        `lexicon: failed to download pack '${packId}' from ${url} (${response.status} ${response.statusText})`,
      );
      continue;
    }
    assertUrlAllowed(response.url || url, manifestUrl);
    return readAtMost(response, byteLen, url);
  }
  throw failure;
}

function withShaQuery(url: string, sha256: string): string {
  try {
    const parsed = new URL(url);
    parsed.searchParams.set("sha256", sha256);
    return parsed.toString();
  } catch {
    const sep = url.includes("?") ? "&" : "?";
    return `${url}${sep}sha256=${encodeURIComponent(sha256)}`;
  }
}

async function computeSha256Hex(bytes: Uint8Array): Promise<string | null> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    return null;
  }
  const view =
    bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength
      ? bytes
      : bytes.slice();
  const digest = await subtle.digest("SHA-256", view as BufferSource);
  const arr = new Uint8Array(digest);
  let hex = "";
  for (let i = 0; i < arr.length; i += 1) {
    hex += arr[i].toString(16).padStart(2, "0");
  }
  return hex;
}

export async function matchesLexiconPackChecksum(
  bytes: Uint8Array,
  expected: string,
  fileSha?: string,
): Promise<boolean> {
  const isV2 = new TextDecoder().decode(bytes.subarray(0, 8)) === "TMLPACK2";
  if (isV2) {
    if (bytes.length < 224) return false;
    const stored = Array.from(bytes.subarray(192, 224), (byte) =>
      byte.toString(16).padStart(2, "0"),
    ).join("");
    if (stored !== expected.toLowerCase()) return false;
    const payload = new Uint8Array(bytes.length - 32);
    payload.set(bytes.subarray(0, 192));
    payload.set(bytes.subarray(224), 192);
    const digest = await computeSha256Hex(payload);
    if (digest !== null && digest !== stored) return false;
  } else {
    const digest = await computeSha256Hex(bytes);
    if (digest !== null && digest !== expected.toLowerCase()) return false;
  }
  return !fileSha || (await computeSha256Hex(bytes)) === fileSha.toLowerCase();
}

async function pruneStaleCacheEntries(
  cache: Cache,
  packUrl: string,
  expectedSha: string,
): Promise<void> {
  if (typeof cache.keys !== "function") {
    return;
  }
  let targetPath: string | null = null;
  try {
    const target = new URL(packUrl);
    targetPath = target.origin + target.pathname;
  } catch {
    targetPath = null;
  }
  const keys = await cache.keys();
  for (const req of keys) {
    const reqUrl = typeof req === "string" ? req : req.url;
    try {
      const parsed = new URL(reqUrl);
      if (targetPath !== null && parsed.origin + parsed.pathname === targetPath) {
        const cachedSha = parsed.searchParams.get("sha256");
        if (cachedSha !== null && cachedSha.toLowerCase() !== expectedSha.toLowerCase()) {
          await cache.delete(req);
        }
      }
    } catch {
      // Ignore unparseable cache keys.
    }
  }
}

function emptyStats(): LexiconStatsResult {
  return {
    pack_count: 0,
    total_entries: 0,
    total_senses: 0,
    total_relations: 0,
    total_bytes: 0,
    packs: [],
    category_counts: {},
    pos_counts: {},
    domain_counts: {},
    region_counts: {},
    register_counts: {},
    has_english_index: false,
  };
}

export async function mountLexiconFromUrl(
  options: MountLexiconOptions = {},
): Promise<MountLexiconResult> {
  const loadPackBytes =
    options.loadLexiconPackBytes ??
    (options.runtime
      ? (_packId: string, bytes: Uint8Array) => options.runtime!.lexicon_load_pack_bytes(bytes)
      : undefined);
  if (!loadPackBytes) {
    throw new Error(
      "lexicon: loadLexiconPackBytes or runtime adapter is required when calling mountLexiconFromUrl",
    );
  }
  const getStats =
    options.getStats ?? (options.runtime ? () => options.runtime!.lexicon_stats() : undefined);

  const fetchImpl = options.fetchFn ?? globalThis.fetch;
  if (typeof fetchImpl !== "function") {
    throw new Error("lexicon: global fetch is unavailable; provide fetchFn in options");
  }

  const manifestUrl = resolveManifestUrl(options);
  options.onProgress?.({
    phase: "manifest",
    completedPacks: 0,
    totalPacks: 0,
  });

  let cache: Cache | undefined;
  if (options.useCache !== false && typeof globalThis.caches !== "undefined") {
    try {
      cache = await globalThis.caches.open(options.cacheName ?? DEFAULT_CACHE_NAME);
    } catch {
      // A disabled cache should not prevent a live install.
    }
  }

  let manifest: LexiconPackManifest;
  let manifestError: string | undefined;
  try {
    const response = await fetchImpl(manifestUrl);
    if (!response.ok) {
      throw new Error(
        `lexicon: failed to fetch manifest from ${manifestUrl} (${response.status} ${response.statusText})`,
      );
    }
    assertUrlAllowed(response.url || manifestUrl, manifestUrl);
    manifest = JSON.parse(
      new TextDecoder().decode(await readAtMost(response, MAX_MANIFEST_BYTES, manifestUrl)),
    ) as LexiconPackManifest;
    if (!Array.isArray(manifest?.packs)) throw new Error("lexicon: invalid pack manifest");
  } catch (error) {
    let cachedManifest: LexiconPackManifest | undefined;
    try {
      const response = await cache?.match(manifestUrl);
      if (response) cachedManifest = (await response.json()) as LexiconPackManifest;
    } catch {
      // Preserve the original request error if offline recovery also fails.
    }
    if (!cachedManifest || !Array.isArray(cachedManifest.packs)) throw error;
    manifest = cachedManifest;
    manifestError = error instanceof Error ? error.message : String(error);
  }
  const selected = filterManifestPacks(manifest, options.profile ?? "open", options.packIds);

  const mountedById = new Map<string, LexiconCompactPackSummary>();
  if (getStats) {
    for (const mounted of getStats().packs ?? []) {
      mountedById.set(mounted.pack_id, mounted);
    }
  }

  const cachedDownloads: { url: string; checksum: string }[] = [];
  let cacheComplete = true;
  const loadedPackIds: string[] = [];
  const skippedPackIds: string[] = [];
  const totalPacks = selected.length;
  let completedPacks = 0;

  for (const entry of selected) {
    const packId = entry.summary.pack_id;
    const expectedSha = entry.summary.checksum_sha256.toLowerCase();
    const totalBytes = entry.summary.byte_len;
    const fileSha = entry.file_sha256;

    const alreadyMounted = mountedById.get(packId);
    if (
      !options.force &&
      alreadyMounted &&
      alreadyMounted.checksum_sha256.toLowerCase() === expectedSha
    ) {
      skippedPackIds.push(packId);
      completedPacks += 1;
      options.onProgress?.({
        phase: "mounting",
        packId,
        completedPacks,
        totalPacks,
        bytesLoaded: totalBytes,
        totalBytes,
        cached: true,
      });
      continue;
    }

    if (!Number.isSafeInteger(totalBytes) || totalBytes <= 0) {
      throw new Error(`lexicon: manifest entry '${packId}' missing byte_len`);
    }
    const packUrls = resolvePackUrls(entry, manifestUrl);
    const packUrl = packUrls[0];
    const cacheUrl = withShaQuery(packUrl, expectedSha);
    let bytes: Uint8Array | undefined;
    let fromCache = false;

    if (cache && !options.force) {
      try {
        const cached = await cache.match(cacheUrl);
        if (cached) {
          const candidate = new Uint8Array(await cached.arrayBuffer());
          if (await matchesLexiconPackChecksum(candidate, expectedSha, fileSha)) {
            bytes = candidate;
            fromCache = true;
          } else {
            await cache.delete(cacheUrl);
          }
        }
      } catch {
        // The download path can recover from cache read and eviction failures.
      }
    }

    if (!bytes) {
      options.onProgress?.({
        phase: "downloading",
        packId,
        completedPacks,
        totalPacks,
        bytesLoaded: 0,
        totalBytes,
        cached: false,
      });
      bytes = await fetchPack(fetchImpl, packId, packUrls, manifestUrl, totalBytes);
      options.onProgress?.({
        phase: "verifying",
        packId,
        completedPacks,
        totalPacks,
        bytesLoaded: bytes.byteLength,
        totalBytes,
        cached: false,
      });
      if (!(await matchesLexiconPackChecksum(bytes, expectedSha, fileSha))) {
        throw new Error(
          `lexicon: SHA-256 mismatch for '${packId}': expected pack checksum ${expectedSha}`,
        );
      }
    }

    options.onProgress?.({
      phase: "mounting",
      packId,
      completedPacks,
      totalPacks,
      bytesLoaded: bytes.byteLength,
      totalBytes,
      cached: fromCache,
    });
    loadPackBytes(packId, bytes);
    if (cache && !fromCache) {
      try {
        await cache.put(cacheUrl, new Response(bytes.slice().buffer, {
          headers: { "Content-Type": "application/octet-stream" },
        }));
        cachedDownloads.push({ url: packUrl, checksum: expectedSha });
      } catch {
        cacheComplete = false;
      }
    }
    loadedPackIds.push(packId);
    completedPacks += 1;
  }

  if (cache && manifestError === undefined && cacheComplete) {
    try {
      await cache.put(manifestUrl, new Response(JSON.stringify(manifest), {
        headers: { "Content-Type": "application/json" },
      }));
      for (const { url, checksum } of cachedDownloads) {
        await pruneStaleCacheEntries(cache, url, checksum);
      }
    } catch {
      // Cache persistence is optional for an otherwise successful install.
    }
  }

  const stats = getStats ? getStats() : emptyStats();
  options.onProgress?.({
    phase: "complete",
    completedPacks,
    totalPacks,
  });

  return {
    loadedPackIds,
    skippedPackIds,
    stats,
    ...(manifestError === undefined ? {} : { manifestError }),
  };
}

export class LexiconPackClient {
  private readonly options: LexiconPackClientOptions;

  constructor(options: LexiconPackClientOptions = {}) {
    this.options = options;
  }

  private resolveStats(): LexiconStatsResult {
    const getStats =
      this.options.getStats ??
      (this.options.runtime ? () => this.options.runtime!.lexicon_stats() : undefined);
    if (!getStats) {
      throw new Error("lexicon: getStats or runtime adapter is required");
    }
    return getStats();
  }

  async loadProfile(
    profile: LexiconProfile = "open",
    overrides: Partial<MountLexiconOptions> = {},
  ): Promise<MountLexiconResult> {
    return mountLexiconFromUrl({
      manifestUrl: this.options.manifestUrl,
      baseUrl: this.options.baseUrl,
      cacheName: this.options.cacheName,
      useCache: this.options.useCache,
      fetchFn: this.options.fetchFn,
      onProgress: this.options.onProgress,
      loadLexiconPackBytes: this.options.loadLexiconPackBytes,
      getStats: this.options.getStats,
      runtime: this.options.runtime,
      ...overrides,
      profile,
    });
  }

  async loadProgressive(
    targetProfile: LexiconProfile = "open",
    overrides: Partial<MountLexiconOptions> = {},
  ): Promise<MountLexiconResult> {
    const first = await this.loadProfile("open-lite", overrides);
    if (targetProfile === "open-lite") {
      return first;
    }
    const second = await this.loadProfile(targetProfile, overrides);
    const loadedPackIds = Array.from(
      new Set([...first.loadedPackIds, ...second.loadedPackIds]),
    );
    const loadedSet = new Set(loadedPackIds);
    const skippedPackIds = Array.from(
      new Set([...first.skippedPackIds, ...second.skippedPackIds]),
    ).filter((id) => !loadedSet.has(id));
    const manifestError = second.manifestError ?? first.manifestError;
    return {
      loadedPackIds,
      skippedPackIds,
      stats: second.stats,
      ...(manifestError === undefined ? {} : { manifestError }),
    };
  }

  unloadTier(tier: LexiconTierFilter | LexiconPackTier): string[] {
    const unload =
      this.options.unloadPack ??
      (this.options.runtime?.lexicon_unload_pack
        ? (id?: string | null) => this.options.runtime!.lexicon_unload_pack!(id ?? null)
        : undefined);
    if (!unload) {
      throw new Error("lexicon: unloadPack or runtime adapter is required");
    }
    const norm = tier.trim().toLowerCase();
    if (norm === "all") {
      const current = this.resolveStats().packs.map((p) => p.pack_id);
      unload(null);
      return current;
    }
    const targetTier: LexiconPackTier =
      norm === "open" || norm === "verified_open"
        ? "verified_open"
        : norm === "local" || norm === "local_historical"
          ? "local_historical"
          : (() => {
              throw new Error(`lexicon: unknown tier '${tier}'`);
            })();
    const matching = this.resolveStats()
      .packs.filter((p) => p.pack_tier === targetTier)
      .map((p) => p.pack_id);
    for (const packId of matching) {
      unload(packId);
    }
    return matching;
  }

  status(): LexiconPackClientStatus {
    const stats = this.resolveStats();
    const packs = stats.packs ?? [];
    return {
      stats,
      loadedPackIds: packs.map((p) => p.pack_id),
      hasOpenPacks: packs.some((p) => p.pack_tier === "verified_open"),
      hasLocalPacks: packs.some((p) => p.pack_tier === "local_historical"),
      hasEnglishIndex: Boolean(stats.has_english_index ?? packs.some((p) => p.has_english_index)),
    };
  }
}

export function createLexiconLoader(runtime: LexiconRuntimeAdapter) {
  class BoundLexiconPackClient extends LexiconPackClient {
    constructor(options: LexiconPackClientOptions = {}) {
      super({ runtime, ...options });
    }
  }
  return {
    mountLexiconFromUrl: (options: MountLexiconOptions = {}) =>
      mountLexiconFromUrl({ runtime, ...options }),
    LexiconPackClient: BoundLexiconPackClient as typeof LexiconPackClient,
  };
}
