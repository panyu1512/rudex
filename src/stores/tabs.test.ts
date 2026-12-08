import { beforeEach, expect, test } from "vitest";
import { label, leaves, removeLeaf, sessionOf, setRatioAt, splitLeaf, useTabs, type PaneNode } from "./tabs";

const s = () => useTabs.getState();

beforeEach(() => useTabs.setState({ tabs: [], active: null, renaming: null }));

test("add activates the new tab", () => {
  const a = s().add(10, "zsh");
  const b = s().add(11, "zsh");
  expect(s().active).toBe(b);
  expect(s().tabs.map(sessionOf)).toEqual([10, 11]);
  expect(a).not.toBe(b);
});

test("closing the active tab focuses the right neighbour, then the left", () => {
  const [a, b, c] = [s().add(1, "x"), s().add(2, "x"), s().add(3, "x")];
  s().activate(b);
  s().close(b);
  expect(s().active).toBe(c);
  s().close(c);
  expect(s().active).toBe(a);
  s().close(a);
  expect(s().active).toBeNull();
  expect(s().tabs).toEqual([]);
});

test("closing an inactive tab keeps the active one", () => {
  const [a, b] = [s().add(1, "x"), s().add(2, "x")];
  s().close(a);
  expect(s().active).toBe(b);
});

test("cycle wraps around", () => {
  const [a, , c] = [s().add(1, "x"), s().add(2, "x"), s().add(3, "x")];
  s().cycle(1);
  expect(s().active).toBe(a);
  s().cycle(-1);
  expect(s().active).toBe(c);
});

test("move and moveActive reorder, clamped to the ends", () => {
  const [a, b, c] = [s().add(1, "x"), s().add(2, "x"), s().add(3, "x")];
  s().move(a, 2);
  expect(s().tabs.map((t) => t.id)).toEqual([b, c, a]);
  s().activate(b);
  s().moveActive(-1);
  expect(s().tabs.map((t) => t.id)).toEqual([b, c, a]);
  s().moveActive(1);
  expect(s().tabs.map((t) => t.id)).toEqual([c, b, a]);
});

test("rename overrides the title; empty restores it", () => {
  const a = s().add(1, "zsh");
  s().setTitle(1, "vim notes.md");
  const first = () => s().tabs.map(label)[0];
  s().rename(a, "  notes  ");
  expect(first()).toBe("notes");
  s().rename(a, " ");
  expect(first()).toBe("vim notes.md");
});

// ---- Panes ----------------------------------------------------------------------------------------------

const leaf = (sessionId: number): PaneNode => ({ kind: "leaf", sessionId });
const tabById = (id: number) => {
  const tab = s().tabs.find((x) => x.id === id);
  if (!tab) throw new Error(`no tab ${id}`);
  return tab;
};

test("splitting puts the new pane after the target, and closing lets the sibling take its place", () => {
  let root = splitLeaf(leaf(1), 1, 2, "row"); // 1 | 2
  root = splitLeaf(root, 2, 3, "col"); // 1 | (2 / 3)
  expect(leaves(root)).toEqual([1, 2, 3]);
  expect(root).toMatchObject({ kind: "split", dir: "row", a: leaf(1), b: { kind: "split", dir: "col", a: leaf(2), b: leaf(3) } });
  const without2 = removeLeaf(root, 2);
  expect(without2).toEqual({ kind: "split", dir: "row", ratio: 0.5, a: leaf(1), b: leaf(3) });
  expect(removeLeaf(leaf(1), 1)).toBeNull();
  expect(removeLeaf(root, 99)).toBe(root);
});

test("ratios are set by path and clamped", () => {
  const root = splitLeaf(splitLeaf(leaf(1), 1, 2, "row"), 2, 3, "col");
  const r = setRatioAt(setRatioAt(root, "", 0.02), "b", 0.7);
  expect(r).toMatchObject({ ratio: 0.1, b: { ratio: 0.7 } });
  expect(setRatioAt(root, "", 2)).toMatchObject({ ratio: 0.9 });
});

test("store: split focuses the new pane, closing panes moves focus, the last one closes the tab", () => {
  const t = s().add(1, "zsh");
  s().split(2, "zsh", "row");
  s().split(3, "vim", "col");
  const tab = () => tabById(t);
  expect(leaves(tab().root)).toEqual([1, 2, 3]);
  expect(sessionOf(tab())).toBe(3);
  expect(label(tab())).toBe("vim");

  s().cycleFocus(1);
  expect(sessionOf(tab())).toBe(1);
  s().cycleFocus(-1);
  expect(sessionOf(tab())).toBe(3);

  s().closePane(3);
  expect(leaves(tab().root)).toEqual([1, 2]);
  expect(sessionOf(tab())).toBe(2);
  s().closePane(1); // not focused: focus stays
  expect(sessionOf(tab())).toBe(2);
  expect(tab().root).toEqual(leaf(2));
  s().closePane(2);
  expect(s().tabs).toEqual([]);
});

test("store: titles and focus follow any pane, not only the first", () => {
  const t = s().add(1, "zsh");
  s().split(2, "zsh", "row");
  s().setTitle(2, "htop");
  s().focusPane(1);
  const tab = tabById(t);
  expect(label(tab)).toBe("zsh");
  expect(tab.titles[2]).toBe("htop");
});
