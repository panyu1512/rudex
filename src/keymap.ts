// Turns key events into the normalized chords of rudex-config (contract: keymap.vectors.json).
import type { Action } from "./ipc/bindings/Action";
import type { Keymap } from "./ipc/bindings/Keymap";

type KeyInput = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

const NAMED: Record<string, string> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  " ": "space",
  "+": "plus",
  Enter: "enter",
  Tab: "tab",
  Escape: "escape",
  Backspace: "backspace",
  Delete: "delete",
  Home: "home",
  End: "end",
  PageUp: "pageup",
  PageDown: "pagedown",
};

export function chordFromEvent(e: KeyInput): string {
  const key = NAMED[e.key] ?? e.key.toLowerCase();
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.metaKey && "cmd"].filter(Boolean);
  return [...mods, key].join("+");
}

export const actionFor = (e: KeyInput, keymap: Keymap): Action | undefined => keymap[chordFromEvent(e)];
