// Tabs and their pane trees. A tab is a binary tree of panes (splits); each leaf is one terminal session.
import { create } from "zustand";
import type { SessionId } from "../ipc/commands";

export type TabId = number;
export type SplitDir = "row" | "col";
export type PaneNode =
  | { kind: "leaf"; sessionId: SessionId }
  | { kind: "split"; dir: SplitDir; ratio: number; a: PaneNode; b: PaneNode };

export interface Tab {
  id: TabId;
  root: PaneNode;
  /** The pane that gets keys and pane actions. */
  focus: SessionId;
  /** Per pane: set by the shell (OSC 0/2), else the shell name. */
  titles: Record<SessionId, string>;
  /** Set by the user; wins over the titles. */
  name?: string;
}

// ---- Pure tree operations ------------------------------------------------------------------------------------

export const leaves = (n: PaneNode): SessionId[] => (n.kind === "leaf" ? [n.sessionId] : [...leaves(n.a), ...leaves(n.b)]);

/** Replaces leaf `target` with a split of it and `added` (the new pane goes after: right or below). */
export function splitLeaf(n: PaneNode, target: SessionId, added: SessionId, dir: SplitDir): PaneNode {
  if (n.kind === "leaf") return n.sessionId === target ? { kind: "split", dir, ratio: 0.5, a: n, b: { kind: "leaf", sessionId: added } } : n;
  return { ...n, a: splitLeaf(n.a, target, added, dir), b: splitLeaf(n.b, target, added, dir) };
}

/** Removes leaf `target`; its sibling takes the parent split's place. `null` when the tree was that leaf. */
export function removeLeaf(n: PaneNode, target: SessionId): PaneNode | null {
  if (n.kind === "leaf") return n.sessionId === target ? null : n;
  const a = removeLeaf(n.a, target);
  const b = removeLeaf(n.b, target);
  if (!a) return b;
  if (!b) return a;
  return a === n.a && b === n.b ? n : { ...n, a, b };
}

export const MIN_RATIO = 0.1;
export const MAX_RATIO = 0.9;

/** Sets the ratio of the split at `path` ("" = root, then "a"/"b" per level), clamped so no pane vanishes. */
export function setRatioAt(n: PaneNode, path: string, ratio: number): PaneNode {
  if (n.kind === "leaf") return n;
  if (path === "") return { ...n, ratio: Math.min(MAX_RATIO, Math.max(MIN_RATIO, ratio)) };
  const [head, rest] = [path[0], path.slice(1)];
  return head === "a" ? { ...n, a: setRatioAt(n.a, rest, ratio) } : { ...n, b: setRatioAt(n.b, rest, ratio) };
}

export const tabOf = (tabs: Tab[], sessionId: SessionId) => tabs.find((t) => leaves(t.root).includes(sessionId));

/** The focused pane's session. */
export const sessionOf = (tab: Tab): SessionId => tab.focus;

export const label = (tab: Tab) => tab.name ?? tab.titles[tab.focus] ?? "shell";

// ---- Store ------------------------------------------------------------------------------------------------

interface TabsState {
  tabs: Tab[];
  active: TabId | null;
  renaming: TabId | null;
  add: (sessionId: SessionId, title: string) => TabId;
  /** Adds a tab with a ready-made pane tree (restored layout); focus on its first pane. */
  addTab: (root: PaneNode, titles: Record<SessionId, string>, name?: string) => TabId;
  close: (id: TabId) => void;
  activate: (id: TabId) => void;
  cycle: (delta: 1 | -1) => void;
  move: (id: TabId, toIndex: number) => void;
  moveActive: (delta: 1 | -1) => void;
  rename: (id: TabId, name: string) => void;
  setRenaming: (id: TabId | null) => void;
  setTitle: (sessionId: SessionId, title: string) => void;
  /** Splits the active tab's focused pane; the new pane gets the focus. */
  split: (added: SessionId, title: string, dir: SplitDir) => void;
  /** Removes a pane; a tab left without panes is closed. */
  closePane: (sessionId: SessionId) => void;
  focusPane: (sessionId: SessionId) => void;
  cycleFocus: (delta: 1 | -1) => void;
  setRatio: (tabId: TabId, path: string, ratio: number) => void;
}

let nextId = 1;

const mapTab = (tabs: Tab[], id: TabId | undefined, f: (t: Tab) => Tab) => tabs.map((t) => (t.id === id ? f(t) : t));

export const useTabs = create<TabsState>()((set, get) => ({
  tabs: [],
  active: null,
  renaming: null,

  add: (sessionId, title) => get().addTab({ kind: "leaf", sessionId }, { [sessionId]: title }),

  addTab: (root, titles, name) => {
    const id = nextId++;
    const tab: Tab = { id, root, focus: leaves(root)[0] ?? -1, titles };
    if (name !== undefined) tab.name = name;
    set((s) => ({ tabs: [...s.tabs, tab], active: id }));
    return id;
  },

  close: (id) =>
    set((s) => {
      const i = s.tabs.findIndex((t) => t.id === id);
      if (i < 0) return s;
      const tabs = s.tabs.filter((t) => t.id !== id);
      // Closing the active tab focuses its right neighbour, else the left one.
      const active = s.active !== id ? s.active : (tabs[i] ?? tabs[i - 1])?.id ?? null;
      return { tabs, active, renaming: s.renaming === id ? null : s.renaming };
    }),

  activate: (id) => set({ active: id }),

  cycle: (delta) => {
    const { tabs, active } = get();
    if (tabs.length === 0) return;
    const i = tabs.findIndex((t) => t.id === active);
    set({ active: tabs[(i + delta + tabs.length) % tabs.length]?.id ?? null });
  },

  move: (id, toIndex) =>
    set((s) => {
      const from = s.tabs.findIndex((t) => t.id === id);
      if (from < 0) return s;
      const tabs = [...s.tabs];
      const [tab] = tabs.splice(from, 1);
      if (tab) tabs.splice(Math.max(0, Math.min(toIndex, tabs.length)), 0, tab);
      return { tabs };
    }),

  moveActive: (delta) => {
    const { tabs, active, move } = get();
    const i = tabs.findIndex((t) => t.id === active);
    if (i >= 0 && active !== null) move(active, i + delta);
  },

  rename: (id, name) =>
    set((s) => ({
      tabs: mapTab(s.tabs, id, (t) => {
        const renamed: Tab = { id: t.id, root: t.root, focus: t.focus, titles: t.titles };
        if (name.trim()) renamed.name = name.trim(); // empty name restores the shell title
        return renamed;
      }),
      renaming: null,
    })),

  setRenaming: (id) => set({ renaming: id }),

  setTitle: (sessionId, title) =>
    set((s) => ({ tabs: mapTab(s.tabs, tabOf(s.tabs, sessionId)?.id, (t) => ({ ...t, titles: { ...t.titles, [sessionId]: title } })) })),

  split: (added, title, dir) =>
    set((s) => ({
      tabs: mapTab(s.tabs, s.active ?? undefined, (t) => ({
        ...t,
        root: splitLeaf(t.root, t.focus, added, dir),
        focus: added,
        titles: { ...t.titles, [added]: title },
      })),
    })),

  closePane: (sessionId) => {
    const tab = tabOf(get().tabs, sessionId);
    if (!tab) return;
    const root = removeLeaf(tab.root, sessionId);
    if (!root) return get().close(tab.id);
    const titles = Object.fromEntries(Object.entries(tab.titles).filter(([id]) => Number(id) !== sessionId));
    const remaining = leaves(root);
    // Closing the focused pane moves the focus to the previous pane in reading order (else the first one).
    const focus = tab.focus === sessionId ? (remaining[Math.max(0, leaves(tab.root).indexOf(sessionId) - 1)] ?? remaining[0] ?? sessionId) : tab.focus;
    set((s) => ({ tabs: mapTab(s.tabs, tab.id, (t) => ({ ...t, root, focus, titles })) }));
  },

  focusPane: (sessionId) => {
    const tab = tabOf(get().tabs, sessionId);
    if (tab) set((s) => ({ active: tab.id, tabs: mapTab(s.tabs, tab.id, (t) => ({ ...t, focus: sessionId })) }));
  },

  cycleFocus: (delta) => {
    const { tabs, active } = get();
    const tab = tabs.find((t) => t.id === active);
    if (!tab) return;
    const all = leaves(tab.root);
    const next = all[(all.indexOf(tab.focus) + delta + all.length) % all.length];
    if (next !== undefined) get().focusPane(next);
  },

  setRatio: (tabId, path, ratio) => set((s) => ({ tabs: mapTab(s.tabs, tabId, (t) => ({ ...t, root: setRatioAt(t.root, path, ratio) })) })),
}));
