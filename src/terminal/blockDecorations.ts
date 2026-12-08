// Draws blocks on a browser terminal: a status bar in the left gutter and an optional fold over the output.
// shortcut: xterm cannot hide grid lines, so a fold covers the output but keeps its space; a real fold needs our
// own renderer (excluded by ADR-0001).
import type { IDecoration, IDisposable, Terminal } from "@xterm/xterm";
import { type Block, type BlockTracker, describe } from "./blocks";

export interface BlockView extends IDisposable {
  toggleFold(block: Block): void;
}

export function decorateBlocks(term: Terminal, tracker: BlockTracker, onSelect: (block: Block) => void, home?: string): BlockView {
  const gutters = new Map<number, IDecoration>();
  const folds = new Map<number, IDecoration>();

  const drop = (map: Map<number, IDecoration>, id: number) => {
    map.get(id)?.dispose();
    map.delete(id);
  };

  const draw = (b: Block) => {
    drop(gutters, b.id);
    const range = tracker.range(b);
    if (b.state === "abandoned" || !range) {
      drop(folds, b.id);
      return;
    }
    // Running blocks grow: keep the bar on the prompt line until the command finishes.
    const height = b.state === "finished" ? range.end - range.start + 1 : 1;
    const deco = term.registerDecoration({ marker: b.prompt, x: 0, width: 1, height, layer: "top" });
    if (!deco) return;
    const status = b.state === "running" ? "running" : b.exitCode === 0 ? "ok" : "error";
    deco.onRender((el) => {
      el.classList.add("block-gutter");
      el.dataset.status = status;
      el.title = describe(b, home);
      el.setAttribute("role", "button");
      el.setAttribute("aria-label", `Select block ${b.command ?? ""}: ${describe(b, home)}`);
      el.onclick = () => onSelect(b);
    });
    gutters.set(b.id, deco);
  };

  const toggleFold = (b: Block) => {
    if (folds.has(b.id)) return drop(folds, b.id);
    const range = tracker.range(b);
    if (b.state !== "finished" || b.usedAltScreen || !b.output || b.output.line < 0 || !range) return;
    const lines = range.end - b.output.line + 1;
    if (lines < 1) return;
    const deco = term.registerDecoration({ marker: b.output, x: 0, width: term.cols, height: lines, layer: "top" });
    if (!deco) return;
    deco.onRender((el) => {
      el.classList.add("block-fold");
      el.textContent = `▸ ${lines} ${lines === 1 ? "line" : "lines"} folded`;
      el.setAttribute("role", "button");
      el.onclick = () => drop(folds, b.id);
    });
    folds.set(b.id, deco);
  };

  const sub = tracker.onChange(draw);
  return {
    toggleFold,
    dispose: () => {
      sub.dispose();
      for (const d of [...gutters.values(), ...folds.values()]) d.dispose();
    },
  };
}
