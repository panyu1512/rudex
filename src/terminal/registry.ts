// TerminalRegistry: xterm.js instances kept outside React (ADR-0005).
// shortcut: a single terminal attached to the prespawned session; F2 (tabs) turns this into a Map<SessionId, ...>.
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { Channel, invoke } from "@tauri-apps/api/core";
import "@xterm/xterm/css/xterm.css";
import * as ipc from "../ipc/commands";

const IS_MAC = navigator.userAgent.includes("Mac");
const DEFAULT_FONT_SIZE = 13;

export interface MountedTerminal {
  term: Terminal;
  renderer: () => "webgl" | "dom";
  write: (data: string) => Promise<void>;
}

let mounted: Promise<MountedTerminal> | undefined;

/** Idempotent: React StrictMode runs effects twice in dev. */
export function mountTerminal(el: HTMLElement, onParsed: (chunk: Uint8Array) => void): Promise<MountedTerminal> {
  mounted ??= create(el, onParsed);
  return mounted;
}

async function create(el: HTMLElement, onParsed: (chunk: Uint8Array) => void): Promise<MountedTerminal> {
  void invoke("bench_mark", { label: "js_start" });
  const id = ipc.PRESPAWNED;
  const term = new Terminal({
    fontFamily: "Menlo, 'DejaVu Sans Mono', monospace",
    fontSize: DEFAULT_FONT_SIZE,
    scrollback: 10_000,
    theme: { background: "#0e0f12" },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.loadAddon(new WebLinksAddon((_event, uri) => void ipc.openUrl(uri)));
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
    // WebGL2 unavailable: keep the DOM renderer.
  }
  fit.fit();

  term.attachCustomKeyEventHandler((e) => handleKey(e, term, fit));

  const output = new Channel<ArrayBuffer>();
  output.onmessage = (buf) => {
    const bytes = new Uint8Array(buf);
    term.write(bytes, () => {
      void ipc.ack(id, bytes.length); // flow control: Rust stops sending past MAX_UNACKED bytes
      onParsed(bytes);
    });
  };

  await ipc.attach(id, output);
  const write = async (data: string) => {
    await ipc.write(id, data);
  };
  term.onData((data) => void write(data));
  term.onResize(({ cols, rows }) => void ipc.resize(id, cols, rows));
  void ipc.resize(id, term.cols, term.rows); // prespawned at 80x24; the shell redraws on SIGWINCH
  new ResizeObserver(() => fit.fit()).observe(el);
  term.focus();
  return { term, renderer: () => renderer, write };
}

/** App shortcuts. Returns false when the key was consumed, so xterm does not send it to the shell.
 *  shortcut: fixed bindings; the configurable keymap arrives in F2. */
function handleKey(e: KeyboardEvent, term: Terminal, fit: FitAddon): boolean {
  if (e.type !== "keydown") return true;
  const mod = IS_MAC ? e.metaKey : e.ctrlKey;
  if (!mod) return true;

  const zoom = { "=": 1, "+": 1, "-": -1, "0": 0 }[e.key];
  if (zoom !== undefined) {
    term.options.fontSize = zoom === 0 ? DEFAULT_FONT_SIZE : Math.min(40, Math.max(6, (term.options.fontSize ?? DEFAULT_FONT_SIZE) + zoom));
    fit.fit();
    return false;
  }

  // macOS: ⌘C/⌘V come from the native Edit menu. Linux: Ctrl+Shift+C/V, as in other terminals.
  if (!IS_MAC && e.shiftKey && e.key.toLowerCase() === "c") {
    if (term.hasSelection()) void navigator.clipboard.writeText(term.getSelection());
    return false;
  }
  if (!IS_MAC && e.shiftKey && e.key.toLowerCase() === "v") {
    void navigator.clipboard.readText().then((text) => term.paste(text)); // paste() applies bracketed paste
    return false;
  }
  return true;
}
