<p align="center"><img src="src-tauri/icons/logo.svg" width="128" alt="Rudex logo: the outline of a rue flower"></p>

# Rudex

A minimal terminal emulator for macOS and Linux with **command blocks** and an **AI assistant usage panel** (Claude Code, opencode) that only reads local files. Built with Rust, Tauri v2 and React.

- **A real terminal:** native PTY, your login shell, xterm.js with WebGL (falling back to the DOM renderer if WebGL fails).
- **Blocks:** every command is a block with its status (exit code, duration, cwd). Navigate between them, copy the command or the output, fold and re-run them. Works with zsh, fish and bash ≥ 4.4, without touching your dotfiles.
- **Tabs and split panes**, restored with each pane's directory when you reopen the app.
- **Themes, keybindings and configuration** in TOML, with hot-reload.
- **AI usage:** tokens, estimated cost, the 5-hour window and history by day, project and model, read from Claude Code's logs and opencode's database — one tab per assistant plus a global one, and the session of the `claude` running in the focused pane.
- **Privacy:** nothing leaves your machine (see below).

Status: **v0.6**. Design and decisions in [`docs/`](docs/).

## Install

Download the installer from the [Releases](https://github.com/panyu1512/rudex/releases) page.

### macOS (13 or later, Apple Silicon and Intel)
Open the `.dmg` and drag **Rudex** to Applications.

The app is signed *ad hoc* but **not notarized**, because there is no Apple Developer account. The first time, macOS will block it:
- **right-click Rudex.app → Open → Open**, or
- go to **System Settings → Privacy & Security → "Open Anyway"**.

From a terminal: `xattr -dr com.apple.quarantine /Applications/Rudex.app`.

### Linux (Ubuntu 22.04 or later, or equivalent; Wayland or X11)
- **AppImage:** `chmod +x Rudex_*.AppImage && ./Rudex_*.AppImage`
- **Debian/Ubuntu:** `sudo apt install ./rudex_*.deb`
- **Fedora:** `sudo dnf install ./rudex-*.rpm`

Requires WebKitGTK 4.1, which the `.deb` and `.rpm` install as a dependency.

## Build from source

Requirements: stable Rust, Node ≥ 22 and, on Linux, `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`.

```sh
npm ci
npm run tauri dev      # development
npm run tauri build    # installers in target/release/bundle/
```

Checks (the same as CI):
```sh
npm run lint && npm run typecheck && npm test
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
npm run bench          # benchmark of the real app (keep the window visible)
```

## Configuration

`~/.config/rudex/config.toml` (or `$XDG_CONFIG_HOME/rudex/config.toml`) is created on first launch with every option commented out. Changes apply on save. If the file has an error, the app shows it with its line number and keeps running with the last valid configuration.

```toml
theme = "rudex-dark"            # "rudex-light", or a file in ~/.config/rudex/themes/<name>.toml

[font]
family = "'Geist Mono', Menlo, monospace"
size = 13

[terminal]
scrollback = 10000
screen_reader = false           # VoiceOver / Orca support

[shell]
integration = true              # command blocks (new tabs)

[ai]
claude_code = true              # false: ~/.claude is never read (restart to re-enable)
opencode = true                 # false: opencode's database is never read; with both off the usage bar is hidden

[keybindings]
"cmd+k" = "new_tab"             # your bindings override the defaults
```

**Themes:** a TOML file with `#rrggbb` colors (`background`, `foreground`, `cursor`, `selectionBackground` and the 16 ANSI colors: `black` … `brightWhite`). Use [`crates/rudex-config/themes/rudex-dark.toml`](crates/rudex-config/themes/rudex-dark.toml) as a template.

**Prices for the estimated cost:** override them per model in `~/.config/rudex/pricing.toml`, with the same format as [`crates/rudex-ai-stats/pricing.toml`](crates/rudex-ai-stats/pricing.toml).

### Default keybindings

| Action | macOS | Linux |
|---|---|---|
| New tab | ⌘T | Ctrl+Shift+T |
| Close pane (the tab, if it is the last one) | ⌘W | Ctrl+Shift+W |
| Split right / down | ⌘D / ⇧⌘D | Ctrl+Shift+D / Ctrl+Shift+S |
| Next / previous pane | ⌥⌘→ / ⌥⌘← | Ctrl+Shift+N / Ctrl+Shift+P |
| Next / previous tab | Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab |
| Move tab | ⇧⌘← / ⇧⌘→ | Ctrl+Shift+PageUp / PageDown |
| Rename tab | ⇧⌘R | Ctrl+Shift+R |
| Find in scrollback | ⌘F | Ctrl+Shift+F |
| Previous / next block | ⌘↑ / ⌘↓ | Ctrl+Shift+↑ / ↓ |
| Copy block output / command | ⇧⌘O / ⇧⌘X | Ctrl+Shift+O / Ctrl+Shift+X |
| Fold block | ⇧⌘F | Ctrl+Shift+E |
| Re-run block | ⇧⌘Enter | Ctrl+Shift+Enter |
| AI usage details | ⇧⌘A | Ctrl+Shift+A |
| Zoom in / out / reset | ⌘= / ⌘− / ⌘0 | Ctrl+= / Ctrl+− / Ctrl+0 |
| Copy / paste | ⌘C / ⌘V | Ctrl+Shift+C / Ctrl+Shift+V |

## Accessibility

- **Screen readers:** set `[terminal] screen_reader = true` to expose the terminal text to VoiceOver or Orca. It is off by default because it slows down heavy output.
- **Blocks:** moving between blocks (⌘↑ / ⌘↓) announces the command, its exit code, duration and directory.
- **Tabs:** Tab reaches the tab bar; ← / → move between tabs, Enter opens one and Delete closes it.
- **Panes** are labelled with their title and position; separators resize with the arrow keys.
- **AI usage details** (⇧⌘A) take the focus; Esc closes them and returns to the terminal.

CI checks the real app with [axe-core](https://github.com/dequelabs/axe-core) on macOS and Linux and fails on serious or critical issues.

## Restoring the window

When you reopen Rudex it brings back your tabs, their split panes and the directory each pane was in (from the shell integration; panes without it start in your home folder). Scrollback is not restored. The layout is stored in `state.json` next to the usage cache; delete it to start fresh.

## Shell integration

For blocks, Rudex loads small scripts (zsh, bash, fish) that emit the standard OSC 133 and OSC 7 sequences. **It does not modify any dotfile:** the scripts are injected when the shell starts, through `ZDOTDIR`, `--init-file` or `XDG_DATA_DIRS`, and your own configuration loads as usual. Turn it off with `[shell] integration = false`. It works with oh-my-zsh, powerlevel10k and starship, which CI tests.

Known limits:
- **bash 3.2**, the one macOS ships, gets no blocks (it has no `PS0`).
- **Folding** covers the output but does not reclaim its space.
- Blocks **do not survive reloading the window**.

## Privacy

Rudex **makes no network connections**:
- It includes no HTTP client: `cargo deny` forbids them.
- There is no telemetry and no automatic update.
- CI runs the app on Linux under `strace` and fails on any IPv4 or IPv6 `connect()`.

The AI panel reads **only**:
- Claude Code: `~/.claude/projects/**/*.jsonl`;
- opencode: `~/.local/share/opencode/opencode.db` (or `$XDG_DATA_HOME/opencode`), opened read-only. Only the token counts, model, time, cost and session directory of each response are read, inside SQLite: the text of your conversations never reaches Rudex, and the account and credential tables in that database are never queried.

It keeps a rebuildable cache in:
- macOS: `~/Library/Application Support/rudex/usage.db`
- Linux: `~/.local/share/rudex/usage.db`

It stores token counts, model, date and project folder, **never the content of your conversations**. With `[ai] claude_code = false` or `opencode = false` Rudex does not read that source at all; the existing cache is kept until you delete it.

Rudex keeps a small local log of its own warnings and errors, rotated at 1 MiB (one old file kept):
- macOS: `~/Library/Logs/dev.rudex.app/rudex.log`
- Linux: `~/.local/share/dev.rudex.app/logs/rudex.log`

Terminal security:
- links (OSC 8 and detected URLs) only open if they are `http`/`https`;
- titles sent by programs are sanitized;
- programs **cannot read or write your clipboard**, because OSC 52 is not supported.

## License

Dual-licensed: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

- The Geist Mono typeface is included under the SIL Open Font License ([text](src/assets/fonts/GeistMono-OFL.txt)).
- The Claude icon comes from Simple Icons (CC0). "Claude" is a trademark of Anthropic and is used here only to identify the source of the data.
- The opencode icon comes from opencode.ai and is used here only to identify the source of the data.
