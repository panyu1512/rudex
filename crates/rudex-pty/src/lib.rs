//! PTY spawning: the user's login shell with the terminal environment Rudex promises (ADR-0003), plus shell
//! integration (ADR-0007): scripts that emit OSC 133 (command blocks) and OSC 7 (cwd). Dotfiles are never touched.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Integration scripts, relative to the install dir.
const SCRIPTS: [(&str, &str); 4] = [
    ("zsh/.zshenv", include_str!("../shell/zsh/.zshenv")),
    ("rudex.zsh", include_str!("../shell/rudex.zsh")),
    ("rudex.bash", include_str!("../shell/rudex.bash")),
    (
        "fish/vendor_conf.d/rudex.fish",
        include_str!("../shell/fish/rudex.fish"),
    ),
];

/// `~/Library/Application Support/rudex` on macOS, `$XDG_DATA_HOME/rudex` (or `~/.local/share/rudex`) elsewhere.
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home?.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".local/share")))?
    };
    Some(base.join("rudex"))
}

/// Writes the integration scripts to `<data_dir>/shell-integration` (only files whose content changed) and
/// returns that directory.
///
/// # Errors
/// If the directory or a script cannot be written.
pub fn install_integration(data_dir: &Path) -> io::Result<PathBuf> {
    let dir = data_dir.join("shell-integration");
    for (rel, content) in SCRIPTS {
        let path = dir.join(rel);
        if std::fs::read_to_string(&path).is_ok_and(|current| current == content) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
    }
    Ok(dir)
}

/// The user's `$SHELL` as a login shell, starting in `cwd` (or `$HOME`). With `integration` (the dir returned by
/// [`install_integration`]), zsh, bash and fish also load the Rudex hooks; other shells run as usual (RF-05).
#[must_use]
pub fn shell_command(cwd: Option<&Path>, integration: Option<&Path>) -> CommandBuilder {
    let shell = std::env::var_os("SHELL").map(PathBuf::from);
    match shell {
        Some(shell) if integration.is_some() => command_for(&shell, cwd, integration),
        _ => with_env(CommandBuilder::new_default_prog(), cwd), // argv0 "-name": login shell for any shell
    }
}

/// Like [`shell_command`] for an explicit shell binary (tests pick the shell this way).
#[must_use]
pub fn command_for(shell: &Path, cwd: Option<&Path>, integration: Option<&Path>) -> CommandBuilder {
    let name = shell
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut cmd = CommandBuilder::new(shell);
    match (name.as_str(), integration) {
        ("zsh", Some(dir)) => {
            cmd.arg("-l");
            if let Some(orig) = std::env::var_os("ZDOTDIR") {
                cmd.env("RUDEX_ZDOTDIR", orig);
            }
            cmd.env("ZDOTDIR", dir.join("zsh"));
            cmd.env("RUDEX_INTEGRATION_DIR", dir);
        }
        ("bash", Some(dir)) => {
            cmd.args([OsString::from("--init-file"), dir.join("rudex.bash").into()]);
        }
        ("fish", Some(dir)) => {
            cmd.arg("-l");
            let orig = std::env::var_os("XDG_DATA_DIRS");
            // Unset means "/usr/local/share:/usr/share" (XDG spec): keep the system dirs after ours.
            let rest = orig
                .clone()
                .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
            let mut dirs = dir.as_os_str().to_owned();
            dirs.push(":");
            dirs.push(rest);
            cmd.env("XDG_DATA_DIRS", dirs);
            if let Some(orig) = orig {
                cmd.env("RUDEX_XDG_DATA_DIRS", orig);
            }
        }
        _ => cmd.arg("-l"),
    }
    with_env(cmd, cwd)
}

fn with_env(mut cmd: CommandBuilder, cwd: Option<&Path>) -> CommandBuilder {
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "rudex");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_writes_scripts_and_is_idempotent() {
        let base = std::env::temp_dir().join(format!("rudex-pty-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = install_integration(&base).unwrap();
        for (rel, content) in SCRIPTS {
            assert_eq!(
                std::fs::read_to_string(dir.join(rel)).unwrap(),
                content,
                "{rel}"
            );
        }
        let before = std::fs::metadata(dir.join("rudex.zsh"))
            .unwrap()
            .modified()
            .unwrap();
        install_integration(&base).unwrap();
        let after = std::fs::metadata(dir.join("rudex.zsh"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after, "unchanged scripts must not be rewritten");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scripts_are_not_empty() {
        for (rel, content) in SCRIPTS.iter().filter(|(rel, _)| !rel.ends_with(".zshenv")) {
            assert!(content.contains("133;A"), "{rel} must emit OSC 133;A");
        }
    }
}
