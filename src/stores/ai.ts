// AI usage: the latest dashboard from Rust, the details overlay, and the session of the `claude` running in the
// focused pane (RF-10). Refreshed on `ai-updated`, on focus changes and when a block starts or ends.
import { create } from "zustand";
import type { Dashboard } from "../ipc/bindings/Dashboard";
import type { SessionSummary } from "../ipc/bindings/SessionSummary";
import * as ipc from "../ipc/commands";
import * as registry from "../terminal/registry";
import { isClaudeCommand } from "../terminal/blocks";
import { sessionOf, useTabs } from "./tabs";

interface AiState {
  open: boolean;
  data: Dashboard | null;
  /** Usage of the Claude Code session running in the focused pane, if any. */
  session: SessionSummary | null;
  error: string | null;
  /** The provider shown in the bar and the details (`null`: all of them together). */
  view: string | null;
  setView: (view: string | null) => void;
  toggle: () => void;
  refresh: () => Promise<void>;
}

/** The focused pane's running `claude`: where and when it started. */
function focusedClaude(): { cwd: string; since: number } | null {
  const { tabs, active } = useTabs.getState();
  const tab = tabs.find((t) => t.id === active);
  const entry = tab && registry.get(sessionOf(tab));
  const block = entry?.blocks.blocks.at(-1);
  if (!entry || block?.state !== "running" || !block.command || !isClaudeCommand(block.command)) return null;
  const cwd = block.cwd ?? entry.blocks.cwd;
  return cwd && block.startedAt !== undefined ? { cwd, since: block.startedAt } : null;
}

export const useAi = create<AiState>()((set, get) => ({
  open: false,
  data: null,
  session: null,
  error: null,
  view: "claude-code",
  setView: (view) => {
    set({ view });
    void get().refresh();
  },
  toggle: () => {
    const open = !get().open;
    set({ open });
    if (open) void get().refresh();
  },
  refresh: async () => {
    try {
      const claude = focusedClaude();
      const view = get().view;
      const [data, session] = await Promise.all([ipc.aiDashboard(view), claude ? ipc.aiSession(claude.cwd, claude.since) : null]);
      // The chosen provider has no usage (e.g. only opencode is used): show the first one that does.
      const first = data.providers[0]?.name;
      if (view !== null && first !== undefined && !data.providers.some((p) => p.name === view)) return get().setView(first);
      set({ data, session, error: null });
    } catch (e) {
      set({ error: String(e) });
    }
  },
}));

let timer: ReturnType<typeof setTimeout> | undefined;
/** Debounced refresh, for bursts of block events. */
export function refreshSoon(): void {
  clearTimeout(timer);
  timer = setTimeout(() => void useAi.getState().refresh(), 300);
}
