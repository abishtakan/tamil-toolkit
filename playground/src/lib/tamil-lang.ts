/**
 * Marks elements whose own text is Tamil with `lang="ta"` (WCAG 3.1.2), in one
 * place for every tool, including results and typed text.
 */
export interface Taggable {
  tagName: string;
  value?: string;
  childNodes: ArrayLike<{ nodeType: number; nodeValue: string | null }>;
  hasAttribute(name: string): boolean;
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

const AUTO = "data-lang-auto";

export function isMostlyTamil(text: string): boolean {
  const tamil = text.match(/[\u0b80-\u0bff]/g)?.length ?? 0;
  return tamil > (text.match(/[A-Za-z]/g)?.length ?? 0);
}

export function tagLanguage(el: Taggable): void {
  if (el.hasAttribute("lang") && !el.hasAttribute(AUTO)) return;
  const text =
    el.tagName === "INPUT" || el.tagName === "TEXTAREA"
      ? (el.value ?? "")
      : Array.from(el.childNodes, (n) => (n.nodeType === 3 ? n.nodeValue : "")).join("");
  if (isMostlyTamil(text)) {
    el.setAttribute("lang", "ta");
    el.setAttribute(AUTO, "");
  } else if (el.hasAttribute(AUTO)) {
    el.removeAttribute("lang");
    el.removeAttribute(AUTO);
  }
}

export function watchTamilText(root: HTMLElement): () => void {
  const tag = (el: Element) => tagLanguage(el as unknown as Taggable);
  const tagTree = (node: Node) => {
    if (node instanceof Element) {
      tag(node);
      node.querySelectorAll("*").forEach(tag);
    }
  };
  // Field values change without DOM mutations, so re-read them after each change.
  let frame = 0;
  const tagFields = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => root.querySelectorAll("input, textarea").forEach(tag));
  };
  const observer = new MutationObserver((records) => {
    for (const record of records) {
      record.addedNodes.forEach(tagTree);
      const target = record.target instanceof Element ? record.target : record.target.parentElement;
      if (target) tag(target);
    }
    tagFields();
  });
  tagTree(root);
  observer.observe(root, { subtree: true, childList: true, characterData: true });
  const events = ["input", "change", "click"] as const;
  events.forEach((name) => root.addEventListener(name, tagFields));
  return () => {
    cancelAnimationFrame(frame);
    observer.disconnect();
    events.forEach((name) => root.removeEventListener(name, tagFields));
  };
}
