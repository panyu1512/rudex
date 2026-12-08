//! Terminal palette. Field names match xterm.js `ITheme`, so the frontend passes it through unchanged.

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const DEFAULT: &str = "rudex-dark";
const BUILTIN: [(&str, &str); 2] = [
    ("rudex-dark", include_str!("../themes/rudex-dark.toml")),
    ("rudex-light", include_str!("../themes/rudex-light.toml")),
];

/// `#rrggbb`, validated while parsing so a bad color is reported with its line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export, type = "string")]
pub struct Color(pub String);

impl TryFrom<String> for Color {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        let hex = s
            .strip_prefix('#')
            .filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
        match hex {
            Some(_) => Ok(Self(s)),
            None => Err(format!("invalid color {s:?}, expected \"#rrggbb\"")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub cursor: Color,
    pub selection_background: Color,
    pub black: Color,
    pub red: Color,
    pub green: Color,
    pub yellow: Color,
    pub blue: Color,
    pub magenta: Color,
    pub cyan: Color,
    pub white: Color,
    pub bright_black: Color,
    pub bright_red: Color,
    pub bright_green: Color,
    pub bright_yellow: Color,
    pub bright_blue: Color,
    pub bright_magenta: Color,
    pub bright_cyan: Color,
    pub bright_white: Color,
}

pub(crate) fn builtin(name: &str) -> Option<Theme> {
    let (_, text) = BUILTIN.iter().find(|(n, _)| *n == name)?;
    super::parse(text, name).ok()
}

/// A built-in theme, or `dir/themes/<name>.toml`.
pub(crate) fn resolve(name: &str, dir: &Path) -> Result<Theme, String> {
    if let Some(theme) = builtin(name) {
        return Ok(theme);
    }
    // The name becomes a path: keep it a plain file name.
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("theme {name:?}: use letters, digits, '-' or '_'"));
    }
    let file = format!("themes/{name}.toml");
    let text = std::fs::read_to_string(dir.join(&file))
        .map_err(|e| format!("theme {name:?}: {file}: {e}"))?;
    super::parse(&text, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_parse() {
        for (name, _) in BUILTIN {
            assert!(builtin(name).is_some(), "{name}");
        }
    }

    #[test]
    fn bad_color_reports_line() {
        let text = include_str!("../themes/rudex-dark.toml").replace("#e06c75", "red");
        let err = super::super::parse::<Theme>(&text, "themes/x.toml").unwrap_err();
        assert!(
            err.starts_with("themes/x.toml:6:") && err.contains("#rrggbb"),
            "{err}"
        );
    }

    #[test]
    fn theme_names_cannot_escape_the_themes_dir() {
        let err = resolve("../../etc/passwd", Path::new("/tmp")).unwrap_err();
        assert!(err.contains("letters"), "{err}");
    }
}
