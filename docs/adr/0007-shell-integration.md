# ADR-0007 — Shell integration

- **Status:** Accepted (implemented in F3)

## Decision
Our own scripts in `crates/rudex-pty/shell/`, embedded with `include_str!` and written to `<data_dir>/shell-integration/` at startup (only the ones that changed). They are injected without touching any dotfile:
- **zsh**: `ZDOTDIR=<dir>/zsh`. Our `.zshenv` restores the original `ZDOTDIR` (`RUDEX_ZDOTDIR`), sources the user's `.zshenv` and, when interactive, `rudex.zsh` (hooks through `add-zsh-hook`, which coexist with oh-my-zsh, p10k and starship). `.zprofile`/`.zshrc`/`.zlogin` are then read from the user's own directory.
- **bash**: `bash --init-file <dir>/rudex.bash`, which emulates a login shell (`/etc/profile` + the first of `~/.bash_profile`, `~/.bash_login`, `~/.profile`) and adds `PROMPT_COMMAND` and `PS0`. Without `PS0` (bash < 4.4, the macOS one) there are no blocks.
- **fish**: `XDG_DATA_DIRS` prefixed with `<dir>` (which holds `fish/vendor_conf.d/rudex.fish`); the script restores the original value.
- **Sequences**: `OSC 133;A` (prompt), `OSC 133;C;<cmd>` (execution; `\` and newlines escaped, other control characters removed), `OSC 133;D;<exit>` (end) and `OSC 7;file://<host><cwd>`. `133;B` is left out: prompts rewritten on every `precmd` (p10k, starship) would erase it, and blocks do not need it.
- Opt-out with `[shell] integration = false` (applies to new tabs). Any other shell starts as usual (RF-05).
- Tests: real shells on a PTY with a throwaway `HOME` (`crates/rudex-session/tests/integration.rs`), and a CI matrix with plain zsh, starship and oh-my-zsh + powerlevel10k.

## Rejected alternatives
| Alternative | Reason |
|-------------|--------|
| Ask the user to add a line to their rc | Friction and low adoption. Left as a documented manual option. |
| Detect prompts heuristically (regex) | Fragile with multi-line prompts, starship and p10k. |
| Reuse the VS Code, WezTerm or Kitty scripts | Licenses and OSC dialects differ. Good references, but we write our own minimal ones. |

## Consequences
- (+) Works with no configuration in all three shells.
- (−) Risk R6 (conflicts with prompt frameworks): mitigated by the integration test matrix.
