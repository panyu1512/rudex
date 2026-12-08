import { beforeEach, expect, test } from "vitest";
import { label, sessionOf, useTabs } from "./tabs";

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
