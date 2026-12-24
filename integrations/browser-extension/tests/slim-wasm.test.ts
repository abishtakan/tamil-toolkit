import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
// @ts-expect-error A build script without type declarations.
import { assertFreshSlimWasm, engineSourceHash, prepareSlimWasm } from "../../shared/prepare-slim-wasm.mjs";

let dir: string;
beforeEach(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "slim-wasm-"));
});
afterEach(() => fs.rmSync(dir, { recursive: true, force: true }));

const write = (rel: string, text: string): void => {
  const file = path.join(dir, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
};

describe("Slim WASM cache", () => {
  it("changes its key with any compiled source and ignores what the build leaves out", () => {
    for (const file of [
      "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "bindings/js-wasm/Cargo.toml",
      "bindings/js-wasm/src/lib.rs", "crates/a/src/lib.rs", "crates/a/lexicon/a.toml", "lexicon/a.toml",
      "integrations/shared/prepare-slim-wasm.mjs",
    ]) write(file, "1");
    const before = engineSourceHash(dir);
    write("crates/a/tests/a.rs", "1");
    write("lexicon/dictionary/big.csv", "1");
    write("lexicon/packs/regional/big.csv", "1");
    expect(engineSourceHash(dir)).toBe(before);
    for (const file of ["crates/a/src/lib.rs", "crates/a/lexicon/a.toml", "Cargo.lock"]) {
      write(file, "2");
      expect(engineSourceHash(dir)).not.toBe(before);
      write(file, "1");
    }
    write("crates/a/src/extra.rs", "1");
    expect(engineSourceHash(dir)).not.toBe(before);
  });

  it("refuses an engine built from other sources, and reuses one built from these", () => {
    write("tamil_toolkit_bg.wasm", "wasm");
    write("tamil_toolkit.js", "js");
    expect(() => assertFreshSlimWasm(dir)).toThrow(/older than its sources/);
    write("engine-sources.sha256", `${"0".repeat(64)}\n`);
    expect(() => assertFreshSlimWasm(dir)).toThrow(/older than its sources/);
    write("engine-sources.sha256", `${engineSourceHash()}\n`);
    expect(() => assertFreshSlimWasm(dir)).not.toThrow();
    expect(prepareSlimWasm({ outDir: dir })).toMatchObject({ cached: true });
  });
});
