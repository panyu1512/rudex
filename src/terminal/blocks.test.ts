import { beforeEach, expect, test } from "vitest";
import { Terminal } from "@xterm/headless";
import { BlockTracker, describe as describeBlock, parseCwd, unescapeCommand } from "./blocks";

const OSC = (s: string) => `\x1b]${s}\x07`;
let term: Terminal;
let tracker: BlockTracker;
let clock = 0;
const write = (s: string) => new Promise<void>((r) => term.write(s, r));
const nth = (i: number) => {
  const b = tracker.blocks[i];
  if (!b) throw new Error(`no block ${i}`);
  return b;
};

/** What zsh/fish emit around one command (prompt, typed line, output, exit). */
const run = (command: string, output: string, exit: number) =>
  `${OSC("7;file://host/tmp/dir")}${OSC("133;A")}$ ${command}\r\n${OSC(`133;C;${command}`)}${output}${OSC(`133;D;${exit}`)}`;

beforeEach(() => {
  term = new Terminal({ cols: 40, rows: 10, scrollback: 100, allowProposedApi: true });
  clock = 1000;
  tracker = new BlockTracker(term, () => (clock += 500));
});

test("a finished command becomes a block with exit code, cwd, duration and output", async () => {
  await write(run("echo hi", "hi\r\nthere\r\n", 0));
  const b = nth(0);
  expect(b).toMatchObject({ state: "finished", command: "echo hi", exitCode: 0, cwd: "/tmp/dir" });
  expect(tracker.outputText(b)).toBe("hi\nthere");
  expect(describeBlock(b, "/tmp")).toBe("exit 0 · 0.5 s · ~/dir");
});

test("failing command, then the next prompt opens a new block", async () => {
  await write(run("false", "", 1) + OSC("133;A") + "$ ");
  expect(tracker.blocks.map((b) => [b.state, b.exitCode])).toEqual([
    ["finished", 1],
    ["prompt", undefined],
  ]);
});

test("empty Enter leaves no block, and a D without C is ignored (bash)", async () => {
  await write(`${OSC("133;A")}$ \r\n${OSC("133;D;0")}${OSC("133;A")}$ `);
  expect(tracker.blocks).toHaveLength(1);
  expect(nth(0).state).toBe("prompt");
});

test("a command without D is abandoned at the next prompt", async () => {
  await write(`${OSC("133;A")}$ x\r\n${OSC("133;C;x")}${OSC("133;A")}`);
  expect(nth(0).state).toBe("abandoned");
});

test("full-screen programs are flagged", async () => {
  await write(run("vim", "\x1b[?1049hEDITOR\x1b[?1049l", 0));
  expect(nth(0).usedAltScreen).toBe(true);
});

test("output without a trailing newline is kept", async () => {
  await write(run("printf x", "partial", 0));
  expect(tracker.outputText(nth(0))).toBe("partial");
});

test("wrapped lines are joined", async () => {
  const long = "a".repeat(50); // 40 columns: wraps once
  await write(run("long", `${long}\r\n`, 0));
  expect(tracker.outputText(nth(0))).toBe(long);
});

test("blocks scrolled out of the scrollback are truncated", async () => {
  await write(run("old", "x\r\n", 0));
  await write("line\r\n".repeat(150));
  expect(nth(0).truncated).toBe(true);
  expect(tracker.range(nth(0))).toBeUndefined();
});

test("escaping and cwd parsing", () => {
  expect(unescapeCommand("for x in a\\nb; echo 'a\\\\b'")).toBe("for x in a\nb; echo 'a\\b'");
  expect(parseCwd("file://my-host/Users/me/my dir")).toBe("/Users/me/my dir");
  expect(parseCwd("garbage")).toBeUndefined();
});

test("Claude Code commands are recognized", async () => {
  const { isClaudeCommand } = await import("./blocks");
  for (const yes of ["claude", "claude --resume", "/opt/homebrew/bin/claude -p hi", "ANTHROPIC_MODEL=x claude", "npx @anthropic-ai/claude-code", "bunx @anthropic-ai/claude-code@latest"]) {
    expect(isClaudeCommand(yes), yes).toBe(true);
  }
  for (const no of ["claudette", "echo claude", "vim claude.md", "npx cowsay", ""]) {
    expect(isClaudeCommand(no), no).toBe(false);
  }
});
