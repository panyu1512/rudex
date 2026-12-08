// AI usage panel: open/closed and the latest dashboard from Rust (refreshed on `ai-updated`).
import { create } from "zustand";
import type { Dashboard } from "../ipc/bindings/Dashboard";
import * as ipc from "../ipc/commands";

interface AiState {
  open: boolean;
  data: Dashboard | null;
  error: string | null;
  toggle: () => void;
  refresh: () => Promise<void>;
}

export const useAi = create<AiState>()((set, get) => ({
  open: false,
  data: null,
  error: null,
  toggle: () => {
    const open = !get().open;
    set({ open });
    if (open) void get().refresh();
  },
  refresh: async () => {
    try {
      set({ data: await ipc.aiDashboard(), error: null });
    } catch (e) {
      set({ error: String(e) });
    }
  },
}));
