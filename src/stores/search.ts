// Scrollback search box state (one box, for the active tab).
import { create } from "zustand";

interface SearchState {
  open: boolean;
  /** 1-based index of the active match and total matches; null until the first search. */
  result: { index: number; count: number } | null;
  setOpen: (open: boolean) => void;
}

export const useSearch = create<SearchState>()((set) => ({
  open: false,
  result: null,
  setOpen: (open) => set({ open, result: null }),
}));
