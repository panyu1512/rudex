import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { mountTerminal } from "./terminal/registry";
import { onParsed, runBench } from "./bench";

export function App() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    void (async () => {
      let first = true;
      let firstOutputMs = Promise.resolve(0);
      const t = await mountTerminal(el, (chunk) => {
        if (first) {
          first = false;
          // Wait one frame so the mark lands after the first output is rendered.
          firstOutputMs = new Promise((r) => requestAnimationFrame(() => r(invoke<number>("bench_mark", { label: "first_output_painted" }))));
        }
        onParsed(chunk);
      });
      if (await invoke<boolean>("bench_enabled")) {
        await new Promise((r) => setTimeout(r, 300));
        await runBench(t, await firstOutputMs);
      }
    })();
  }, []);

  return <main ref={ref} style={{ position: "fixed", inset: 0, padding: 6, background: "#0e0f12" }} />;
}
