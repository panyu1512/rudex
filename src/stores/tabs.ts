// Tabs and their pane trees. In F2 every tab is a single leaf; splits only add UI on top of this model.
import { create } from "zustand";
import type { SessionId } from "../ipc/commands";

export type TabId = number;
export type PaneNode =
  | { kind: "leaf"; sessionId: SessionId }
  | { kind: "split"; dir: "row" | "col"; ratio: number; a: PaneNode; b: PaneNode };

export interface Tab {
  id: TabId;
  root: PaneNode;
  /** Set by the shell (OSC 0/2), else the shell name. */
  title: string;
  /** Set by the user; wins over `title`. */
  name?: string;
}

interface TabsState {
  tabs: Tab[];
  active: TabId | null;
  renaming: TabId | null;
  add: (sessionId: SessionId, title: string) => TabId;
  close: (id: TabId) => void;
  activate: (id: TabId) => void;
  cycle: (delta: 1 | -1) => void;
  move: (id: TabId, toIndex: number) => void;
  moveActive: (delta: 1 | -1) => void;
  rename: (id: TabId, name: string) => void;
  setRenaming: (id: TabId | null) => void;
  setTitle: (sessionId: SessionId, title: string) => void;
}

let nextId = 1;

export const sessionOf = (tab: Tab): SessionId => {
  let node = tab.root;
  while (node.kind === "split") node = node.a; // shortcut: first leaf; splits (v1) will track the focused pane
  return node.sessionId;
};

export const label = (tab: Tab) => tab.name ?? tab.title;

export const useTabs = create<TabsState>()((set, get) => ({
  tabs: [],
  active: null,
  renaming: null,

  add: (sessionId, title) => {
    const id = nextId++;
    set((s) => ({ tabs: [...s.tabs, { id, root: { kind: "leaf", sessionId }, title }], active: id }));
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
      tabs: s.tabs.map((t) => {
        if (t.id !== id) return t;
        const renamed: Tab = { id: t.id, root: t.root, title: t.title };
        if (name.trim()) renamed.name = name.trim(); // empty name restores the shell title
        return renamed;
      }),
      renaming: null,
    })),

  setRenaming: (id) => set({ renaming: id }),

  setTitle: (sessionId, title) =>
    set((s) => ({ tabs: s.tabs.map((t) => (sessionOf(t) === sessionId ? { ...t, title } : t)) })),
}));
