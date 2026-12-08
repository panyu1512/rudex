import { Suspense, lazy, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as ipc from "./ipc/commands";
import type { Action } from "./ipc/bindings/Action";
import type { Loaded } from "./ipc/bindings/Loaded";
import * as registry from "./terminal/registry";
import { actionFor } from "./keymap";
import { sessionOf, useTabs } from "./stores/tabs";
import { useConfig } from "./stores/config";
import { useAi } from "./stores/ai";
import { isDark } from "./aiFormat";
import { TabBar } from "./components/TabBar";
import { AiStatusBar } from "./components/AiStatusBar";
import { SearchBar } from "./components/SearchBar";
import { useSearch } from "./stores/search";
import { ConfigErrors } from "./components/ConfigErrors";
import { onParsed, runBench } from "./bench";

const AiPanel = lazy(() => import("./components/AiPanel")); // off the startup path (RNF-01)

const loaded = (): Loaded => {
  const l = useConfig.getState().loaded;
  if (!l) throw new Error("config not loaded");
  return l;
};

const activeSession = () => {
  const { tabs, active } = useTabs.getState();
  const tab = tabs.find((t) => t.id === active);
  return tab ? sessionOf(tab) : undefined;
};

async function newTab(sessionId?: ipc.SessionId, onFirstOutput?: (chunk: Uint8Array) => void) {
  const entry = await registry.open(loaded(), sessionId, onFirstOutput);
  useTabs.getState().add(entry.id, entry.shell);
  return entry;
}

function closeTab(tabId: number) {
  const tab = useTabs.getState().tabs.find((t) => t.id === tabId);
  if (!tab) return;
  registry.dispose(sessionOf(tab), true); // Rust quits the app when the last session is gone
  useTabs.getState().close(tabId);
}

function stepBlock(entry: registry.Entry, delta: 1 | -1) {
  const blocks = registry.visibleBlocks(entry);
  if (blocks.length === 0) return;
  const current = entry.selected ? blocks.indexOf(entry.selected) : blocks.length;
  const next = blocks[Math.min(blocks.length - 1, Math.max(0, (current < 0 ? blocks.length : current) + delta))];
  if (next) registry.selectBlock(entry, next);
}

function run(action: Action) {
  const tabs = useTabs.getState();
  const entry = registry.get(activeSession() ?? -1);
  switch (action) {
    case "new_tab": return void newTab();
    case "close_tab": return tabs.active !== null && closeTab(tabs.active);
    case "next_tab": return tabs.cycle(1);
    case "prev_tab": return tabs.cycle(-1);
    case "move_tab_left": return tabs.moveActive(-1);
    case "move_tab_right": return tabs.moveActive(1);
    case "rename_tab": return tabs.setRenaming(tabs.active);
    case "zoom_in": return registry.zoom(loaded(), 1);
    case "zoom_out": return registry.zoom(loaded(), -1);
    case "zoom_reset": return registry.zoom(loaded(), 0);
    case "copy":
      if (entry?.term.hasSelection()) void navigator.clipboard.writeText(entry.term.getSelection());
      return;
    case "paste":
      void navigator.clipboard.readText().then((text) => entry?.term.paste(text)); // paste() keeps bracketed paste
      return;
    case "prev_block":
    case "next_block":
      return entry && stepBlock(entry, action === "next_block" ? 1 : -1);
    case "copy_block_command": {
      const b = entry && registry.targetBlock(entry);
      if (b?.command) void navigator.clipboard.writeText(b.command);
      return;
    }
    case "copy_block_output": {
      const b = entry && registry.targetBlock(entry);
      if (entry && b && !b.usedAltScreen) void navigator.clipboard.writeText(entry.blocks.outputText(b));
      return;
    }
    case "rerun_block": {
      const b = entry && registry.targetBlock(entry);
      const busy = entry?.blocks.blocks.at(-1)?.state === "running";
      if (!entry || !b?.command || busy) return;
      entry.term.paste(b.command); // bracketed paste keeps multi-line commands in one edit buffer
      void entry.write("\r");
      return;
    }
    case "find":
      return useSearch.getState().setOpen(true);
    case "toggle_ai_panel":
      return useAi.getState().toggle();
    case "toggle_block_fold": {
      const b = entry && registry.targetBlock(entry);
      if (entry && b) entry.blockView.toggleFold(b);
      return;
    }
  }
}

/** Tab bar and banners follow the terminal theme. */
function applyTheme({ theme }: Loaded) {
  const root = document.documentElement.style;
  root.setProperty("--theme-background", theme.background);
  root.setProperty("--theme-foreground", theme.foreground);
  root.setProperty("--theme-green", theme.green);
  root.setProperty("--theme-red", theme.red);
  // Chart color validated for contrast on each surface (not the user's theme blue).
  root.setProperty("--chart-bar", isDark(theme.background) ? "#4f9de6" : "#2f6fd6");
}

let started = false; // React StrictMode runs effects twice in dev

export function App() {
  const host = useRef<HTMLDivElement>(null);
  const active = useTabs((s) => s.active);
  const aiOpen = useAi((s) => s.open);
  const searchOpen = useSearch((s) => s.open);
  const activeId = useTabs((s) => {
    const tab = s.tabs.find((t) => t.id === s.active);
    return tab ? sessionOf(tab) : undefined;
  });

  useEffect(() => {
    if (activeId !== undefined) registry.show(activeId);
  }, [active, activeId]);

  useEffect(() => {
    const el = host.current;
    if (!el || started) return;
    started = true;
    void (async () => {
      // xterm measures its cell size when a terminal opens: the bundled font must be ready first.
      await document.fonts.load('13px "Geist Mono"');
      const initial = await ipc.configGet();
      useConfig.setState({ loaded: initial });
      applyTheme(initial);
      registry.init(el, {
        onKey: (e) => {
          if (e.type !== "keydown") return true;
          const action = actionFor(e, loaded().keymap);
          if (!action) return true;
          e.preventDefault();
          run(action);
          return false;
        },
        onTitle: (id, title) => useTabs.getState().setTitle(id, title),
      });
      await listen<Loaded>("config-changed", ({ payload }) => {
        useConfig.setState({ loaded: payload });
        applyTheme(payload);
        registry.applyConfig(payload);
      });
      await listen("ai-updated", () => void useAi.getState().refresh()); // the status bar is always on screen
      await listen<ipc.SessionId>("session-exited", ({ payload }) => {
        const tab = useTabs.getState().tabs.find((t) => sessionOf(t) === payload);
        registry.dispose(payload, false);
        if (tab) useTabs.getState().close(tab.id);
      });

      let first = true;
      let firstOutputMs = Promise.resolve(0);
      const entry = await newTab(ipc.PRESPAWNED, (chunk) => {
        if (first) {
          first = false;
          // Wait one frame so the mark lands after the first output is rendered.
          firstOutputMs = new Promise((r) => requestAnimationFrame(() => r(invoke<number>("bench_mark", { label: "first_output_painted" }))));
        }
        onParsed(chunk);
      });
      // The bar fills in once the terminal is up (ingest also starts after the first frame).
      setTimeout(() => void useAi.getState().refresh(), 1000);
      const benchMode = await invoke<"full" | "smoke" | null>("bench_mode");
      if (benchMode) {
        await new Promise((r) => setTimeout(r, 300));
        await runBench(entry, await firstOutputMs, benchMode);
      }
    })();
  }, []);

  return (
    <div className="app">
      <TabBar onNew={() => void newTab()} onClose={closeTab} />
      <ConfigErrors />
      <div className="workspace">
        <main ref={host} className="terminals" />
        {searchOpen && <SearchBar key={activeId} entry={activeId === undefined ? undefined : registry.get(activeId)} />}
        {/* Overlay: drawn over the terminal so opening it never changes the terminal's size. */}
        {aiOpen && (
          <Suspense fallback={null}>
            <AiPanel />
          </Suspense>
        )}
      </div>
      <AiStatusBar />
    </div>
  );
}
