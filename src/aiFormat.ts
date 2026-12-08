// Formatting for the AI usage panel.
import type { Tokens } from "./ipc/bindings/Tokens";

const usd = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 2 });
const compactFmt = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });

/** `$12.34`; `≥ $12.34` when some usage has no price (the figure is a lower bound). */
export const money = (n: number, partial = false) => `${partial ? "≥ " : ""}${usd.format(n)}`;

export const compact = (n: number) => compactFmt.format(n);

export const totalTokens = (t: Tokens) => t.input + t.output + t.cacheWrite5m + t.cacheWrite1h + t.cacheRead;

/** Last path segment: `/home/me/src/rudex` → `rudex`. */
export const projectName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? (path || "unknown");

/** `2 h 13 min`, `45 min`, `0 min`. */
export function duration(ms: number): string {
  const minutes = Math.max(0, Math.round(ms / 60_000));
  const h = Math.floor(minutes / 60);
  return h > 0 ? `${h} h ${minutes % 60} min` : `${minutes} min`;
}

/** Whether a `#rrggbb` background is dark (relative luminance below 0.4). */
export function isDark(hex: string): boolean {
  const v = /^#([0-9a-f]{6})$/i.exec(hex)?.[1];
  if (!v) return true;
  const [r, g, b] = [0, 2, 4].map((i) => {
    const c = Number.parseInt(v.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.4;
}
