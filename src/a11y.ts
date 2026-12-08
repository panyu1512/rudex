// Screen reader support outside xterm: a polite live region for short announcements, and keyboard helpers.
import { type Block, describe } from "./terminal/blocks";

let region: HTMLElement | null = null;

/** Speaks `text` through screen readers without moving focus or showing anything. */
export function announce(text: string): void {
  if (!region) {
    region = document.createElement("div");
    region.className = "sr-only";
    region.setAttribute("aria-live", "polite");
    region.setAttribute("role", "status");
    document.body.appendChild(region);
  }
  region.textContent = ""; // re-announce identical text
  const el = region;
  requestAnimationFrame(() => (el.textContent = text));
}

/** "git push · exit 1 · 2.3 s · ~/src" */
export const blockAnnouncement = (b: Block, home?: string) => [b.command ?? "command", describe(b, home)].filter(Boolean).join(" · ");

/** WAI-ARIA tabs: the tab index an arrow/Home/End key moves to (wrapping), or undefined for other keys. */
export function nextTabIndex(key: string, index: number, count: number): number | undefined {
  if (count === 0) return undefined;
  switch (key) {
    case "ArrowRight": return (index + 1) % count;
    case "ArrowLeft": return (index - 1 + count) % count;
    case "Home": return 0;
    case "End": return count - 1;
    default: return undefined;
  }
}
