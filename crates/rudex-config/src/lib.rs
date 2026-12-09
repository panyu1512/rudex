//! Declarative config: `config.toml`, themes and keymap, with hot-reload. Loading never fails: problems come back
//! as `errors` (shown to the user) next to a usable config.

mod keymap;
mod theme;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use keymap::{Action, Keymap, normalize_chord};
pub use theme::{Color, Theme};

pub const CONFIG_FILE: &str = "config.toml";
const TEMPLATE: &str = include_str!("../template.toml");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct Config {
    pub theme: String,
    pub font: Font,
    pub terminal: Terminal,
    pub shell: Shell,
    pub ai: Ai,
    /// User bindings, `"chord" = "action"`; they override the platform defaults.
    pub keybindings: BTreeMap<String, Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct Font {
    pub family: String,
    pub size: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct Terminal {
    pub scrollback: u32,
    /// Expose the terminal text to screen readers. Off by default: it has a cost.
    pub screen_reader: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct Shell {
    /// Load the Rudex hooks (command blocks, cwd) into zsh, bash and fish. Applies to new tabs.
    pub integration: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct Ai {
    /// Read Claude Code's local logs (`~/.claude/projects`). Off: they are never opened. Applies on restart.
    pub claude_code: bool,
    /// Read opencode's local database (`~/.local/share/opencode/opencode.db`): token counts only, never messages
    /// or credentials. Applies on restart.
    pub opencode: bool,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            claude_code: true,
            opencode: true,
        }
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self { integration: true }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: theme::DEFAULT.into(),
            font: Font::default(),
            terminal: Terminal::default(),
            shell: Shell::default(),
            ai: Ai::default(),
            keybindings: BTreeMap::new(),
        }
    }
}

impl Default for Font {
    fn default() -> Self {
        Self {
            family: "'Geist Mono', Menlo, 'DejaVu Sans Mono', monospace".into(),
            size: 13,
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback: 10_000,
            screen_reader: false,
        }
    }
}

/// Everything the frontend needs, resolved.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Loaded {
    pub config: Config,
    pub theme: Theme,
    pub keymap: Keymap,
    /// `file:line: message` errors and warnings, already applied as fallbacks.
    pub errors: Vec<String>,
}

/// `$XDG_CONFIG_HOME/rudex`, else `~/.config/rudex` (also on macOS, like other terminals).
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("rudex"))
}

/// Loads `dir/config.toml`, creating it from the commented template if missing. A config that does not parse
/// keeps `previous` (or the defaults), so a typo never takes the terminal down.
///
/// # Panics
/// Never in practice: the fallback is a built-in theme, which a test parses.
#[must_use]
pub fn load(dir: &Path, previous: Option<&Config>) -> Loaded {
    let mut errors = Vec::new();
    let path = dir.join(CONFIG_FILE);
    if !path.exists()
        && let Err(e) = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, TEMPLATE))
    {
        errors.push(format!("{}: cannot create: {e}", path.display()));
    }
    let mut config = match std::fs::read_to_string(&path) {
        Ok(text) => parse::<Config>(&text, CONFIG_FILE).unwrap_or_else(|e| {
            errors.push(e);
            previous.cloned().unwrap_or_default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => previous.cloned().unwrap_or_default(),
        Err(e) => {
            errors.push(format!("{CONFIG_FILE}: {e}"));
            previous.cloned().unwrap_or_default()
        }
    };
    validate(&mut config, &mut errors);
    let theme = theme::resolve(&config.theme, dir).unwrap_or_else(|e| {
        errors.push(e);
        theme::builtin(theme::DEFAULT).expect("built-in theme parses") // covered by tests
    });
    let keymap = Keymap::build(cfg!(target_os = "macos"), &config.keybindings, &mut errors);
    Loaded {
        config,
        theme,
        keymap,
        errors,
    }
}

/// Parses TOML, turning errors into `file:line: message`.
fn parse<T: for<'de> Deserialize<'de>>(text: &str, file: &str) -> Result<T, String> {
    toml::from_str(text).map_err(|e| {
        let line = e.span().map_or(1, |s| {
            text[..s.start.min(text.len())].matches('\n').count() + 1
        });
        format!("{file}:{line}: {}", e.message())
    })
}

fn validate(config: &mut Config, errors: &mut Vec<String>) {
    if !(6..=72).contains(&config.font.size) {
        errors.push(format!(
            "{CONFIG_FILE}: font.size {} is outside 6–72",
            config.font.size
        ));
        config.font.size = config.font.size.clamp(6, 72);
    }
    if config.terminal.scrollback > 1_000_000 {
        errors.push(format!(
            "{CONFIG_FILE}: terminal.scrollback is capped at 1000000"
        ));
        config.terminal.scrollback = 1_000_000;
    }
}

/// Calls `on_change` (debounced 100 ms) whenever something under `dir` changes. Keep the returned watcher alive.
///
/// # Errors
/// If the OS file watcher cannot be created or `dir` cannot be watched.
pub fn watch(
    dir: &Path,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<notify::RecommendedWatcher> {
    let (tx, rx) = channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok() {
            let _ = tx.send(());
        }
    })?;
    watcher.watch(dir, RecursiveMode::Recursive)?;
    std::thread::Builder::new()
        .name("config-watch".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                // Editors write in several steps; settle before reloading.
                loop {
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(()) => {}
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                on_change();
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(config: &str) -> tempdir::Dir {
        let d = tempdir::Dir::new();
        std::fs::write(d.path().join(CONFIG_FILE), config).unwrap();
        d
    }

    #[test]
    fn template_equals_defaults() {
        assert_eq!(
            parse::<Config>(TEMPLATE, CONFIG_FILE).unwrap(),
            Config::default()
        );
        // The commented values document the defaults: uncommented, they must still be the defaults.
        let uncommented: String = TEMPLATE
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|rest| {
                        rest.split_once(" = ").is_some_and(|(key, _)| {
                            key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                        })
                    })
                    .unwrap_or(l)
            })
            .fold(String::new(), |acc, l| acc + l + "\n");
        assert_eq!(
            parse::<Config>(&uncommented, CONFIG_FILE).unwrap(),
            Config::default(),
            "{uncommented}"
        );
    }

    #[test]
    fn missing_file_is_created_from_template() {
        let d = tempdir::Dir::new();
        let loaded = load(d.path(), None);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(
            std::fs::read_to_string(d.path().join(CONFIG_FILE)).unwrap(),
            TEMPLATE
        );
    }

    #[test]
    fn unknown_field_reports_its_line_and_keeps_previous() {
        let d = dir_with("theme = \"rudex-light\"\n\n[font]\nsize = 14\nfamly = \"x\"\n");
        let previous = Config {
            theme: "rudex-light".into(),
            ..Config::default()
        };
        let loaded = load(d.path(), Some(&previous));
        assert_eq!(loaded.config, previous);
        assert!(
            loaded.errors[0].starts_with("config.toml:5:"),
            "{:?}",
            loaded.errors
        );
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let d = dir_with("[font]\nsize = 200\n");
        let loaded = load(d.path(), None);
        assert_eq!(loaded.config.font.size, 72);
        assert_eq!(loaded.errors.len(), 1);
    }

    #[test]
    fn unknown_theme_falls_back_with_error() {
        let d = dir_with("theme = \"nope\"\n");
        let loaded = load(d.path(), None);
        assert_eq!(loaded.theme, theme::builtin(theme::DEFAULT).unwrap());
        assert!(loaded.errors[0].contains("nope"), "{:?}", loaded.errors);
    }

    #[test]
    fn user_theme_file_is_used() {
        let d = dir_with("theme = \"mine\"\n");
        std::fs::create_dir(d.path().join("themes")).unwrap();
        let light = include_str!("../themes/rudex-light.toml").replace("#fafafa", "#123456");
        std::fs::write(d.path().join("themes/mine.toml"), light).unwrap();
        let loaded = load(d.path(), None);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(loaded.theme.background.0, "#123456");
    }

    /// Minimal temp dir so tests need no extra dependency.
    mod tempdir {
        use std::path::{Path, PathBuf};
        use std::sync::atomic::{AtomicU32, Ordering};

        pub struct Dir(PathBuf);
        impl Dir {
            pub fn new() -> Self {
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "rudex-config-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = std::fs::remove_dir_all(&p);
                std::fs::create_dir_all(&p).unwrap();
                Self(p)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
}
