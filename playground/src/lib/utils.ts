import { type ClassValue, clsx } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}

export function formatExecutionTime(ms: number): string {
  if (ms < 1) {
    return "< 1 ms";
  }
  return `${ms.toFixed(1)} ms`;
}

/** Escapes user text for the `text/html` clipboard payload. */
export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}
