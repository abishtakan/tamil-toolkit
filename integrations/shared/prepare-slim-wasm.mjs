import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..", "..");
const wasmCrateDir = path.join(repoRoot, "bindings", "js-wasm");

/** Everything the slim build compiles. A change in any of it makes a built engine stale. */
const ENGINE_SOURCES = [
  "Cargo.toml",
  "Cargo.lock",
  "rust-toolchain.toml",
  "bindings/js-wasm/Cargo.toml",
  "bindings/js-wasm/src",
  "crates",
  "lexicon",
  "integrations/shared/prepare-slim-wasm.mjs",
];
/** Folders the default features do not compile. The dictionary and packs are optional features. */
const NOT_COMPILED = new Set(["target", "tests", "dictionary", "packs"]);
const STAMP_FILE = "engine-sources.sha256";

export function engineSourceHash(root = repoRoot) {
  const hash = createHash("sha256");
  const add = (rel) => {
    const file = path.join(root, rel);
    if (fs.statSync(file).isDirectory()) {
      for (const name of fs.readdirSync(file).sort()) {
        if (!NOT_COMPILED.has(name)) add(`${rel}/${name}`);
      }
      return;
    }
    const bytes = fs.readFileSync(file);
    hash.update(`${rel}\0${bytes.length}\0`).update(bytes);
  };
  ENGINE_SOURCES.forEach(add);
  return hash.digest("hex");
}

function isFresh(outDir, sourceHash) {
  const read = (name) => path.join(outDir, name);
  return (
    fs.existsSync(read("tamil_toolkit_bg.wasm")) &&
    fs.existsSync(read("tamil_toolkit.js")) &&
    fs.existsSync(read(STAMP_FILE)) &&
    fs.readFileSync(read(STAMP_FILE), "utf8").trim() === sourceHash
  );
}

/** Throws unless the engine in `outDir` was built from the sources as they are now. */
export function assertFreshSlimWasm(outDir, sourceHash = engineSourceHash()) {
  if (!isFresh(path.resolve(outDir), sourceHash)) {
    throw new Error(`The WASM engine in ${outDir} is missing or older than its sources. Run prepare-wasm first.`);
  }
}

export function prepareSlimWasm({ outDir, label = "integration", force = false }) {
  if (!outDir) {
    throw new Error("prepareSlimWasm requires an outDir path.");
  }

  const resolvedOutDir = path.resolve(outDir);
  const wasmFile = path.join(resolvedOutDir, "tamil_toolkit_bg.wasm");
  const jsFile = path.join(resolvedOutDir, "tamil_toolkit.js");

  // Taken before the build, so that an edit made during it leaves the result marked as stale.
  const sourceHash = engineSourceHash();
  if (!force && isFresh(resolvedOutDir, sourceHash)) {
    const sizeKb = (fs.statSync(wasmFile).size / 1024).toFixed(1);
    console.log(`[prepare-wasm] Using cached slim WASM (${sizeKb} KiB): ${wasmFile}`);
    return { wasmFile, jsFile, cached: true };
  }

  fs.mkdirSync(resolvedOutDir, { recursive: true });
  const stampFile = path.join(resolvedOutDir, STAMP_FILE);
  fs.rmSync(stampFile, { force: true });
  console.log(`[prepare-wasm] Building slim Apache-2.0 default-profile WASM for ${label}...`);

  const cargoBin = path.join(process.env.USERPROFILE || process.env.HOME || "", ".cargo", "bin");
  const env = {
    ...process.env,
    // Store packages have a 2 MiB budget, so optimise for size across crates and drop symbol names.
    CARGO_PROFILE_RELEASE_OPT_LEVEL: "s",
    CARGO_PROFILE_RELEASE_LTO: "fat",
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "1",
    CARGO_PROFILE_RELEASE_STRIP: "symbols",
    PATH: cargoBin ? `${cargoBin}${path.delimiter}${process.env.PATH || ""}` : process.env.PATH,
  };

  const isWin = process.platform === "win32";
  const wasmPackCmd = isWin ? "pnpm.cmd" : "pnpm";
  const args = [
    "--filter",
    "tamil-toolkit",
    "exec",
    "wasm-pack",
    "build",
    wasmCrateDir,
    "--target",
    "web",
    "--release",
    "--out-name",
    "tamil_toolkit",
    "--out-dir",
    resolvedOutDir,
  ];

  const res = spawnSync(wasmPackCmd, args, {
    cwd: repoRoot,
    env,
    stdio: "inherit",
    shell: isWin,
  });

  if (res.error) {
    throw new Error(`Failed to invoke wasm-pack: ${res.error.message}`);
  }
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }

  const genGitignore = path.join(resolvedOutDir, ".gitignore");
  if (fs.existsSync(genGitignore)) {
    fs.unlinkSync(genGitignore);
  }

  fs.writeFileSync(stampFile, `${sourceHash}\n`);

  const sizeKb = (fs.statSync(wasmFile).size / 1024).toFixed(1);
  console.log(`[prepare-wasm] Built slim WASM (${sizeKb} KiB) -> ${resolvedOutDir}`);
  return { wasmFile, jsFile, cached: false };
}

// Allow direct CLI invocation: node integrations/shared/prepare-slim-wasm.mjs --out-dir <path> [--label <name>] [--force]
const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const outIdx = process.argv.indexOf("--out-dir");
  const labelIdx = process.argv.indexOf("--label");
  const outDir = outIdx >= 0 ? process.argv[outIdx + 1] : undefined;
  const label = labelIdx >= 0 ? process.argv[labelIdx + 1] : "integration";
  const force = process.argv.includes("--force");
  if (!outDir) {
    console.error("Usage: node prepare-slim-wasm.mjs --out-dir <path> [--label <name>] [--force]");
    process.exit(1);
  }
  prepareSlimWasm({ outDir, label, force });
}
