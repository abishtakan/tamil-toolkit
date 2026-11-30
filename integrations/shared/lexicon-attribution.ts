import type {
  LexiconWordMeaning,
  LexiconWordSourceRef,
} from "../../bindings/js-wasm/src/api.js";

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function safePermalink(raw: string | undefined): string | null {
  if (!raw) return null;
  try {
    const url = new URL(raw);
    return url.protocol === "https:" || url.protocol === "http:"
      ? url.toString()
      : null;
  } catch {
    return null;
  }
}

export function renderLexiconMeaningRights(
  meaning: Pick<LexiconWordMeaning, "pack_id" | "rights_status">,
): string {
  return [meaning.pack_id, meaning.rights_status].filter(Boolean).map(escapeHtml).join(" · ");
}

export function renderLexiconSourceAttribution(
  sources: readonly LexiconWordSourceRef[],
): string {
  const uniqueSources = Array.from(
    new Map(
      sources.map((source) => [
        [
          source.pack_id,
          source.rights_status,
          source.source_id,
          source.source_locator,
        ].join("\u0000"),
        source,
      ]),
    ).values(),
  );
  if (uniqueSources.length === 0) return "";

  return `
    <details class="dict-source-attribution">
      <summary>Sources and rights (${uniqueSources.length})</summary>
      <ul>
        ${uniqueSources
          .map((source) => {
            const sourceText = [source.source_id, source.source_locator]
              .filter(Boolean)
              .join(" · ");
            const tier = source.pack_tier === "verified_open" ? "Verified open" : "Local historical";
            const permalink = safePermalink(source.permalink);
            const link = permalink
              ? ` · <a href="${escapeHtml(permalink)}" target="_blank" rel="noopener noreferrer">Source link</a>`
              : "";
            return `<li><strong>${escapeHtml(source.pack_id)}</strong> · ${tier} · ${escapeHtml(source.rights_status)}${
              sourceText ? ` · ${escapeHtml(sourceText)}` : ""
            }${link}</li>`;
          })
          .join("")}
      </ul>
    </details>
  `;
}
