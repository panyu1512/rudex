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
import { announce, blockAnnouncement } from "../a11y";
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
  onFocus: (id: ipc.SessionId) => void;
  /** The shell reported a new working directory (OSC 7). */
  onCwd: (id: ipc.SessionId) => void;
  /** A command block started, finished or changed. */
  onBlocks: (id: ipc.SessionId) => void;
}

const entries = new Map<ipc.SessionId, Entry>();
let hooks: Hooks | null = null;
let fontDelta = 0; // zoom, on top of config font.size

/** Where terminals live while no pane shows them (inactive tabs, just created). It keeps a real layout, off screen:
 *  xterm cannot measure its cells inside `display: none`. */
const parking = document.createElement("div");
parking.setAttribute("aria-hidden", "true");
parking.style.cssText = "position:fixed;left:-10000px;top:0;width:800px;height:600px;visibility:hidden;";

export function init(h: Hooks): void {
  hooks = h;
  document.body.appendChild(parking);
}

export const get = (id: ipc.SessionId) => entries.get(id);

interface OpenOptions {
  /** Attach to this running session (the prespawned shell) instead of spawning a new one. */
  sessionId?: ipc.SessionId;
  /** Working directory for a new shell. */
  cwd?: string | undefined;
  onParsed?: (chunk: Uint8Array) => void;
}

/** Creates a terminal (parked until a pane attaches it) for a new shell or a running session. */
export async function open(loaded: Loaded, { sessionId, cwd, onParsed }: OpenOptions = {}): Promise<Entry> {
  if (!hooks) throw new Error("registry.init() first");
  const { onKey, onTitle, onFocus, onCwd, onBlocks } = hooks;
  const el = document.createElement("div");
  el.className = "terminal";
  parking.appendChild(el);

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
  const info = sessionId === undefined ? await ipc.create(term.cols, term.rows, output, cwd) : await ipc.attach(sessionId, output);
  id = info.id;

  const write = async (data: string) => {
    await ipc.write(id, data);
  };
  term.onData((data) => void write(data));
  term.onResize(({ cols, rows }) => void ipc.resize(id, cols, rows));
  term.onTitleChange((title) => onTitle(id, sanitizeTitle(title)));
  if (sessionId !== undefined) void ipc.resize(id, term.cols, term.rows); // prespawned at 80x24; SIGWINCH redraws
  // Fit only inside a pane: fitting to the parking lot would resize the shell on every tab switch.
  new ResizeObserver(() => {
    if (el.parentElement !== parking) fit.fit();
  }).observe(el);
  term.textarea?.addEventListener("focus", () => onFocus(id));

  const blocks = new BlockTracker(term);
  blocks.onChange(() => onBlocks(id));
  term.parser.registerOscHandler(7, () => {
    queueMicrotask(() => onCwd(id)); // after the tracker has stored it
    return false; // let the tracker's own handler run too
  });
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
  announce(blockAnnouncement(block));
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

/** Moves a terminal into a pane's slot (its xterm instance and scrollback are kept). */
export function attach(id: ipc.SessionId, slot: HTMLElement, focus: boolean): void {
  const e = entries.get(id);
  if (!e) return;
  if (e.el.parentElement !== slot) slot.appendChild(e.el);
  e.fit.fit();
  if (focus) e.term.focus();
}

/** Back to the parking lot when its pane is not on screen. */
export function detach(id: ipc.SessionId): void {
  const e = entries.get(id);
  if (e && e.el.parentElement !== parking) parking.appendChild(e.el);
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
    e.term.options.screenReaderMode = o.screenReaderMode;
    if (e.el.parentElement !== parking) e.fit.fit();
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
    screenReaderMode: terminal.screen_reader,
    // Prompts like agnoster draw default-colored text on an ANSI background (black = foreground in light themes):
    // xterm adjusts such text to WCAG AA contrast instead of leaving it invisible.
    minimumContrastRatio: 4.5,
  };
}
