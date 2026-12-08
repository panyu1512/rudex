// TerminalRegistry: xterm.js instances kept outside React (ADR-0005).
// shortcut: F0 spike holds a single terminal; F1 turns this into a Map<SessionId, ...>.
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Channel, invoke } from "@tauri-apps/api/core";
import "@xterm/xterm/css/xterm.css";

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
  const term = new Terminal({
    fontFamily: "Menlo, 'DejaVu Sans Mono', monospace",
    fontSize: 13,
    scrollback: 10_000,
    theme: { background: "#0e0f12" },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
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

  const output = new Channel<ArrayBuffer>();
  output.onmessage = (buf) => {
    const bytes = new Uint8Array(buf);
    term.write(bytes, () => {
      void invoke("session_ack", { bytes: bytes.length }); // flow control: Rust stops sending past MAX_UNACKED bytes
      onParsed(bytes);
    });
  };

  await invoke("session_create", { cols: term.cols, rows: term.rows, output });
  const write = async (data: string) => { await invoke("session_write", { data }); };
  term.onData((data) => void write(data));
  term.onResize(({ cols, rows }) => void invoke("session_resize", { cols, rows }));
  new ResizeObserver(() => fit.fit()).observe(el);
  term.focus();
  return { term, renderer: () => renderer, write };
}
