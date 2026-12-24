import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { SRC } from "./tsx-scan";

type Rule = { source: string; headers: { key: string; value: string }[] };
const rules: Rule[] = JSON.parse(readFileSync(`${SRC}../vercel.json`, "utf-8")).headers;
const headersFor = (source: string) =>
  Object.fromEntries((rules.find((r) => r.source === source)?.headers ?? []).map((h) => [h.key, h.value]));

describe("deployment headers", () => {
  it("hardens every response", () => {
    const all = headersFor("/(.*)");
    const csp = all["Content-Security-Policy"];
    expect(csp).toContain("script-src 'self' 'wasm-unsafe-eval';");
    expect(csp).toContain("frame-ancestors 'none'");
    expect(csp).toContain("object-src 'none'");
    expect(all["X-Content-Type-Options"]).toBe("nosniff");
    expect(all["Referrer-Policy"]).toBe("strict-origin-when-cross-origin");
    expect(all["Permissions-Policy"]).toContain("geolocation=(self)");
  });

  it("shares only the lexicon packs across origins", () => {
    const cors = rules.filter((r) => r.headers.some((h) => h.key === "Access-Control-Allow-Origin"));
    expect(cors.map((r) => r.source)).toEqual(["/lexicon-packs/(.*)"]);
  });
});
