// Saved window layout: tabs, their pane trees and each pane's directory (no scrollback). Rust stores the JSON and
// reads only `startupCwd`, to start the prespawned shell there.
import type { SessionId } from "./ipc/commands";
import { MAX_RATIO, MIN_RATIO, type PaneNode, type SplitDir, type Tab, type TabId } from "./stores/tabs";

export type SavedPane = { kind: "leaf"; cwd?: string } | { kind: "split"; dir: SplitDir; ratio: number; a: SavedPane; b: SavedPane };
export interface SavedTab {
  name?: string;
  root: SavedPane;
}
export interface SavedLayout {
  version: 1;
  /** First pane of the first tab: where Rust prespawns the shell. */
  startupCwd?: string;
  tabs: SavedTab[];
  active: number;
}

/** A corrupt or edited file must not spawn hundreds of shells. */
export const MAX_PANES = 32;

export function snapshot(tabs: Tab[], active: TabId | null, cwdOf: (id: SessionId) => string | undefined): SavedLayout {
  const save = (n: PaneNode): SavedPane => {
    if (n.kind === "split") return { kind: "split", dir: n.dir, ratio: n.ratio, a: save(n.a), b: save(n.b) };
    const cwd = cwdOf(n.sessionId);
    return cwd === undefined ? { kind: "leaf" } : { kind: "leaf", cwd };
  };
  const saved = tabs.map((t): SavedTab => (t.name === undefined ? { root: save(t.root) } : { name: t.name, root: save(t.root) }));
  const layout: SavedLayout = { version: 1, tabs: saved, active: Math.max(0, tabs.findIndex((t) => t.id === active)) };
  const first = saved[0] && firstLeaf(saved[0].root).cwd;
  if (first !== undefined) layout.startupCwd = first;
  return layout;
}

const firstLeaf = (n: SavedPane): { cwd?: string } => (n.kind === "leaf" ? n : firstLeaf(n.a));

/** Parses and validates a saved layout; anything unexpected gives `null` (start fresh). */
export function parseLayout(json: string | null): SavedLayout | null {
  if (!json) return null;
  let data: unknown;
  try {
    data = JSON.parse(json);
  } catch {
    return null;
  }
  if (!isObject(data) || data.version !== 1 || !Array.isArray(data.tabs) || data.tabs.length === 0) return null;
  let panes = 0;
  const pane = (v: unknown): SavedPane | null => {
    if (!isObject(v)) return null;
    if (v.kind === "leaf") {
      if (++panes > MAX_PANES) return null;
      return typeof v.cwd === "string" ? { kind: "leaf", cwd: v.cwd } : { kind: "leaf" };
    }
    if (v.kind !== "split" || (v.dir !== "row" && v.dir !== "col") || typeof v.ratio !== "number") return null;
    const a = pane(v.a);
    const b = pane(v.b);
    const ratio = Math.min(MAX_RATIO, Math.max(MIN_RATIO, v.ratio));
    return a && b ? { kind: "split", dir: v.dir, ratio, a, b } : null;
  };
  const tabs: SavedTab[] = [];
  for (const t of data.tabs) {
    if (!isObject(t)) return null;
    const root = pane(t.root);
    if (!root) return null;
    tabs.push(typeof t.name === "string" ? { name: t.name, root } : { root });
  }
  const active = typeof data.active === "number" && data.active >= 0 && data.active < tabs.length ? data.active : 0;
  const layout: SavedLayout = { version: 1, tabs, active };
  if (typeof data.startupCwd === "string") layout.startupCwd = data.startupCwd;
  return layout;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** Recreates a pane tree, creating one session per leaf in reading order. */
export async function buildTree(
  saved: SavedPane,
  create: (cwd: string | undefined) => Promise<{ id: SessionId; title: string }>,
): Promise<{ root: PaneNode; titles: Record<SessionId, string> }> {
  const titles: Record<SessionId, string> = {};
  const build = async (n: SavedPane): Promise<PaneNode> => {
    if (n.kind === "leaf") {
      const { id, title } = await create(n.cwd);
      titles[id] = title;
      return { kind: "leaf", sessionId: id };
    }
    const a = await build(n.a); // sequential: keeps creation order (the first leaf takes the prespawned shell)
    const b = await build(n.b);
    return { kind: "split", dir: n.dir, ratio: n.ratio, a, b };
  };
  return { root: await build(saved), titles };
}
