//! PTY spawning: the user's login shell with the terminal environment Rudex promises. See ADR-0003.
//! Shell-integration env (ADR-0007) lands here in F3.

use std::path::Path;

pub use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// The user's `$SHELL` as a login shell, starting in `cwd` (or `$HOME`).
#[must_use]
pub fn shell_command(cwd: Option<&Path>) -> CommandBuilder {
    let mut cmd = CommandBuilder::new_default_prog();
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    match cwd {
        Some(dir) => cmd.cwd(dir),
        None => {
            if let Some(home) = std::env::var_os("HOME") {
                cmd.cwd(home);
            }
        }
    }
    cmd
}

/// Name of the user's shell (`zsh`), shown as the tab title until the shell sets one.
#[must_use]
pub fn shell_name() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|s| {
            Path::new(&s)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "shell".into())
}

/// Terminal size in cells.
#[must_use]
pub fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}
