// F0 spike: automated benchmark (docs/bench/f0.md). Runs only when the app starts with RUDEX_BENCH=1.
import { invoke } from "@tauri-apps/api/core";
import type { Entry as MountedTerminal } from "./terminal/registry";
import type { Dashboard } from "./ipc/bindings/Dashboard";

type Listener = (text: string, bytes: number, parsedAt: number) => void;

// Page errors (e.g. a React render loop) do not stop PTY output, so the bench would not notice them otherwise.
const pageErrors: string[] = [];
globalThis.window?.addEventListener("error", (e) => pageErrors.push(e.message)); // `window` is absent under vitest (node)
globalThis.window?.addEventListener("unhandledrejection", (e) => pageErrors.push(String(e.reason)));
const listeners = new Set<Listener>();
const decoder = new TextDecoder();

/** Called after xterm parsed a chunk; listeners fire in the next frame, after xterm's own render callback. */
export function onParsed(chunk: Uint8Array): void {
  const parsedAt = performance.now();
  const text = decoder.decode(chunk, { stream: true });
  requestAnimationFrame(() => {
    for (const l of listeners) l(text, chunk.length, parsedAt);
  });
}

function listen(l: Listener): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Resolves with [parsed, painted] timestamps of the next output chunk. */
function nextPaint(): Promise<[number, number]> {
  return new Promise((resolve) => {
    const off = listen((_text, _n, parsedAt) => {
      off();
      resolve([parsedAt, performance.now()]);
    });
  });
}

/** Resolves with the time the marker was painted. Markers are typed as `A""B` so the echoed command never matches. */
function waitForText(marker: string, timeoutMs = 120_000): Promise<number> {
  return new Promise((resolve, reject) => {
    let tail = "";
    const timer = setTimeout(() => {
      off();
      reject(new Error(`timeout waiting for ${marker}`));
    }, timeoutMs);
    const off = listen((text) => {
      tail += text;
      if (tail.includes(marker)) {
        clearTimeout(timer);
        off();
        resolve(performance.now());
      } else {
        tail = tail.slice(-marker.length);
      }
    });
  });
}

export function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return Number.NaN;
  const i = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return sorted[Math.max(0, i)] ?? Number.NaN;
}

const nextFrame = () => new Promise<number>((r) => requestAnimationFrame(r));

/** RNF-04: a 100k-line scrollback holding 2 000 command blocks, written straight into xterm (no PTY). */
async function scrollStage(t: MountedTerminal) {
  const registry = await import("./terminal/registry");
  const BLOCKS = 2000;
  const LINES = 50;
  const scrollback = t.term.options.scrollback ?? 10_000;
  t.term.options.scrollback = 100_000;
  const osc = (s: string) => `\x1b]133;${s}\x07`;
  const body = Array.from({ length: LINES }, (_, j) => `output line ${j} · lorem ipsum dolor sit amet 0123456789\r\n`).join("");
  // One write: awaiting xterm once per block would measure 2 000 frame round trips, not the blocks' cost.
  const all = Array.from({ length: BLOCKS }, (_, i) => `${osc("A")}$ ${osc("B")}make target-${i}\r\n${osc("C")}${body}${osc("D;0")}`).join("");
  const w0 = performance.now();
  await new Promise<void>((r) => t.term.write(all, r));
  const writeMs = performance.now() - w0;
  const blocks = registry.visibleBlocks(t).length;
  const lines = t.term.buffer.active.length;

  // Frame gaps with and without scrolling: the idle ones are the webview's own frame cadence, so scrolling is
  // smooth when it keeps that cadence (no frame longer than an idle one).
  const frames = async (each: () => void) => {
    const gaps: number[] = [];
    let last = await nextFrame();
    for (let i = 0; i < 120; i++) {
      each();
      const now = await nextFrame();
      gaps.push(now - last);
      last = now;
    }
    return gaps.sort((a, b) => a - b);
  };
  const idle = await frames(() => {});
  t.term.scrollToTop();
  await nextFrame();
  const step = Math.ceil(lines / 120);
  const gaps = await frames(() => t.term.scrollLines(step)); // the whole buffer, top to bottom

  // ⌘↑ / ⌘↓ go through visibleBlocks + selectBlock (highlight, announcement, scroll): jump far, then step.
  const visibleNow = registry.visibleBlocks(t);
  const target = visibleNow[Math.floor(visibleNow.length / 2)];
  const j0 = performance.now();
  if (target) registry.selectBlock(t, target);
  await nextFrame();
  const jumpToBlockMs = performance.now() - j0;
  const presses: number[] = [];
  for (let i = 0; i < 20; i++) {
    const p0 = performance.now();
    const visible = registry.visibleBlocks(t); // what stepBlock (App.tsx) does on every key
    const prev = visible[Math.max(0, (t.selected ? visible.indexOf(t.selected) : visible.length) - 1)];
    if (prev) registry.selectBlock(t, prev);
    await nextFrame();
    presses.push(performance.now() - p0);
  }
  presses.sort((a, b) => a - b);

  t.term.clearSelection();
  delete t.selected;
  t.term.clear();
  t.term.options.scrollback = scrollback;
  return {
    lines,
    blocks,
    writeMs: round(writeMs),
    idleFrameP95Ms: round(percentile(idle, 95)),
    scrollFrameP95Ms: round(percentile(gaps, 95)),
    scrollFrameMaxMs: round(gaps.at(-1) ?? Number.NaN),
    jumpToBlockMs: round(jumpToBlockMs),
    prevBlockKeyP95Ms: round(percentile(presses, 95)),
  };
}

/** Longest gap between animation frames while `work` runs: a proxy for UI jank. */
async function maxFrameGap<T>(work: () => Promise<T>): Promise<[T, number]> {
  let running = true;
  let last = performance.now();
  let worst = 0;
  const tick = (now: number) => {
    worst = Math.max(worst, now - last);
    last = now;
    if (running) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  try {
    return [await work(), worst];
  } finally {
    running = false;
  }
}

const round = (n: number) => Math.round(n * 10) / 10;

export type BenchMode = "full" | "smoke";

/** `smoke` (CI): a short functional pass, without the 100 MiB flood that software rendering would crawl through. */
export async function runBench(t: MountedTerminal, firstOutputMs: number, mode: BenchMode): Promise<void> {
  await sleep(1500); // let the prompt (and any rc-file work) settle

  // 1. Keystroke → echo painted. Excludes OS input and compositor latency (needs a camera to measure).
  const samples: number[] = [];
  const parsed: number[] = [];
  const keys = mode === "smoke" ? 25 : 220;
  const warmup = mode === "smoke" ? 5 : 20;
  for (let i = 0; i < keys; i++) {
    await sleep(Math.random() * 17); // random phase vs. the display refresh, like real typing
    const t0 = performance.now();
    const painted = nextPaint();
    await t.write("x");
    const [p1, t1] = await painted;
    if (i >= warmup) {
      // first 20 are warm-up
      samples.push(t1 - t0);
      parsed.push(p1 - t0);
    }
    const erased = nextPaint();
    await t.write("\x7f");
    await erased;
  }
  samples.sort((a, b) => a - b);
  parsed.sort((a, b) => a - b);

  let throughput: { mib: number; seconds: number; mibPerSec: number; maxFrameGapMs: number; xtermOnlyMiBps: number } | null = null;
  let ctrlCUnderFloodMs: number | null = null;
  let scroll: Awaited<ReturnType<typeof scrollStage>> | null = null;
  if (mode === "full") {
    // 2. Throughput: 100 MiB through the whole pipeline.
    await t.write("clear\r");
    await sleep(500);
    let bytes = 0;
    const off = listen((_, n) => (bytes += n));
    const t0 = performance.now();
    const [done, floodGap] = await maxFrameGap(async () => {
      await t.write("yes 'Rudex throughput 0123456789 abcdefghijklmnopqrstuvwxyz' | head -c 104857600; echo __TP\"\"DONE__\r");
      return waitForText("__TPDONE__");
    });
    off();
    const seconds = (done - t0) / 1000;

    // 2b. xterm.js alone (no PTY, no IPC): the parse+render ceiling inside this webview.
    const line = "Rudex throughput 0123456789 abcdefghijklmnopqrstuvwxyz\r\n";
    const chunk = line.repeat(Math.ceil(1048576 / line.length));
    const x0 = performance.now();
    for (let i = 0; i < 20; i++) await new Promise<void>((r) => t.term.write(chunk, r));
    const xtermOnlyMiBps = (20 * chunk.length) / 1048576 / ((performance.now() - x0) / 1000);

    // 2c. RNF-04: scrolling a 100k-line scrollback with thousands of blocks, and jumping between blocks.
    scroll = await scrollStage(t);
    await t.write("clear\r");
    await sleep(500);

    // 3. Ctrl+C while flooding: time until the shell answers again.
    await t.write("yes\r");
    await sleep(2000);
    const c0 = performance.now();
    const ctrlc = waitForText("__CTRLC__");
    await t.write("\x03");
    await t.write("echo __CT\"\"RLC__\r");
    const ctrlcMs = (await ctrlc) - c0;
    throughput = { mib: round(bytes / 1048576), seconds: round(seconds), mibPerSec: round(bytes / 1048576 / seconds), maxFrameGapMs: round(floodGap), xtermOnlyMiBps: round(xtermOnlyMiBps) };
    ctrlCUnderFloodMs = round(ctrlcMs);
  }

  // 4. WebGL context loss → DOM renderer, and output still paints.
  const rendererBefore = t.renderer();
  const canvases = [...(t.term.element?.querySelectorAll("canvas") ?? [])];
  const gl = canvases.map((c) => c.getContext("webgl2")).find((ctx) => ctx !== null);
  gl?.getExtension("WEBGL_lose_context")?.loseContext();
  await sleep(3500); // xterm waits 3 s for a context restore before firing onContextLoss
  const fallback = waitForText("__FALLBACK__", 5000).then(
    () => true,
    () => false,
  );
  await t.write("echo __FALL\"\"BACK__\r");
  const fallbackPainted = await fallback;
  // null: WebGL was never in use (e.g. a CI VM without a GPU), so there was nothing to fall back from.
  const fallbackOk = rendererBefore === "webgl" ? t.renderer() === "dom" && fallbackPainted : null;

  // 5. AI usage pipeline end to end (ingest → SQLite → IPC): counts only.
  const ai = await invoke<Dashboard>("ai_dashboard").then(
    (d) => ({ records: d.status.records, files: d.status.files, unrecognized: d.status.unrecognized }),
    (e: unknown) => ({ error: String(e) }),
  );

  // 6. Accessibility audit of the real UI (smoke/CI only; axe is a lazy chunk, never on the startup path).
  // With the overlays open too, so they are audited as well.
  const [{ default: axe }, { useAi }, { useSearch }] = await Promise.all([import("axe-core"), import("./stores/ai"), import("./stores/search")]);
  useAi.setState({ open: true });
  useSearch.getState().setOpen(true);
  await sleep(800); // lazy AI panel chunk + render
  const audit = await axe.run(document, { resultTypes: ["violations"] });
  useAi.setState({ open: false });
  useSearch.getState().setOpen(false);
  const a11yViolations = audit.violations
    .filter((v) => v.impact === "serious" || v.impact === "critical")
    .map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length, target: v.nodes[0]?.target.join(" ") }));

  const report = {
    mode,
    renderer: rendererBefore,
    userAgent: navigator.userAgent,
    startupFirstOutputPaintedMs: round(firstOutputMs),
    keyEchoParsedMs: { p50: round(percentile(parsed, 50)), p95: round(percentile(parsed, 95)) },
    keyEchoMs: { n: samples.length, p50: round(percentile(samples, 50)), p95: round(percentile(samples, 95)), max: round(samples.at(-1) ?? Number.NaN) },
    throughput,
    ctrlCUnderFloodMs,
    scroll,
    webglLossFallbackOk: fallbackOk,
    pageErrors,
    a11yViolations,
    fontLoaded: document.fonts.check('13px "Geist Mono"'),
    terminalFont: t.term.options.fontFamily,
    ai,
  };
  await invoke("bench_report", { report: JSON.stringify(report) });
}
