// The resolved config from Rust (config.toml + theme + keymap) and its errors.
import { create } from "zustand";
import type { Loaded } from "../ipc/bindings/Loaded";

export const useConfig = create<{ loaded: Loaded | null }>()(() => ({ loaded: null }));
