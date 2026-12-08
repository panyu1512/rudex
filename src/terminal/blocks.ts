// Command blocks from shell integration (OSC 133 / OSC 7, see crates/rudex-pty/shell). xterm calls the handlers at
// the exact point of the stream where the sequence appears, so markers land on the right line (ADR-0002, revised).
import type { IDisposable, IMarker } from "@xterm/xterm";

/** The part of xterm's API the tracker needs; satisfied by both the browser and the headless Terminal. */
export interface BlockTerminal {
  parser: { registerOscHandler(ident: number, callback: (data: string) => boolean): IDisposable };
  registerMarker(cursorYOffset?: number): IMarker | undefined;
  buffer: {
    active: {
      type: string;
      baseY: number;
      cursorY: number;
      cursorX: number;
      getLine(y: number): { isWrapped: boolean; translateToString(trimRight?: boolean): string } | undefined;
    };
    onBufferChange(listener: (buffer: { type: string }) => void): IDisposable;
  };
}

export type BlockState = "prompt" | "running" | "finished" | "abandoned";

export interface Block {
  id: number;
  state: BlockState;
  prompt: IMarker;
  /** First output line (set on C). */
  output?: IMarker;
  /** Line after the output (set on D). */
  end?: IMarker;
  /** The output's last line had no newline, so `end` is that line itself. */
  endPartial?: boolean;
  command?: string;
  cwd?: string;
  exitCode?: number;
  startedAt?: number;
  finishedAt?: number;
  /** Full-screen program (vim, claude…): its output is not in the normal buffer. */
  usedAltScreen: boolean;
  /** Scrolled out of the scrollback (or cleared): lines are gone. */
  truncated: boolean;
}

export class BlockTracker {
  readonly blocks: Block[] = [];
  /** Last directory reported by the shell (OSC 7); undefined without shell integration. */
  cwd: string | undefined;
  private nextId = 1;
  private readonly listeners = new Set<(block: Block) => void>();
  private readonly disposables: IDisposable[];

  constructor(
    private readonly term: BlockTerminal,
    private readonly now: () => number = Date.now,
  ) {
    this.disposables = [
      term.parser.registerOscHandler(133, (data) => {
        this.on133(data);
        return true;
      }),
      term.parser.registerOscHandler(7, (data) => {
        this.cwd = parseCwd(data) ?? this.cwd;
        return true;
      }),
      term.buffer.onBufferChange((buffer) => {
        const b = this.blocks.at(-1);
        if (buffer.type === "alternate" && b?.state === "running" && !b.usedAltScreen) {
          b.usedAltScreen = true;
          this.emit(b);
        }
      }),
    ];
  }

  onChange(listener: (block: Block) => void): IDisposable {
    this.listeners.add(listener);
    return { dispose: () => this.listeners.delete(listener) };
  }

  dispose(): void {
    for (const d of this.disposables) d.dispose();
    this.listeners.clear();
  }

  /** Buffer lines [start, end] covered by the block, or undefined if it scrolled away. */
  range(b: Block): { start: number; end: number } | undefined {
    if (b.prompt.line < 0) return undefined;
    const active = this.term.buffer.active;
    const after = b.end && b.end.line >= 0 ? b.end.line + (b.endPartial ? 1 : 0) : active.baseY + active.cursorY + 1;
    return { start: b.prompt.line, end: Math.max(b.prompt.line, after - 1) };
  }

  /** The command's output as plain text (wrapped lines joined). */
  outputText(b: Block): string {
    if (!b.output || b.output.line < 0) return "";
    const range = this.range(b);
    if (!range) return "";
    const active = this.term.buffer.active;
    let text = "";
    for (let y = b.output.line; y <= range.end; y++) {
      const line = active.getLine(y);
      if (!line) break;
      text += (y > b.output.line && !line.isWrapped ? "\n" : "") + line.translateToString(true);
    }
    return text.replace(/\n+$/, "");
  }

  private emit(b: Block): void {
    for (const l of this.listeners) l(b);
  }

  private on133(data: string): void {
    const [kind, ...rest] = data.split(";");
    const last = this.blocks.at(-1);
    switch (kind) {
      case "A": {
        if (last?.state === "prompt") {
          // Nothing ran (empty Enter, Ctrl+C at the prompt): drop the empty block.
          this.blocks.pop();
          last.state = "abandoned";
          last.prompt.dispose();
          this.emit(last);
        } else if (last?.state === "running") {
          last.state = "abandoned"; // the shell never reported the end
          this.emit(last);
        }
        const prompt = this.term.registerMarker(0);
        if (!prompt) return;
        const block: Block = { id: this.nextId++, state: "prompt", prompt, usedAltScreen: false, truncated: false };
        if (this.cwd !== undefined) block.cwd = this.cwd;
        prompt.onDispose(() => {
          if (block.state === "abandoned") return;
          block.truncated = true;
          this.emit(block);
        });
        this.blocks.push(block);
        this.emit(block);
        return;
      }
      case "C": {
        if (last?.state !== "prompt") return;
        const command = unescapeCommand(rest.join(";"));
        if (command) last.command = command;
        last.startedAt = this.now();
        last.state = "running";
        const output = this.term.registerMarker(0);
        if (output) last.output = output;
        this.emit(last);
        return;
      }
      case "D": {
        if (last?.state !== "running") return; // bash also reports D after an empty Enter
        const code = Number.parseInt(rest[0] ?? "", 10);
        if (!Number.isNaN(code)) last.exitCode = code;
        last.finishedAt = this.now();
        last.state = "finished";
        last.endPartial = this.term.buffer.active.cursorX > 0;
        const end = this.term.registerMarker(0);
        if (end) last.end = end;
        this.emit(last);
        return;
      }
    }
  }
}

/** Inverse of the shells' escaping: `\\` → `\`, `\n` → newline. */
export const unescapeCommand = (s: string) => s.replace(/\\([\\n])/g, (_m, c: string) => (c === "n" ? "\n" : "\\"));

/** `file://host/path` → `/path` (shells send the path raw, not percent-encoded). */
export function parseCwd(data: string): string | undefined {
  return /^file:\/\/[^/]*(\/.*)$/.exec(data)?.[1];
}

/** `exit 1 · 2.3 s · ~/src` */
export function describe(b: Block, home?: string): string {
  const parts: string[] = [];
  if (b.state === "running") parts.push("running");
  else if (b.exitCode !== undefined) parts.push(`exit ${b.exitCode}`);
  if (b.startedAt !== undefined && b.finishedAt !== undefined) parts.push(`${((b.finishedAt - b.startedAt) / 1000).toFixed(1)} s`);
  if (b.cwd) parts.push(home && b.cwd.startsWith(home) ? `~${b.cwd.slice(home.length)}` : b.cwd);
  if (b.usedAltScreen) parts.push("full-screen");
  if (b.truncated) parts.push("truncated");
  return parts.join(" · ");
}

/** Whether a command line starts Claude Code (`claude …`, `npx @anthropic-ai/claude-code`, after `VAR=value`s). */
export function isClaudeCommand(command: string): boolean {
  const words = command.trim().split(/\s+/).filter((w) => !/^[A-Za-z_][A-Za-z0-9_]*=/.test(w));
  const [first, second] = words;
  const base = (w: string | undefined) => w?.split("/").at(-1);
  if (base(first) === "claude") return true;
  return ["npx", "bunx", "pnpx"].includes(base(first) ?? "") && /^@anthropic-ai\/claude-code(@|$)/.test(second ?? "");
}
