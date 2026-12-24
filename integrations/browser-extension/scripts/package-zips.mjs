import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { assertFreshSlimWasm } from "../../shared/prepare-slim-wasm.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extDir = path.resolve(__dirname, "..");
const repoRoot = path.resolve(extDir, "..", "..");
const distDir = path.join(extDir, "dist");
const MAX_ZIP_BYTES = 2 * 1024 * 1024; // 2 MiB strict budget (SC-005)

function createZip(sourceDir, outZip) {
  if (fs.existsSync(outZip)) fs.unlinkSync(outZip);
  const py = [
    "import pathlib, zipfile, sys",
    "src = pathlib.Path(sys.argv[1])",
    "out = pathlib.Path(sys.argv[2])",
    "with zipfile.ZipFile(out, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:",
    "    for p in sorted(src.rglob('*')):",
    "        if p.is_file():",
    "            zf.write(p, p.relative_to(src).as_posix())",
  ].join("\n");
  const res = spawnSync("uv", ["run", "--locked", "python", "-", sourceDir, outZip], {
    cwd: repoRoot,
    input: py,
    encoding: "utf8",
    stdio: ["pipe", "inherit", "inherit"],
    shell: false,
  });
  if (res.status !== 0) {
    throw new Error(`Failed to create archive ${outZip}`);
  }
  return fs.statSync(outZip).size;
}

const chromeDir = path.join(distDir, "chrome");
const firefoxDir = path.join(distDir, "firefox");
if (!fs.existsSync(chromeDir) || !fs.existsSync(firefoxDir)) {
  console.error("[package-zips] Run `pnpm --filter tamil-browser-extension build` before packaging.");
  process.exit(1);
}

// A package must carry the engine that the current sources build.
const wasmDir = path.join(extDir, "src", "wasm");
assertFreshSlimWasm(wasmDir);
const engine = fs.readFileSync(path.join(wasmDir, "tamil_toolkit_bg.wasm"));
for (const dir of [chromeDir, firefoxDir]) {
  const packed = fs.readdirSync(path.join(dir, "assets")).filter((name) => name.endsWith(".wasm"));
  if (packed.length !== 1 || !fs.readFileSync(path.join(dir, "assets", packed[0])).equals(engine)) {
    console.error(`[package-zips] ${dir} holds an outdated WASM engine. Run the build again.`);
    process.exit(1);
  }
}

const chromeZip = path.join(distDir, "tamil-toolkit-chrome.zip");
const firefoxZip = path.join(distDir, "tamil-toolkit-firefox.zip");

const chromeBytes = createZip(chromeDir, chromeZip);
const firefoxBytes = createZip(firefoxDir, firefoxZip);

console.log(`[package-zips] Chrome ZIP:  ${(chromeBytes / 1024).toFixed(1)} KiB -> ${chromeZip}`);
console.log(`[package-zips] Firefox ZIP: ${(firefoxBytes / 1024).toFixed(1)} KiB -> ${firefoxZip}`);

if (chromeBytes > MAX_ZIP_BYTES || firefoxBytes > MAX_ZIP_BYTES) {
  console.error("[package-zips] ERROR: Extension package exceeded the 2 MiB size limit!");
  process.exit(1);
}

// AMO reviewers rebuild the add-on from this archive, so it holds the workspace files that build
// needs: the engine, the binding, the extension, and the manifests the lockfiles cover.
const AMO_SOURCES = [
  "package.json",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "Cargo.toml",
  "Cargo.lock",
  "rust-toolchain.toml",
  "LICENSE",
  "NOTICE",
  "THIRD_PARTY_NOTICES.md",
  "crates",
  ":(glob)lexicon/*.toml",
  "bindings/js-wasm",
  "bindings/python/Cargo.toml",
  "bindings/python/src",
  "bindings/dart-flutter/rust",
  "playground/package.json",
  "integrations/office-word-addin/package.json",
  "integrations/shared",
  "integrations/browser-extension",
  ":(exclude,glob)crates/*/tests/**",
];
const listed = spawnSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", ...AMO_SOURCES], {
  cwd: repoRoot,
  encoding: "utf8",
  maxBuffer: 16 * 1024 * 1024,
});
if (listed.status !== 0) throw new Error(`git ls-files failed: ${listed.stderr}`);

const amoStageDir = path.join(distDir, "_amo_source_stage");
fs.rmSync(amoStageDir, { recursive: true, force: true });
for (const rel of listed.stdout.split("\0")) {
  const file = path.join(repoRoot, rel);
  if (rel && fs.existsSync(file)) fs.cpSync(file, path.join(amoStageDir, rel));
}
fs.writeFileSync(
  path.join(amoStageDir, "BUILD_AMO.sh"),
  `#!/usr/bin/env bash
# Rebuilds the Firefox add-on. Needs Node.js 24, pnpm 11.5.0 and rustup, which installs the
# compiler named in rust-toolchain.toml.
# Output: integrations/browser-extension/dist/firefox/
set -euo pipefail
cd "$(dirname "$0")"
pnpm install --frozen-lockfile
pnpm --filter tamil-browser-extension prepare-wasm
pnpm --filter tamil-browser-extension build:firefox
`,
  "utf8"
);

const amoZip = path.join(distDir, "tamil-toolkit-firefox-source.zip");
const amoBytes = createZip(amoStageDir, amoZip);
fs.rmSync(amoStageDir, { recursive: true, force: true });
console.log(`[package-zips] AMO source:  ${(amoBytes / 1024).toFixed(1)} KiB -> ${amoZip}`);
