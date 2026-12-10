# Rudex — 03. Roadmap (MVP → v1)

Estimation assumptions: a single developer, side project. Estimates are **relative**, in sizes: S = 1, M = 2, L = 4, XL = 8 points. No dates. Every phase ends in something usable and tagged (`v0.N`).

Status: **F0–F5 done** (the MVP was tagged `v0.4.0`); F6 in progress, first public release `v0.5.0` (splits, layout restore, pane ↔ AI session, accessibility, local log, provider toggle and opencode done; Codex and Gemini pending, waiting for real logs to build fixtures from).

---

## Overview

| Phase | Milestone | Size | Pts | Usable result | Depends on |
|-------|-----------|------|-----|---------------|------------|
| F0 | Performance spike (go/no-go for ADR-0001) | M | 2 | Benchmark with real numbers on macOS and Linux | — |
| F1 | Minimal terminal (`v0.1`) | L | 4 | One window with a real shell, good for daily use | F0 |
| F2 | Tabs + config, themes and keybindings (`v0.2`) | M | 2 | Multiple tabs, configurable through TOML | F1 |
| F3 | Command blocks (`v0.3`) | XL | 8 | Navigable, copyable, foldable blocks in zsh, bash and fish | F1 |
| F4 | AI panel: Claude Code (`v0.4` = **MVP**) | L | 4 | Tokens, cost, 5-hour window and history | F1 (F2 for config) |
| F5 | Hardening and distribution (`v0.5`) | L | 4 | Installers, CI with performance budgets and no network | F1–F4 |
| F6 | v1: more providers and quality of life (`v1.0`) | XL | 8 | Codex, Gemini, opencode, tab↔AI correlation, splits and restore | F5 |

Total ≈ 32 points. Up to the MVP (F0–F4): 20 points. Critical path: F0 → F1 → F3. F2 and F4 can be interleaved with F3 if F3 stalls.

---

## F0 — Performance spike · M
**Goal:** validate xterm.js + WebGL inside Tauri (WebKitGTK above all) before building anything on top. Throwaway code.

Scope: one Tauri window, `portable-pty` echoing to the binary channel, and xterm.js with WebGL.

Acceptance criteria (go/no-go):
- Startup (RNF-01): window visible in < 250 ms and usable prompt in < 400 ms on Apple Silicon macOS. On Linux (Ubuntu 24.04, Wayland) it is measured and the target is set from real data.
- Key→pixel latency p95 < 16 ms on both platforms.
- `cat` of a 100 MB file: the UI stays responsive (Ctrl+C in < 200 ms) and nothing crashes.
- If the WebGL context is lost, the fallback to the DOM renderer works.
- **No-go** → reopen ADR-0001 (the alternative is our own renderer on `alacritty_terminal`) before F1.

Result: GO on macOS (see [bench/f0.md](bench/f0.md)). Linux still has to be measured on real hardware.

## F1 — Minimal terminal (`v0.1`) · L
Crates: `rudex-pty`, `rudex-session` and `src-tauri` (`rudex-term` and tauri-specta were postponed; see the architecture §9). Frontend: `TerminalRegistry` and a single view.

Acceptance criteria:
- Opens the user's login shell (`$SHELL`) with `TERM=xterm-256color` and `COLORTERM=truecolor`.
- `vim`, `htop`, `less` and `claude` work: alt-screen, mouse, colors and resize.
- Copy and paste (bracketed paste), clickable URLs and font zoom.
- Closing the window sends SIGHUP to the child and leaves no zombie processes (integration test).
- Prespawned session: the F0 startup numbers hold.
- CI green on macOS and Linux: `fmt`, `clippy -D warnings`, `cargo test`, `tsc --noEmit`, `eslint`, `vitest`.

## F2 — Tabs + configuration (`v0.2`) · M
Crate: `rudex-config`. Frontend: `tabsStore` with the `PaneNode` model, although the UI only shows leaves.

Acceptance criteria:
- Create, close, reorder and rename tabs. The title comes from OSC 0/2 or, failing that, the shell name (the foreground process is postponed: it needs `libproc` on macOS).
- `~/.config/rudex/config.toml` is created from the commented template if missing. A validation error shows file:line:message and the app keeps running.
- Hot-reload of theme, font and keymap without restarting.
- Default keybindings use ⌘ on macOS and Ctrl+Shift on Linux; conflicts are detected and reported.
- Two built-in themes (light and dark).

## F3 — Command blocks (`v0.3`) · XL
Shell integration in `rudex-pty`; blocks in the frontend (`src/terminal/blocks.ts` + decorations), after ADR-0002 was revised.

Acceptance criteria:
- The integration is injected automatically into zsh, bash and fish and never modifies dotfiles. Opt-out with `shell.integration = false`.
- Every command produces a block with command, cwd, exit code and duration. Its state shows in the gutter (ok, error or running).
- Navigate between blocks (previous/next), copy the command, the output or both, fold and unfold, and re-run.
- Blocks that used the alt-screen (vim, claude) are flagged and cannot be folded to text.
- A shell without integration (`ssh`, `sh`) works as a classic terminal without errors (RF-05).
- CI integration matrix: plain zsh, oh-my-zsh + p10k, starship, bash and fish.
- State machine tests on `@xterm/headless` (xterm's real parser, which already handles fragmentation; the planned scanner proptest no longer applies).
- Known limits: folding covers the output but keeps its space; bash < 4.4 (the macOS one) stays in classic mode.

## F4 — AI panel: Claude Code (`v0.4`, MVP) · L
Crate: `rudex-ai-stats` (trait, Claude Code provider, SQLite, pricing and windows). Frontend: bottom usage bar and a lazy details overlay.

Acceptance criteria:
- The initial ingest of 1 GB of JSONL takes < 30 s in the background and does not block the UI. Later ones are incremental and take < 1 s after each append.
- No duplicates on re-ingest (`PRIMARY KEY (provider, dedup_key)`). Truncation and file rotation are detected.
- The panel shows:
  - input, output, cache-write and cache-read tokens;
  - the **estimated** cost;
  - the active model;
  - the current 5-hour window (estimated);
  - the daily history and the breakdown by project and by model.
- Unrecognized lines are counted and shown, but never make the ingest fail.
- Golden tests with anonymized fixtures from at least two Claude Code log versions.
- `ai_reindex` rebuilds the database from scratch with the same totals.

Measured in F4: 1 GB of synthetic logs in 1.1 s (initial ingest), 0.2 ms when nothing changed; on real logs the count matches an independent reference (0 unrecognized lines). Prices: a local versioned table (`crates/rudex-ai-stats/pricing.toml`, source: API prices as of 2026-11-03) with an override in `~/.config/rudex/pricing.toml`; cache writes use the standard multipliers (×1.25 for 5 min, ×2 for 1 h). The 5-hour window is an estimate (it starts at the whole hour of the first message after the previous window closed).

**MVP = F0–F4.**

## F5 — Hardening and distribution (`v0.5`) · L
Acceptance criteria (as planned):
- Scrollback search.
- OSC 52 write-only with confirmation. OSC 8 only with allowed schemes. Titles sanitized.
- `cargo deny` bans HTTP clients. The Linux CI step with `strace -e connect` records no connection other than AF_UNIX.
- Performance budgets in CI: a regression above 10 % fails the job.
- Release in GitHub Actions: macOS `.dmg` signed and notarized; Linux AppImage, .deb and .rpm; Homebrew cask.
- README with installation, configuration and the privacy section ("nothing leaves the machine").

Implemented in F5:
- **Security:** OSC 8 links go through Rust's `http(s)` validation; titles are sanitized (control and bidi characters, max 80); OSC 52 is not supported.
- **Search** in the scrollback (⌘F / Ctrl+Shift+F).
- **CI:**
  - bundle size budget;
  - performance floors in Rust;
  - smoke runs of the real app on macOS and Linux;
  - `strace` with no network connections.
- **Release:** a `v*` tag builds a draft release.
- **Documentation:** README and license files.

Notarization and Homebrew stay out (no Apple Developer account), and the budgets are absolute floors rather than "10 %" (noisy runners); see the architecture §9.

## F6 — v1 (`v1.0`) · XL
Every item is independent and can ship as `v0.6`, `v0.7`… as it is finished.

Done:
- **Splits**: binary pane tree per tab, ⌘D / ⇧⌘D, focus with ⌥⌘←/→, keyboard-resizable separators; new panes and tabs start in the focused pane's cwd.
- **Restore**: tabs, panes, ratios, names and each pane's cwd (`state.json`, written atomically and never saved empty); the prespawned shell starts directly in the first pane's directory.
- **Pane ↔ AI session** (RF-10): when the focused pane runs `claude`, the usage bar and details show that session's cost, tokens and model.
- **Accessibility**: opt-in xterm screen reader mode (`[terminal] screen_reader`); selected blocks are announced (command, exit code, duration, cwd); WAI-ARIA tabs with arrow keys; labelled panes; the AI details take focus and close with Esc. CI runs axe-core on the real app (overlays open) and fails on serious or critical violations.
- **Local log** (RNF-10): leveled warnings and errors in the platform log folder, rotated at 1 MiB.
- **Provider toggle** (RF-09): one boolean per provider under `[ai]`; a disabled one is never read, and with all of them off the usage bar is hidden.
- **RNF-04 measured** (`npm run bench`, `scroll`): a 100k-line scrollback with ~2 000 blocks scrolls without dropping frames; jumping between blocks takes one or two frames. See [bench/f0.md](bench/f0.md).
- **opencode provider**: token counts from its SQLite database (read-only, never messages or credentials), costs as opencode reports them. The bar and the details show one assistant at a time, with a tab per assistant and an "All" tab.

Pending:
- **Codex CLI** and **Gemini CLI** providers (S–M each): implement the trait, add fixtures, enable/disable in config. Waiting for real logs.

v1 criterion: every RF in document 01 is met (except those marked out of scope) and every RNF is measured in CI or in the release benchmark.

---

## Out of the roadmap
Card-style blocks, Windows, remote providers, an in-app updater, ssh with blocks and restoring the scrollback (all decided in documents 01 and 02).
