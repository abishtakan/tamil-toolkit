import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const SRC = fileURLToPath(new URL("../", import.meta.url));

export function sourceFiles(dir = SRC): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir.replace(/[\\/]$/, "")}/${entry.name}`;
    if (entry.isDirectory()) return entry.name === "tests" ? [] : sourceFiles(path);
    return /\.tsx?$/.test(entry.name) ? [path] : [];
  });
}

export interface OpenTag {
  file: string;
  line: number;
  name: string;
  attrs: string;
  insideLabel: boolean;
  source: string;
}

/** Opening JSX tags with their attribute text; braces and quotes are balanced. */
export function openTags(path: string, names: readonly string[]): OpenTag[] {
  const source = readFileSync(path, "utf-8");
  const tags: OpenTag[] = [];
  const pattern = new RegExp(`<(${names.join("|")})(?=[\\s/>])`, "g");
  for (const match of source.matchAll(pattern)) {
    let depth = 0;
    let quote = "";
    let end = match.index + match[0].length;
    for (; end < source.length; end++) {
      const ch = source[end];
      if (quote) {
        if (ch === quote) quote = "";
      } else if (ch === '"' || ch === "'" || ch === "`") quote = ch;
      else if (ch === "{") depth++;
      else if (ch === "}") depth--;
      else if (ch === ">" && depth === 0) break;
    }
    const before = source.slice(0, match.index);
    const opened = before.match(/<label(?=[\s>])/g)?.length ?? 0;
    const closed = before.match(/<\/label>/g)?.length ?? 0;
    tags.push({
      file: path.slice(SRC.length),
      line: before.split("\n").length,
      name: match[1],
      attrs: source.slice(match.index + match[0].length, end),
      insideLabel: opened > closed,
      source,
    });
  }
  return tags;
}
