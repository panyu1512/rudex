import { Suspense, lazy, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as ipc from "./ipc/commands";
import type { Action } from "./ipc/bindings/Action";
import type { Loaded } from "./ipc/bindings/Loaded";
import * as registry from "./terminal/registry";
import { actionFor } from "./keymap";
import { leaves, sessionOf, tabOf, useTabs, type SplitDir } from "./stores/tabs";
import { buildTree, parseLayout, snapshot } from "./layout";
import { PaneView } from "./components/PaneView";
import { useConfig } from "./stores/config";
import { refreshSoon, useAi } from "./stores/ai";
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

/** New shells start where the focused pane is (as in most terminals); HOME when unknown. */
const focusedCwd = () => registry.get(activeSession() ?? -1)?.blocks.cwd;

async function newTab() {
  const entry = await registry.open(loaded(), { cwd: focusedCwd() });
  useTabs.getState().add(entry.id, entry.shell);
}

async function splitPane(dir: SplitDir) {
  if (useTabs.getState().active === null) return;
  const entry = await registry.open(loaded(), { cwd: focusedCwd() });
  useTabs.getState().split(entry.id, entry.shell, dir);
}

/** The tab's × closes all its panes. Rust quits the app when the last session is gone. */
function closeTab(tabId: number) {
  const tab = useTabs.getState().tabs.find((t) => t.id === tabId);
  if (!tab) return;
  for (const id of leaves(tab.root)) registry.dispose(id, true);
  useTabs.getState().close(tabId);
}

/** ⌘W: the focused pane, or the tab when it is the last one. */
function closeFocusedPane() {
  const id = activeSession();
  if (id === undefined) return;
  registry.dispose(id, true);
  useTabs.getState().closePane(id);
}

// ---- Layout persistence ----------------------------------------------------------------------------------
let saveTimer: ReturnType<typeof setTimeout> | undefined;
/** Debounced. Never saves an empty layout: while the app quits, panes close one by one and would erase it. */
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    const { tabs, active } = useTabs.getState();
    if (tabs.length === 0) return;
    void ipc.stateSave(JSON.stringify(snapshot(tabs, active, (id) => registry.get(id)?.blocks.cwd)));
  }, 400);
}

/** Restores the saved layout; the first pane takes the prespawned shell (Rust started it in that pane's cwd). */
async function restoreLayout(onFirstOutput: (chunk: Uint8Array) => void): Promise<boolean> {
  const saved = parseLayout(await ipc.stateLoad());
  if (!saved) return false;
  let prespawnedUsed = false;
  const create = async (cwd: string | undefined) => {
    const entry = prespawnedUsed
      ? await registry.open(loaded(), { cwd })
      : await registry.open(loaded(), { sessionId: ipc.PRESPAWNED, onParsed: onFirstOutput });
    prespawnedUsed = true;
    return { id: entry.id, title: entry.shell };
  };
  const ids = [];
  for (const tab of saved.tabs) {
    const { root, titles } = await buildTree(tab.root, create);
    ids.push(useTabs.getState().addTab(root, titles, tab.name));
  }
  const active = ids[saved.active];
  if (active !== undefined) useTabs.getState().activate(active);
  return true;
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
    case "close_tab": return closeFocusedPane();
    case "split_right": return void splitPane("row");
    case "split_down": return void splitPane("col");
    case "focus_next_pane": return tabs.cycleFocus(1);
    case "focus_prev_pane": return tabs.cycleFocus(-1);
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
      return aiOn(loaded().config.ai) ? useAi.getState().toggle() : undefined;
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

/** The usage bar shows while any provider is on. */
const aiOn = (ai: Loaded["config"]["ai"]) => ai.claude_code || ai.opencode;

let started = false; // React StrictMode runs effects twice in dev

export function App() {
  const activeTab = useTabs((s) => s.tabs.find((t) => t.id === s.active));
  const aiEnabled = useConfig((s) => (s.loaded ? aiOn(s.loaded.config.ai) : true));
  const aiOpen = useAi((s) => s.open) && aiEnabled;
  const searchOpen = useSearch((s) => s.open);
  const activeId = activeTab ? sessionOf(activeTab) : undefined;

  useEffect(() => {
    if (started) return;
    started = true;
    void (async () => {
      // xterm measures its cell size when a terminal opens: the bundled font must be ready first.
      await document.fonts.load('13px "Geist Mono"');
      const initial = await ipc.configGet();
      useConfig.setState({ loaded: initial });
      applyTheme(initial);
      registry.init({
        onKey: (e) => {
          if (e.type !== "keydown") return true;
          const action = actionFor(e, loaded().keymap);
          if (!action) return true;
          e.preventDefault();
          run(action);
          return false;
        },
        onTitle: (id, title) => useTabs.getState().setTitle(id, title),
        onFocus: (id) => {
          if (tabOf(useTabs.getState().tabs, id)) useTabs.getState().focusPane(id);
        },
        onCwd: scheduleSave,
        // A `claude` starting or ending in the focused pane changes what the usage bar shows.
        onBlocks: (id) => {
          if (id === activeSession()) refreshSoon();
        },
      });
      await listen<Loaded>("config-changed", ({ payload }) => {
        useConfig.setState({ loaded: payload });
        applyTheme(payload);
        registry.applyConfig(payload);
      });
      await listen("ai-updated", () => void useAi.getState().refresh()); // the status bar is always on screen
      await listen<ipc.SessionId>("session-exited", ({ payload }) => {
        registry.dispose(payload, false);
        useTabs.getState().closePane(payload);
      });

      let first = true;
      let firstOutputMs = Promise.resolve(0);
      const onFirstOutput = (chunk: Uint8Array) => {
        if (first) {
          first = false;
          // Wait one frame so the mark lands after the first output is rendered; the usage bar fills right after
          // (the cache answers in ~10 ms; new logs are ingested in the background and arrive as `ai-updated`).
          firstOutputMs = new Promise((r) =>
            requestAnimationFrame(() => {
              r(invoke<number>("bench_mark", { label: "first_output_painted" }));
              void useAi.getState().refresh();
            }),
          );
        }
        onParsed(chunk);
      };
      const benchMode = await invoke<"full" | "smoke" | null>("bench_mode");
      // The benchmark always measures a single fresh tab.
      if (benchMode || !(await restoreLayout(onFirstOutput))) {
        const entry = await registry.open(loaded(), { sessionId: ipc.PRESPAWNED, onParsed: onFirstOutput });
        useTabs.getState().add(entry.id, entry.shell);
      }
      if (!benchMode) useTabs.subscribe(scheduleSave);
      useTabs.subscribe((s, prev) => {
        if (s.active !== prev.active || s.tabs.find((t) => t.id === s.active)?.focus !== prev.tabs.find((t) => t.id === prev.active)?.focus) refreshSoon();
      });
      // Fallback for a shell that prints nothing (the first output normally triggers the refresh).
      setTimeout(() => void useAi.getState().refresh(), 1000);
      const entry = registry.get(ipc.PRESPAWNED);
      if (benchMode && entry) {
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
        <main id="terminals" className="terminals" aria-label="Terminals">{activeTab && <PaneView key={activeTab.id} tab={activeTab} />}</main>
        {searchOpen && <SearchBar key={activeId} entry={activeId === undefined ? undefined : registry.get(activeId)} />}
        {/* Overlay: drawn over the terminal so opening it never changes the terminal's size. */}
        {aiOpen && (
          <Suspense fallback={null}>
            <AiPanel />
          </Suspense>
        )}
      </div>
      {aiEnabled && <AiStatusBar />}
    </div>
  );
}
