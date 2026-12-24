import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import * as api from "../src/index.js";

const golden = fileURLToPath(new URL("../../../tests/golden/", import.meta.url));
const source = fileURLToPath(new URL("../src/index.js", import.meta.url)).replaceAll("\\", "/");
const tsc = fileURLToPath(new URL("../node_modules/typescript/bin/tsc", import.meta.url));

/** The structure of a value: enough to tell which rows add a type to check. */
function shape(value: unknown): string {
  if (Array.isArray(value)) return `[${[...new Set(value.map(shape))].sort().join()}]`;
  if (value !== null && typeof value === "object") {
    const fields = Object.entries(value).map(([key, item]) => `${key}:${shape(item)}`);
    return `{${fields.sort().join()}}`;
  }
  // Short strings may be members of a declared union, so each one counts.
  return typeof value === "string" && value.length < 40 ? JSON.stringify(value) : typeof value;
}

/** Convenience method for a dispatcher operation, if the package exports one. */
function method(op: string): string | undefined {
  const camel = op.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());
  return [op, camel].find((name) => typeof (api as Record<string, unknown>)[name] === "function");
}

test("golden outputs satisfy the declared result types", () => {
  const checks: string[] = [];
  const operations = new Set<string>();
  const seen = new Map<string, Set<string>>();
  for (const file of readdirSync(golden).filter((name) => name.endsWith(".jsonl"))) {
    for (const line of readFileSync(join(golden, file), "utf8").split("\n")) {
      if (!line.trim()) continue;
      const row = JSON.parse(line);
      const name = method(row.op);
      if (!name || row.expected === undefined) continue;
      operations.add(name);
      const shapes = seen.get(name) ?? new Set();
      seen.set(name, shapes);
      const key = shape(row.expected);
      if (shapes.size === 25 || shapes.has(key)) continue;
      shapes.add(key);
      checks.push(
        `export const ${row.id.replace(/\W/g, "_")}: ReturnType<typeof api.${name}> = ${JSON.stringify(row.expected)};`,
      );
    }
  }
  expect(operations.size).toBeGreaterThan(130);

  const directory = mkdtempSync(join(tmpdir(), "tamil-golden-types-"));
  try {
    const file = join(directory, "golden.mts");
    writeFileSync(file, `import * as api from ${JSON.stringify(source)};\n${checks.join("\n")}\n`);
    const options = ["--ignoreConfig", "--noEmit", "--strict", "--skipLibCheck", "--target", "ES2022"];
    const result = spawnSync(
      process.execPath,
      [tsc, ...options, "--module", "NodeNext", "--types", "node", file],
      { cwd: fileURLToPath(new URL("..", import.meta.url)), encoding: "utf8" },
    );
    expect(result.stdout + result.stderr).toBe("");
    expect(result.status).toBe(0);
  } finally {
    rmSync(directory, { recursive: true });
  }
}, 60_000);
