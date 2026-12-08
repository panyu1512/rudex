import { expect, test } from "vitest";
import { blockAnnouncement, nextTabIndex } from "./a11y";
import type { Block } from "./terminal/blocks";

test("tab keyboard navigation wraps and jumps to the ends", () => {
  expect(nextTabIndex("ArrowRight", 2, 3)).toBe(0);
  expect(nextTabIndex("ArrowLeft", 0, 3)).toBe(2);
  expect(nextTabIndex("Home", 2, 3)).toBe(0);
  expect(nextTabIndex("End", 0, 3)).toBe(2);
  expect(nextTabIndex("a", 0, 3)).toBeUndefined();
  expect(nextTabIndex("ArrowRight", 0, 0)).toBeUndefined();
});

test("a block is announced as its command and outcome", () => {
  const marker = { line: 0, id: 0, isDisposed: false, dispose() {}, onDispose: () => ({ dispose() {} }) };
  const b: Block = { id: 1, state: "finished", prompt: marker, command: "git push", exitCode: 1, startedAt: 0, finishedAt: 2300, cwd: "/home/me/src", usedAltScreen: false, truncated: false };
  expect(blockAnnouncement(b, "/home/me")).toBe("git push · exit 1 · 2.3 s · ~/src");
});
