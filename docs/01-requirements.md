# Rudex — 01. Requirements analysis (validated)

## Context
The `rudex` repo started empty (greenfield): only `.agents/skills` and `skills-lock.json`, no code to reuse. This document was **Deliverable 1**; deliverables 2–4 (architecture, roadmap, structure/stubs) were produced one at a time, each **after validation**.

---

> Requirement IDs keep their original acronyms (**RF** = functional, **RNF** = non-functional): code, CI and commits refer to them.

## 1. Functional requirements (refined)

| ID | Requirement | Detail / verifiable criterion |
|----|-------------|-------------------------------|
| RF-01 | Native PTY | Spawn the login shell (zsh/bash/fish) with `TERM=xterm-256color`, `COLORTERM=truecolor`; resize (SIGWINCH), signals, clean shutdown and child reaping. |
| RF-02 | Full VT/ANSI emulation | SGR 256/truecolor, alt-screen (vim, htop; **Claude Code/Codex are TUIs**), bracketed paste, mouse reporting (SGR 1006), OSC 8 hyperlinks, OSC 52 clipboard (with permission), Unicode/emoji/wide graphemes, optional ligatures. |
| RF-03 | Shell integration | Automatically injected scripts (zsh via `ZDOTDIR`, bash via `--rcfile`, fish via `XDG_DATA_DIRS`/`vendor_conf.d`) that emit OSC 133 A/B/C/D and OSC 7 (cwd). Must coexist with starship, powerlevel10k, oh-my-zsh. |
| RF-04 | Command blocks | Block = prompt + command + output + metadata (exit code, start/end, duration, cwd, shell). Operations: navigate (prev/next), select, copy command / output / both, collapse/expand, re-run. Visual state (ok/error/running). |
| RF-05 | Degrade without integration | If the shell emits no OSC 133 (remote ssh, `sudo -s`, unknown shell) → classic terminal mode without blocks, nothing breaks. |
| RF-06 | Tabs | Create/close/reorder/rename; dynamic title (OSC 0/2 or foreground process). Internal model ready for a **pane tree** (splits) even though the MVP UI only exposes tabs. |
| RF-07 | AI panel: metrics | Input/output/cache-write/cache-read tokens, estimated cost, active model, number of sessions/messages; aggregated by day, project, model and provider. |
| RF-08 | AI panel: usage window | Estimated consumption within the limit window (e.g. Claude's 5-hour blocks) and the "current session". Explicitly labeled as an **estimate**. |
| RF-09 | Pluggable providers | One Rust trait per provider (source discovery, incremental parsing, normalization to `UsageRecord`). Enabled/disabled in config. |
| RF-10 | Tab ↔ AI session correlation | (Nice to have) detect that `claude`/`codex`/… is running in a tab (process tree + cwd) and show live metrics for that session. |
| RF-11 | TOML configuration | `~/.config/rudex/config.toml` with validation, defaults, hot-reload, readable errors. |
| RF-12 | Themes | Palettes (16 ANSI + fg/bg/cursor/selection) + UI tokens; themes as importable TOML files. |
| RF-13 | Keybindings | Declarative keymap, conflict detection, per-platform defaults (⌘ on macOS, Ctrl+Shift on Linux). |
| RF-14 | Terminal basics | Scrollback search, selection/copy, clickable URLs, font zoom, configurable scrollback. |

## 2. Non-functional requirements

| ID | Requirement | Target metric / how it is measured |
|----|-------------|------------------------------------|
| RNF-01 | Startup | Window visible with the theme background in < 250 ms; usable prompt in < 400 ms on Apple Silicon macOS (cold start). Linux: set after the F0 measurement. |
| RNF-02 | Input latency | Key→pixel p95 < 16 ms (one frame at 60 Hz); stretch goal < 8 ms. Measured with a typometer-like harness. |
| RNF-03 | Throughput | `cat` of 100 MB / `yes` for 10 s without freezing the UI; UI at ≥ 55 fps during a flood; memory bounded by the scrollback. |
| RNF-04 | Scrolling | Smooth scrolling with 100k+ scrollback lines and thousands of blocks (virtualization). |
| RNF-05 | Modularity | Cargo workspace; domain crates **without a Tauri dependency**, testable headless with `cargo test`. |
| RNF-06 | Security | Minimal Tauri capability allowlist (no `fs`, `shell`, `http` plugins exposed to the webview); strict CSP; typed IPC; AI data read only in Rust, only locally, no telemetry. |
| RNF-07 | Privacy | Zero outbound network traffic by default (verifiable in CI with a sandbox/`nettop`/strace test). |
| RNF-08 | Quality | `clippy -D warnings` (selective pedantic), `rustfmt`, `eslint` + strict `tsc --noEmit`, unit + integration tests (real PTY in CI), CI matrix macOS (arm64) + Linux (x86_64). |
| RNF-09 | Portability | macOS ≥ 13, Linux with WebKitGTK 4.1 (X11 and Wayland). |
| RNF-10 | Internal observability | Leveled `tracing`; rotated local log; nothing remote. |

## 3. Assumptions

1. A single developer, side project; estimates are relative (points/T-shirt sizes).
2. Local single-user use; no sync between machines.
3. AI CLI log formats **are not public contracts** and will change; versioned, tolerant parsers are acceptable.
4. Candidate AI data sources (validated in deliverable 2):
   - **Claude Code**: `~/.claude/projects/<cwd-slug>/<session>.jsonl` → `message.usage` (`input_tokens`, `output_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`), `message.model`, `timestamp`, `cwd`, `sessionId`. Deduplicate by `message.id`/`requestId`.
   - **Codex CLI**: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` → `token_count` events (cumulative; must be differenced), model in `turn_context`.
   - **Gemini CLI**: `~/.gemini/tmp/<project-hash>/` (chats/logs) and optional local file telemetry; partial token coverage.
   - **opencode**: `~/.local/share/opencode/storage/` (JSON per message with `tokens` and `cost`).
   - Prices: a local versioned table (embedded TOML + user override), never downloaded automatically.
5. The "limit window usage" is not exposed locally → it is **estimated** from the records.
6. Initial distribution: signed macOS binaries (.dmg) and Linux (AppImage/.deb); auto-update outside the MVP.

## 4. Risks

| # | Risk | Prob. | Impact | Mitigation |
|---|------|-------|--------|------------|
| R1 | **Blocks vs. rendering**: a classic emulator is a single grid; "card" style blocks require segmenting the grid by OSC 133, and clash with alt-screen, reflow and output that rewrites earlier lines. | High | High | Central decision of the rendering ADR (xterm.js + decorations/markers vs. `alacritty_terminal` in Rust with a grid per block). Technical spike before the MVP. |
| R2 | **Tauri IPC throughput**: JSON events saturate under floods. | High | High | `tauri::ipc::Channel` with a binary payload, per-frame coalescing (~8–16 ms), back-pressure in the PTY reader. |
| R3 | **WebKitGTK on Linux**: slower WebGL/Canvas, compositing bugs (Wayland/NVIDIA), slower startup → RNF-01/02 at risk. | High | High | Early benchmark; Canvas/DOM renderer fallback; document `WEBKIT_DISABLE_DMABUF_RENDERER`. |
| R4 | RNF-01 startup with a webview + React bundle. | Medium | Medium | Window pre-painted with the theme color, PTY spawned in parallel with webview load, minimal bundle with code-splitting (lazy AI panel). |
| R5 | AI log formats change without notice. | High | Medium | Tolerant parsers (`serde` with optional fields), fixture tests per version, an "unrecognized lines" metric. |
| R6 | Shell integration breaks user setups (p10k instant prompt, starship, plugins). | Medium | Medium | Non-invasive injection chained to the original rc; opt-out; test matrix with popular prompts. |
| R7 | Wrong estimated cost (prices change, tiers, cache, batch). | High | Low | Label it "estimated", versioned and editable price table. |
| R8 | Large AI files (GBs of JSONL). | Medium | Medium | Incremental ingest by offset + SQLite index; debounced watcher. |
| R9 | macOS signing/notarization and sandbox restrict access to `~/.claude` etc. | Medium | Medium | Distribute outside the App Store (no App Sandbox), with hardened runtime. |
| R10 | Escape sequence security (OSC 52, hyperlinks, malicious titles). | Medium | Medium | OSC 52 read disabled, write with confirmation; sanitize titles/URLs. |

## 5. Decisions already made
- **Blocks**: classic terminal + blocks as OSC 133 decorations on the scrollback (gutter, collapse, copy). Warp-style cards are out of scope → R1 drops to medium impact.
- **Network**: local only, **absolute**. No remote provider; limit window and cost are always estimates. RNF-07 becomes a mandatory CI test.
- **AI in the MVP**: **Claude Code** only. Codex, Gemini and opencode move to v1, but the trait is designed for them from the start.
- **Team**: 1 developer, side project → roadmap in small, shippable milestones, with T-shirt size estimates and bounded spikes.

## 6. Open questions → resolved (criterion: what is standard in current terminals)

| # | Question | Decision | Why |
|---|----------|----------|-----|
| 1 | Reference Linux | Ubuntu 24.04 LTS and stable Fedora, **Wayland first** (GNOME/KDE), X11 supported. WebKitGTK 4.1 as the only webview. Packages: AppImage, .deb and .rpm (what the Tauri bundler produces). | It is what Tauri v2 supports out of the box and what Ghostty or WezTerm use. |
| 2 | License | **MIT OR Apache-2.0** (dual). | The Rust ecosystem convention, compatible with xterm.js (MIT), vte and portable-pty. |
| 3 | Restore sessions in v1 | Only the **tab layout and each tab's cwd**. Not the scrollback. | What Ghostty and WezTerm do. Restoring content would mean serializing buffers and writing possibly sensitive output to disk. |
| 4 | ssh with blocks | **Out of scope.** Remote sessions degrade to the classic terminal (RF-05). | It requires installing the integration on the remote host. Kitty and Ghostty offer it as a later extra. |
| 5 | Auto-update | **No in-app updater.** Distribution through GitHub Releases, a Homebrew cask and the .deb/.rpm packages; package managers handle updates. | The "nothing leaves the machine" rule is absolute, and an updater makes network requests. |
| — | Block output in Rust | It stays in the xterm buffer. If the scrollback drops it, the block is marked "truncated". | Standard for decoration-based implementations (VS Code, iTerm2). Avoids duplicating memory. |
| — | tauri-specta (RC) | Used. Plan B: `ts-rs` with hand-written wrappers. *(Later replaced by ts-rs, see the architecture §9.)* | The de facto bindings generator for Tauri v2. |
| — | WebKitGTK risk | **Phase 0** of the roadmap is a short technical spike with a performance and latency benchmark. | It is the largest technical risk. |
