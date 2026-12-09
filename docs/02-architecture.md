# Rudex — 02. Architecture

> Status: **validated, implemented up to F5**. Sections 1–8 describe the approved design; **§9 lists the deviations applied while implementing**, which take precedence. Based on [01-requirements.md](01-requirements.md) and these early decisions: blocks as decorations, local only, Claude Code in the MVP, a single developer.

## 1. Principles

1. **Rust is the source of truth** for everything with system state: processes, PTY, configuration and AI data. The webview is a presentation layer **with no access to the filesystem or the network**.
2. **Domain crates without Tauri**: everything is testable headless with `cargo test`. `src-tauri` only wires and translates.
3. **One ordered stream per session**: PTY output and block events travel through the same channel, in order, so markers land on the exact line.
4. **The hot path never touches React**: PTY bytes go straight to the imperative xterm.js instance, never through React state.
5. **Do less**: one developer, side project. Use mature components (xterm.js, portable-pty, rusqlite) and only build what makes the product different (blocks and the AI panel).

## 2. Component diagram

```mermaid
flowchart LR
  subgraph OS["System"]
    SH["Shell zsh/bash/fish<br/>+ integration scripts"]
    AIF["~/.claude/projects/**/*.jsonl"]
    CFG["~/.config/rudex/config.toml<br/>themes/*.toml"]
  end

  subgraph CORE["Rust core (domain crates)"]
    PTY["rudex-pty<br/>spawn · resize<br/>shell integration scripts"]
    SES["rudex-session<br/>Session · Coalescer"]
    AI["rudex-ai-stats<br/>UsageProvider trait<br/>Ingest · SQLite · Pricing"]
    CONF["rudex-config<br/>schema · themes · keymap<br/>hot-reload"]
  end

  subgraph APP["src-tauri (rudex-app)"]
    CMD["#[tauri::command] handlers"]
    CH["ipc::Channel per session<br/>(raw bytes)"]
    EVT["Global events"]
    CAP["capabilities/ (allowlist)"]
  end

  subgraph FE["React 19 + TS (webview)"]
    BR["ipc/ typed bridge<br/>(generated types)"]
    XR["TerminalRegistry<br/>xterm.js + WebGL addon"]
    BD["BlockTracker (OSC 133/7)<br/>+ decorations: gutter · fold"]
    ST["Zustand stores<br/>tabs · paneTree · ui · ai"]
    AIP["AI usage bar + details (lazy)"]
  end

  SH <-->|bytes| PTY
  PTY --- SES
  AIF -->|notify + offset| AI
  CFG -->|notify| CONF

  SES --> CH
  CMD --> SES
  CMD --> AI
  CMD --> CONF
  AI --> EVT
  CONF --> EVT
  CMD -.TS types (ts-rs).-> BR

  CH -->|ArrayBuffer| BR
  EVT --> BR
  BR --> XR
  XR --> BD
  BR --> ST
  ST --> AIP
  XR -->|onData / onResize| BR
  BR -->|invoke| CMD
```

### Hot path (output)

```
PTY reader thread (std::thread, blocking read, 64 KiB buffer)
  └─ Coalescer (bounded mpsc): idle → send at once; continuous output → batch for 4 ms (≤ 256 KiB)
        └─ Channel<InvokeResponseBody::Raw>.send(bytes)  ──►  webview
              └─ term.write(bytes) ─► xterm parser ─► registerOscHandler(133 | 7) ─► BlockTracker (marker on the exact line)
```

- Shell-integration OSC sequences are interpreted by xterm's parser at the exact point of the stream, so block markers land on their line with no framing and no second parser (ADR-0002, revised in F3).
- Ack-based flow control: xterm acknowledges (`session_ack`) the bytes it has parsed and Rust stops sending with > 1 MiB unacknowledged; the reader blocks and the PTY throttles the program. Without it, Ctrl+C under a flood took 3 s (F0).

### Hot path (input)
`xterm.onData` → `invoke('session_write', { id, data })` → `write_all` on the PTY. One Tauri command per keystroke (< 1 ms overhead). Plan B if RNF-02 were missed: a persistent input `Channel`.

### Startup (RNF-01: window < 250 ms, prompt < 400 ms)
1. Tauri `setup()`: load the config (synchronous, < 5 ms) and **prespawn session 0** before the webview finishes loading. Its output is buffered.
2. The window is painted with the theme background, so there is no white flash.
3. The frontend loads the bundled font, gets the config, then calls `session_attach(0, channel)` and receives the buffered output.
4. AI usage is deferred: ingest starts 500 ms after setup and the details panel is a lazy chunk.

## 3. Cargo workspace

| Crate | Kind | Responsibility | Key dependencies | Does not depend on |
|-------|------|----------------|------------------|--------------------|
| `rudex-pty` | lib | Login shell spawn with `portable-pty` (no trait until a second backend exists), terminal environment and **shell integration**: embedded zsh/bash/fish scripts that emit OSC 133/7, installed in the data dir and injected through env/args without touching dotfiles (ADR-0007). | portable-pty | tauri, tokio |
| `rudex-session` | lib | `Session` = PTY + reader/sender/waiter threads + coalescer + ack-based flow control. Output goes to an `OutputSink`, so it does not depend on Tauri. | rudex-pty, rustix | tauri |
| `rudex-ai-stats` | lib | `UsageProvider` trait, Claude Code provider, incremental ingest (per-file cursor → incremental parse → insert-or-ignore), SQLite store, pricing (embedded TOML + override), aggregate queries and the 5-hour window estimate. | rusqlite (bundled), serde_json, time, toml | tauri, network |
| `rudex-config` | lib | `Config` schema (serde + defaults + validation with readable messages), `Theme`, `Keymap` (chord parsing and conflict detection), XDG/macOS paths and the hot-reload watcher. | serde, toml, notify, ts-rs | tauri |
| `src-tauri` (`rudex-app`) | bin | Commands, channels, events, capabilities and managed state (`session.rs`, `config.rs`, `ai.rs`, `bench.rs`). **No domain logic.** | tauri 2, all of the above | — |

Acyclic dependency graph: `pty, config, ai-stats` → `session (pty)` → `app`. Blocks live in the frontend (`src/terminal/blocks.ts`, ADR-0002 revised). No `ipc` or `xtask` crate: payload DTOs live in the crate that defines them (e.g. `rudex-config`) with `#[derive(TS)]`, and auxiliary tasks are tests or CI steps.

## 4. IPC contracts

### 4.1 Commands (request/response, `invoke`) — as implemented

| Command | Input | Output | Notes |
|---------|-------|--------|-------|
| `config_get` | — | `Loaded { config, theme, keymap, errors }` | Called once at startup; later changes arrive as `config-changed`. |
| `session_attach` | `id`, `output: Channel` | `SessionInfo { id, shell }` | For the prespawned session; flushes its buffer. |
| `session_create` | `cols`, `rows`, `output: Channel`, `cwd?` | `SessionInfo` | New tab or pane; a missing `cwd` falls back to HOME. |
| `session_write` | `id`, `data: String` | `()` | Keyboard input and paste (xterm handles bracketed paste). |
| `session_resize` | `id`, `cols`, `rows` | `()` | |
| `session_ack` | `id`, `bytes` | `()` | Flow control. |
| `session_close` | `id` | `()` | SIGHUP to the process group, SIGKILL after 500 ms. |
| `open_url` | `url` | `()` | Only `http(s)`; opened from Rust (`open`/`xdg-open`). |
| `state_load` / `state_save` | — / `json` | `Option<String>` / `()` | Window layout (`<data_dir>/rudex/state.json`, atomic write). Rust reads only `startupCwd`, to prespawn the shell there. |
| `ai_dashboard` | — | `Dashboard` | Totals, 30-day series, projects, models, 5-hour window, status. |
| `ai_session` | `cwd`, `sinceMs` | `Option<SessionSummary>` | The assistant session a pane is running (RF-10). |
| `ai_reindex` | — | `()` | Rebuilds the usage cache from the logs. |
| `bench_mode`, `bench_mark`, `bench_report` | — | — | Benchmark/smoke harness (`RUDEX_BENCH`). |

Commands return `Result<T, String>`.

### 4.2 Per-session channel (`tauri::ipc::Channel<InvokeResponseBody>`, binary)

Every message is **raw PTY bytes** (ArrayBuffer), batched by the coalescer. No framing: block events (OSC 133/7) travel inside the stream itself and xterm's parser interprets them, so their order relative to the output is exact by construction. Session end arrives as the global `session-exited` event.

### 4.3 Global events (`emit`)

| Event | Payload | Source |
|-------|---------|--------|
| `config-changed` | `Loaded` | rudex-config watcher |
| `session-exited` | session id | session waiter |
| `ai-updated` | — | AI ingest (after new records) |

### 4.4 Type generation
`ts-rs` writes `src/ipc/bindings/*.ts` (payload types) during `cargo test`; command wrappers are hand-written in `src/ipc/commands.ts` (ADR-0004). A CI step after the tests fails if `src/ipc/bindings` has uncommitted changes.

## 5. Data model

```ts
// src/terminal/blocks.ts (frontend: ADR-0002 revised in F3)
interface Block {
  id: number;                       // monotonic per terminal
  state: "prompt" | "running" | "finished" | "abandoned";
  prompt: IMarker; output?: IMarker; end?: IMarker;   // xterm markers: they follow their line as it scrolls
  command?: string; cwd?: string; exitCode?: number;
  startedAt?: number; finishedAt?: number;            // duration is derived
  usedAltScreen: boolean;           // vim, claude… → no output in the normal buffer: no fold, no copy output
  truncated: boolean;               // dropped by the scrollback
}
// Output is not duplicated: it is read from the xterm buffer between markers.
```

```ts
// The frontend owns layout and UI; Rust owns sessions.
interface Tab { id: TabId; root: PaneNode; title: string; name?: string }
type PaneNode =
  | { kind: "leaf"; sessionId: SessionId }
  | { kind: "split"; dir: "row" | "col"; ratio: number; a: PaneNode; b: PaneNode };
// Every tab is a single leaf so far; splits only add UI, the model does not change.
```

```rust
// rudex-ai-stats
pub struct UsageRecord {
    pub dedup_key: String,          // Claude Code: message.id + requestId (responses are logged several times)
    pub ts_ms: i64,
    pub session: Option<String>,
    pub project: Option<String>,    // cwd
    pub model: String,
    pub tokens: Tokens,
}
pub struct Tokens { pub input: u64, pub output: u64, pub cache_write_5m: u64, pub cache_write_1h: u64, pub cache_read: u64 }
// Cost is computed when queried, so a price change re-prices the whole history.
```

### Provider trait (as implemented)

```rust
pub trait UsageProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// Directories to scan (and watch). Missing ones are simply empty.
    fn roots(&self) -> Vec<PathBuf>;
    fn wants(&self, path: &Path) -> bool;
    /// Record, Skip (no usage) or Unrecognized (counted, never fatal).
    fn parse_line(&self, line: &str) -> Line;
}
```

The generic ingest keeps a cursor per file (inode + offset), consumes complete lines only, re-reads a file that shrank or was replaced, and relies on `PRIMARY KEY (provider, dedup_key)` so re-reading never double counts.

### SQLite schema (`<data_dir>/rudex/usage.db`)

```
usage(provider, dedup_key, ts, session, project, model, input, output, cw5, cw1h, cr,
      PRIMARY KEY (provider, dedup_key)) WITHOUT ROWID
cursors(provider, path, inode, offset, PRIMARY KEY (provider, path))
provider_stats(provider PRIMARY KEY, unrecognized, last_ingest)
INDEX usage(provider, ts)
```

WAL mode. Versioned with `PRAGMA user_version`: a schema change drops and rebuilds it. The database is a **rebuildable cache**: deleting it only costs a re-ingest.

## 6. Security

- **Capabilities** (`src-tauri/capabilities/main.json`): only the `core:event` and `core:window` defaults plus our own commands. No `plugin-fs`, `plugin-shell`, `plugin-http` or `plugin-opener` in the webview.
- **CSP**: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src ipc: http://ipc.localhost`.
- **No network**: no HTTP client in the dependency graph (`cargo deny` bans `reqwest`, `hyper`, `ureq`, `isahc`, `curl`). In CI, the Linux smoke job runs the app under `strace -e trace=connect` and fails on any IPv4/IPv6 `connect`.
- **Escape sequences**: OSC 8 links and detected URLs open only if `http(s)`, through Rust; titles from programs are sanitized (control and bidi characters, max 80); OSC 52 is not supported (programs get no clipboard access).
- **AI paths**: only the roots declared by each provider are read, and symlinks are not followed.

## 7. Test strategy (as implemented)

| Level | What | Where |
|-------|------|-------|
| Unit | Config, themes and keymap parsing; Claude Code JSONL parser; pricing; dashboard aggregates and 5-hour windows; URL validation | each crate |
| Golden | Anonymized Claude Code JSONL fixtures for two log versions; chord vectors shared by Rust and TS | `crates/rudex-ai-stats/fixtures/`, `src/keymap.vectors.json` |
| Integration | Real PTY: output, exit codes, flow control, SIGHUP/SIGKILL of the process group; real zsh/bash/fish emitting OSC 133/7 with a throwaway HOME; incremental ingest with appends and truncation | `crates/*/tests/`, `crates/rudex-ai-stats/src/ingest.rs` |
| Frontend | Vitest: tab store, keymap, block state machine on `@xterm/headless` (xterm's real parser), formatting, title sanitizing | `src/**/*.test.ts` |
| Performance | Session throughput floor and 100 MB ingest budget (ignored by default, run in release in CI); bundle size budget | `crates/*/tests`, `ci.yml` |
| Smoke | The real app in bench `smoke` mode on macOS and Linux (xvfb), plus `strace` for RNF-07 | `ci.yml`, `scripts/check-smoke.mjs` |

## 8. ADRs

| # | Decision | File |
|---|----------|------|
| 0001 | Rendering: xterm.js (WebGL) in the webview | [adr/0001-rendering.md](adr/0001-rendering.md) |
| 0002 | VT parser: xterm.js only (revised in F3: OSC handled in the frontend) | [adr/0002-vt-parser.md](adr/0002-vt-parser.md) |
| 0003 | PTY: `portable-pty` | [adr/0003-pty.md](adr/0003-pty.md) |
| 0004 | IPC: ordered binary channel per session + typed commands | [adr/0004-ipc.md](adr/0004-ipc.md) |
| 0005 | Frontend state: Zustand + imperative terminal registry | [adr/0005-frontend-state.md](adr/0005-frontend-state.md) |
| 0006 | Storage: SQLite (cache) + TOML (config) | [adr/0006-storage.md](adr/0006-storage.md) |
| 0007 | Shell integration: embedded scripts injected through env | [adr/0007-shell-integration.md](adr/0007-shell-integration.md) |

## 9. Deviations applied while implementing
| Phase | Deviation | Reason |
|-------|-----------|--------|
| F1 | `rudex-pty` without a `PtyBackend` trait: functions over portable-pty | Only one backend; the trait comes if a second one appears. |
| F1 | No frame codec in `rudex-term` yet | In F1 only output bytes travel; framing was planned for F3 with block events (later dropped, see F3). |
| F1 | No tauri-specta: hand-written TS wrappers in `src/ipc/commands.ts` | tauri-specta cannot type the binary channel and F1 had only 5 commands with primitive arguments. |
| F1 | A shell that exits closes the app | Single window; from F2 it closes its tab. |
| F2 | ts-rs instead of tauri-specta (payload types only) | tauri-specta is still an RC and cannot type the binary channel (ADR-0004). |
| F2 | Tab title: OSC 0/2 or the shell name | The foreground process needs `libproc` (`unsafe`) on macOS; postponed. |
| F2 | A shell that exits closes its tab; the last one closes the app | Standard behavior of tabbed terminals. |
| F3 | **Blocks in the frontend** (xterm `registerOscHandler`); no `rudex-term`, `rudex-blocks` or framing | User decision (ADR-0002 revised): xterm's parser already places the OSC on its line; half the code. Blocks do not survive a webview reload. |
| F3 | Fold = an overlay that covers the output; the space remains | xterm cannot hide lines of its grid; a real fold needs our own renderer (ADR-0001). |
| F3 | bash < 4.4 (the macOS one) has no blocks | No `PS0`: a command cannot be told apart from an empty Enter. zsh, fish and bash ≥ 4.4 have full blocks. |
| F4 | Line-based `UsageProvider` (`roots`, `wants`, `parse_line`); the generic ingest owns cursors and SQLite | Less code per provider: Codex and Gemini also write JSONL. To be extended if a provider is not line-based (opencode). |
| F4 | A single `ai_dashboard` command (+ `ai_reindex`) instead of `ai_summary`/`ai_timeseries`/`ai_breakdown`/`ai_window`/`ai_providers` | The panel asks for everything at once; ~3 ms with real data. |
| F4 | SQLite schema versioned with `PRAGMA user_version`; on change it is dropped and rebuilt | It is a cache derived from the logs: no need for `rusqlite_migration`. |
| F4 | Long context with a fixed 100K prompt-token threshold | The only case in the price table (Haiku 5.5), and it lets SQL group by it. |
| F4 | AI usage as a fixed bottom bar + overlay details instead of a side panel | A side panel resized the terminal (shell redraw and reflow on every toggle). |
| F5 | Performance budgets as **generous absolute floors** (bundle ≤ 750 KB, session ≥ 12 MiB/s, 100 MB ingest < 3 s, warm smoke startup < 5 s on a macOS VM and < 10 s on Linux under xvfb, after an untimed warm-up launch; the strace run is not timed; on Linux the app runs under `dbus-run-session` with `NO_AT_BRIDGE=1`, since without a session bus GTK's accessibility bridge stalls startup ~25 s) instead of "regression > 10 %" | On shared runners the noise exceeds 10 %. The numbers go to the job summary to watch the trend. |
| F5 | No OSC 52 support (programs can neither read nor write the clipboard) | Safer than "write with confirmation", and nobody asked for it. xterm 6 ignores it without `addon-clipboard`. |
| F6 | Splits render the active tab's pane tree; terminals are moved between pane slots and an off-screen parking lot (not `display:none`, where xterm cannot measure) | Keeps each xterm instance and its scrollback across splits, closes and tab switches. |
| F6 | `close_tab` closes the focused pane (the tab when it is the last one); pane focus on macOS is ⌥⌘←/→ rather than ⌘[ / ⌘] | Standard in tabbed terminals; `[` and `]` need Option on many keyboard layouts. |
| F6 | Pane ↔ AI session (RF-10) from the pane's running block (`claude …` command, its start time and cwd) matched to the first session logged in that directory after it started, instead of the process tree | No `libproc`/`unsafe` on macOS. Limits: needs shell integration; a resumed session (`claude --resume`) or two sessions started in the same directory at the same moment are not told apart. |
| F6 | Screen reader mode is opt-in (`[terminal] screen_reader`), not detected | A webview cannot tell whether a screen reader is running, and xterm's accessibility tree costs on every write. |
| F6 | Accessibility is audited by axe-core inside the smoke run (lazy chunk, bench mode only); serious/critical violations fail CI | Audits the real UI on both WebViews, not a test DOM. |
| F6 | Local log (RNF-10) is a std-only leveled writer to `<app_log_dir>/rudex.log`, rotated at startup past 1 MiB, instead of `tracing` | Only rare warnings are logged: no spans or extra crates needed. Use `tracing` + `tracing-appender` if per-event logging is added. |
| F6 | Providers are toggled with one boolean each under `[ai]` (RF-09); disabling applies at once in the UI, re-enabling on restart | Ingest and watchers start once at launch; a disabled provider's logs are never opened. |
| F6 | opencode (≥ 2.x, SQLite) has its own ingest beside the line-based trait: read-only, `json_extract` only, cursor = latest `time_updated`, upsert per response | Its storage is a database, not logs. Message text never leaves SQLite; credential tables are never queried. |
| F6 | Costs use the provider's own figure when it reports one (`usage.cost`, opencode), else `pricing.toml`. `ai_dashboard(provider)` serves one assistant or all of them (the panel's tabs); the 5-hour window and the pane session are Claude's only | opencode runs any model from any provider: no local price table can cover them. The window is Claude's own limit. |
| F5 | macOS signed *ad hoc*, not notarized; Homebrew postponed | No Apple Developer account. Official casks require notarization. |
| F5 | The throughput bottleneck is the macOS PTY read (~36 MiB/s for the session alone), not xterm (~80 MiB/s) | Measured with `crates/rudex-session/tests/throughput.rs`. If more is needed, optimize the read (reused buffers, larger reads). |

## 10. Out of scope (explicit)
Card-style blocks and a custom input editor · Windows/ConPTY · remote providers or APIs · sync between machines · blocks over ssh (without remote integration it degrades to RF-05) · native renderer (wgpu) · in-app updater (the "no network" rule) · restoring the scrollback.
