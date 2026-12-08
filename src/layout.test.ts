import { expect, test } from "vitest";
import { buildTree, MAX_PANES, parseLayout, snapshot } from "./layout";
import type { Tab } from "./stores/tabs";

const tabs: Tab[] = [
  {
    id: 7,
    root: { kind: "split", dir: "row", ratio: 0.3, a: { kind: "leaf", sessionId: 1 }, b: { kind: "leaf", sessionId: 2 } },
    focus: 2,
    titles: { 1: "zsh", 2: "vim" },
    name: "work",
  },
  { id: 8, root: { kind: "leaf", sessionId: 3 }, focus: 3, titles: { 3: "zsh" } },
];
const cwds: Record<number, string> = { 1: "/src/rudex", 2: "/src/rudex/docs" }; // pane 3: no integration

test("snapshot keeps the trees, names, cwds and active tab; round-trips through JSON", () => {
  const layout = snapshot(tabs, 8, (id) => cwds[id]);
  expect(layout).toEqual({
    version: 1,
    startupCwd: "/src/rudex",
    active: 1,
    tabs: [
      { name: "work", root: { kind: "split", dir: "row", ratio: 0.3, a: { kind: "leaf", cwd: "/src/rudex" }, b: { kind: "leaf", cwd: "/src/rudex/docs" } } },
      { root: { kind: "leaf" } },
    ],
  });
  expect(parseLayout(JSON.stringify(layout))).toEqual(layout);
});

test("anything unexpected starts fresh", () => {
  for (const bad of [null, "", "{", "[]", '{"version":2,"tabs":[{"root":{"kind":"leaf"}}]}', '{"version":1,"tabs":[]}', '{"version":1,"tabs":[{"root":{"kind":"split","dir":"diagonal","ratio":0.5}}]}']) {
    expect(parseLayout(bad)).toBeNull();
  }
});

test("ratios are clamped, a bad active index falls back, and huge trees are refused", () => {
  const ok = parseLayout('{"version":1,"active":9,"tabs":[{"root":{"kind":"split","dir":"col","ratio":5,"a":{"kind":"leaf"},"b":{"kind":"leaf"}}}]}');
  expect(ok?.active).toBe(0);
  expect(ok?.tabs[0]?.root).toMatchObject({ ratio: 0.9 });
  let deep: unknown = { kind: "leaf" };
  for (let i = 0; i < MAX_PANES; i++) deep = { kind: "split", dir: "row", ratio: 0.5, a: { kind: "leaf" }, b: deep };
  expect(parseLayout(JSON.stringify({ version: 1, tabs: [{ root: deep }] }))).toBeNull();
});

test("buildTree creates one session per leaf in reading order", async () => {
  const layout = snapshot(tabs, 7, (id) => cwds[id]);
  const calls: (string | undefined)[] = [];
  let next = 100;
  const first = layout.tabs[0];
  if (!first) throw new Error("no tab");
  const { root, titles } = await buildTree(first.root, async (cwd) => {
    calls.push(cwd);
    return { id: next++, title: "zsh" };
  });
  expect(calls).toEqual(["/src/rudex", "/src/rudex/docs"]);
  expect(root).toEqual({ kind: "split", dir: "row", ratio: 0.3, a: { kind: "leaf", sessionId: 100 }, b: { kind: "leaf", sessionId: 101 } });
  expect(titles).toEqual({ 100: "zsh", 101: "zsh" });
});
