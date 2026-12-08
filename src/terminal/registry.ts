// TerminalRegistry: one xterm.js instance per session, kept outside React (ADR-0005). React only decides which
// one is visible; the instances survive re-renders and tab switches.
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { SearchAddon } from "@xterm/addon-search";
import { Channel } from "@tauri-apps/api/core";
import "@xterm/xterm/css/xterm.css";
import * as ipc from "../ipc/commands";
import type { Loaded } from "../ipc/bindings/Loaded";
import { type Block, BlockTracker } from "./blocks";
import { type BlockView, decorateBlocks } from "./blockDecorations";
import { sanitizeTitle } from "./sanitize";
import { useSearch } from "../stores/search";

/** Match highlighting for the search box (overview-ruler colors are required by the addon). */
export const SEARCH_DECORATIONS = {
  matchBackground: "#e5c07b55",
  activeMatchBackground: "#e5c07b",
  matchOverviewRuler: "#e5c07b",
  activeMatchColorOverviewRuler: "#d19a66",
};

export interface Entry {
  id: ipc.SessionId;
  shell: string;
  term: Terminal;
  renderer: () => "webgl" | "dom";
  write: (data: string) => Promise<void>;
  fit: FitAddon;
  el: HTMLElement;
  blocks: BlockTracker;
  search: SearchAddon;
  blockView: BlockView;
  /** Block picked with the gutter or prev/next; block actions fall back to the last finished one. */
  selected?: Block;
}

interface Hooks {
  /** Return false to stop xterm from sending the key to the shell. */
  onKey: (e: KeyboardEvent) => boolean;
  onTitle: (id: ipc.SessionId, title: string) => void;
}

const entries = new Map<ipc.SessionId, Entry>();
let host: HTMLElement | null = null;
let hooks: Hooks | null = null;
let fontDelta = 0; // zoom, on top of config font.size

export function init(container: HTMLElement, h: Hooks): void {
  host = container;
  hooks = h;
}

export const get = (id: ipc.SessionId) => entries.get(id);

/** Attaches to `sessionId` (the prespawned shell), or spawns a new shell when omitted. */
export async function open(loaded: Loaded, sessionId?: ipc.SessionId, onParsed?: (chunk: Uint8Array) => void): Promise<Entry> {
  if (!host || !hooks) throw new Error("registry.init() first");
  const { onKey, onTitle } = hooks;
  const el = document.createElement("div");
  el.className = "terminal";
  host.appendChild(el);

  const term = new Terminal({
    ...options(loaded),
    allowProposedApi: true, // decorations are a proposed API
    // OSC 8 hyperlinks: through Rust, which opens only http(s). xterm's default would window.open() anything.
    linkHandler: { activate: (_event, uri) => void ipc.openUrl(uri) },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.loadAddon(new WebLinksAddon((_event, uri) => void ipc.openUrl(uri)));
  const search = new SearchAddon();
  term.loadAddon(search);
  search.onDidChangeResults(({ resultIndex, resultCount }) =>
    useSearch.setState({ result: { index: resultIndex + 1, count: resultCount } }),
  );
  term.open(el);
  let renderer: "webgl" | "dom" = "dom";
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => {
      webgl.dispose(); // xterm 6 has no canvas addon: falls back to the DOM renderer
      renderer = "dom";
    });
    term.loadAddon(webgl);
    renderer = "webgl";
  } catch {
    // WebGL2 unavailable (or too many contexts): keep the DOM renderer.
  }
  fit.fit();
  term.attachCustomKeyEventHandler(onKey);

  let id = sessionId ?? -1;
  const output = new Channel<ArrayBuffer>();
  output.onmessage = (buf) => {
    const bytes = new Uint8Array(buf);
    term.write(bytes, () => {
      void ipc.ack(id, bytes.length); // flow control: Rust stops sending past MAX_UNACKED bytes
      onParsed?.(bytes);
    });
  };
  const info = sessionId === undefined ? await ipc.create(term.cols, term.rows, output) : await ipc.attach(sessionId, output);
  id = info.id;

  const write = async (data: string) => {
    await ipc.write(id, data);
  };
  term.onData((data) => void write(data));
  term.onResize(({ cols, rows }) => void ipc.resize(id, cols, rows));
  term.onTitleChange((title) => onTitle(id, sanitizeTitle(title)));
  if (sessionId !== undefined) void ipc.resize(id, term.cols, term.rows); // prespawned at 80x24; SIGWINCH redraws
  new ResizeObserver(() => {
    if (el.offsetParent !== null) fit.fit(); // hidden tabs have no size; they fit when shown
  }).observe(el);

  const blocks = new BlockTracker(term);
  const entry: Entry = { id, shell: info.shell, term, renderer: () => renderer, write, fit, el, blocks, search, blockView: { toggleFold: () => {}, dispose: () => {} } };
  entry.blockView = decorateBlocks(term, blocks, (b) => selectBlock(entry, b));
  entries.set(id, entry);
  return entry;
}

/** Highlights a block (selection doubles as the highlight and makes ⌘C work) and scrolls to it. */
export function selectBlock(entry: Entry, block: Block): void {
  const range = entry.blocks.range(block);
  if (!range) return;
  entry.selected = block;
  entry.term.selectLines(range.start, range.end);
  entry.term.scrollToLine(Math.max(0, range.start - 1));
}

/** Blocks still on screen or in the scrollback, oldest first. */
export const visibleBlocks = (entry: Entry) => entry.blocks.blocks.filter((b) => b.state !== "abandoned" && !b.truncated);

/** The selected block, else the last finished one. */
export function targetBlock(entry: Entry): Block | undefined {
  if (entry.selected && !entry.selected.truncated) return entry.selected;
  return visibleBlocks(entry).findLast((b) => b.state === "finished");
}

/** Shows one terminal, hides the rest. */
export function show(id: ipc.SessionId): void {
  for (const e of entries.values()) e.el.style.display = e.id === id ? "" : "none";
  const e = entries.get(id);
  if (!e) return;
  e.fit.fit();
  e.term.focus();
}

/** Disposes the view. `kill` also hangs up the shell (tab closed by the user). */
export function dispose(id: ipc.SessionId, kill: boolean): void {
  const e = entries.get(id);
  if (!e) return;
  entries.delete(id);
  if (kill) void ipc.close(id);
  e.term.dispose();
  e.el.remove();
}

export function applyConfig(loaded: Loaded): void {
  const o = options(loaded);
  for (const e of entries.values()) {
    e.term.options.fontFamily = o.fontFamily;
    e.term.options.fontSize = o.fontSize;
    e.term.options.scrollback = o.scrollback;
    e.term.options.theme = o.theme;
    if (e.el.offsetParent !== null) e.fit.fit();
  }
}

export function zoom(loaded: Loaded, step: 1 | -1 | 0): void {
  fontDelta = step === 0 ? 0 : fontDelta + step;
  applyConfig(loaded);
}

function options(loaded: Loaded) {
  const { font, terminal } = loaded.config;
  return {
    fontFamily: font.family,
    fontSize: Math.min(72, Math.max(6, font.size + fontDelta)),
    scrollback: terminal.scrollback,
    theme: loaded.theme,
  };
}
