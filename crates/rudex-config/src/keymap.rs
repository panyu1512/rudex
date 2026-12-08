//! Keyboard shortcuts. A chord is normalized to `ctrl+alt+shift+cmd+key` order so the frontend can build the same
//! string from a `KeyboardEvent` (contract: src/keymap.vectors.json).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Action {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    MoveTabLeft,
    MoveTabRight,
    RenameTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Copy,
    Paste,
    PrevBlock,
    NextBlock,
    CopyBlockCommand,
    CopyBlockOutput,
    RerunBlock,
    ToggleBlockFold,
    ToggleAiPanel,
    Find,
    SplitRight,
    SplitDown,
    FocusNextPane,
    FocusPrevPane,
}

/// Normalized chord → action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Keymap(pub BTreeMap<String, Action>);

const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "cmd"];
const NAMED_KEYS: [&str; 15] = [
    "enter",
    "tab",
    "escape",
    "space",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "plus",
];

/// `"Cmd+Shift+T"` → `"shift+cmd+t"`.
///
/// # Errors
/// Unknown modifier or key, a missing or repeated key.
pub fn normalize_chord(chord: &str) -> Result<String, String> {
    let mut mods = [false; 4];
    let mut key: Option<String> = None;
    for part in chord.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        let modifier = match part.as_str() {
            "ctrl" | "control" => Some(0),
            "alt" | "option" | "opt" => Some(1),
            "shift" => Some(2),
            "cmd" | "command" | "meta" | "super" => Some(3),
            _ => None,
        };
        if let Some(i) = modifier {
            mods[i] = true;
            continue;
        }
        let valid = part.chars().count() == 1
            || NAMED_KEYS.contains(&part.as_str())
            || part
                .strip_prefix('f')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| (1..=12).contains(&n));
        if !valid {
            return Err(format!("{chord:?}: unknown key {part:?}"));
        }
        if key.replace(part).is_some() {
            return Err(format!("{chord:?}: more than one key"));
        }
    }
    let key = key.ok_or_else(|| format!("{chord:?}: no key, only modifiers"))?;
    let mut parts: Vec<&str> = MODIFIERS
        .iter()
        .zip(mods)
        .filter(|(_, on)| *on)
        .map(|(m, _)| *m)
        .collect();
    parts.push(&key);
    Ok(parts.join("+"))
}

#[allow(clippy::enum_glob_use)] // a table of bindings reads better without `Action::` on every row
fn defaults(mac: bool) -> Vec<(&'static str, Action)> {
    use Action::*;
    if mac {
        // ⌘C/⌘V come from the native Edit menu: binding them here would make WebKit ask for paste permission.
        vec![
            ("cmd+t", NewTab),
            ("cmd+w", CloseTab),
            ("ctrl+tab", NextTab),
            ("ctrl+shift+tab", PrevTab),
            ("shift+cmd+left", MoveTabLeft),
            ("shift+cmd+right", MoveTabRight),
            ("shift+cmd+r", RenameTab),
            ("cmd+=", ZoomIn),
            ("shift+cmd+plus", ZoomIn),
            ("cmd+-", ZoomOut),
            ("cmd+0", ZoomReset),
            ("cmd+up", PrevBlock),
            ("cmd+down", NextBlock),
            ("shift+cmd+x", CopyBlockCommand),
            ("shift+cmd+o", CopyBlockOutput),
            ("shift+cmd+enter", RerunBlock),
            ("shift+cmd+f", ToggleBlockFold),
            ("shift+cmd+a", ToggleAiPanel),
            ("cmd+f", Find),
            ("cmd+d", SplitRight),
            ("shift+cmd+d", SplitDown),
            ("alt+cmd+right", FocusNextPane), // arrows: `[` and `]` need Option on many layouts
            ("alt+cmd+left", FocusPrevPane),
        ]
    } else {
        vec![
            ("ctrl+shift+t", NewTab),
            ("ctrl+shift+w", CloseTab),
            ("ctrl+tab", NextTab),
            ("ctrl+shift+tab", PrevTab),
            ("ctrl+shift+pageup", MoveTabLeft),
            ("ctrl+shift+pagedown", MoveTabRight),
            ("ctrl+shift+r", RenameTab),
            ("ctrl+=", ZoomIn),
            ("ctrl+shift+plus", ZoomIn),
            ("ctrl+-", ZoomOut),
            ("ctrl+0", ZoomReset),
            ("ctrl+shift+c", Copy),
            ("ctrl+shift+v", Paste),
            ("ctrl+shift+up", PrevBlock),
            ("ctrl+shift+down", NextBlock),
            ("ctrl+shift+x", CopyBlockCommand),
            ("ctrl+shift+o", CopyBlockOutput),
            ("ctrl+shift+enter", RerunBlock),
            ("ctrl+shift+e", ToggleBlockFold), // Ctrl+Shift+F is find, as in other Linux terminals
            ("ctrl+shift+a", ToggleAiPanel),
            ("ctrl+shift+f", Find),
            ("ctrl+shift+d", SplitRight),
            ("ctrl+shift+s", SplitDown),
            ("ctrl+shift+n", FocusNextPane),
            ("ctrl+shift+p", FocusPrevPane),
        ]
    }
}

impl Keymap {
    /// Platform defaults overridden by the user's bindings. Bad chords are skipped with an error; a user chord
    /// that takes over a different default action is applied with a warning.
    pub(crate) fn build(
        mac: bool,
        user: &BTreeMap<String, Action>,
        errors: &mut Vec<String>,
    ) -> Self {
        let mut map: BTreeMap<String, Action> = defaults(mac)
            .into_iter()
            .map(|(c, a)| (c.to_owned(), a))
            .collect();
        for (chord, action) in user {
            match normalize_chord(chord) {
                Ok(c) => {
                    if let Some(old) = map.insert(c.clone(), *action).filter(|old| old != action) {
                        errors.push(format!("config.toml: keybindings: {c:?} replaces default {old:?} with {action:?}"));
                    }
                }
                Err(e) => errors.push(format!("config.toml: keybindings: {e}")),
            }
        }
        Self(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_are_normalized() {
        assert_eq!(normalize_chord("Cmd+Shift+T").unwrap(), "shift+cmd+t");
        assert_eq!(
            normalize_chord("shift + ctrl + PageUp").unwrap(),
            "ctrl+shift+pageup"
        );
        assert_eq!(
            normalize_chord("option+command+f12").unwrap(),
            "alt+cmd+f12"
        );
        assert_eq!(normalize_chord("ctrl+=").unwrap(), "ctrl+=");
        for bad in ["cmd+shift", "cmd+foo", "cmd+a+b", "f13", ""] {
            assert!(normalize_chord(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn defaults_are_normalized_and_unique() {
        for mac in [true, false] {
            let list = defaults(mac);
            for (chord, _) in &list {
                assert_eq!(&normalize_chord(chord).unwrap(), chord);
            }
            let unique: std::collections::BTreeSet<_> = list.iter().map(|(c, _)| c).collect();
            assert_eq!(
                unique.len(),
                list.len(),
                "duplicate default chord (mac={mac})"
            );
        }
    }

    #[test]
    fn user_bindings_override_with_conflict_warning() {
        let user = BTreeMap::from([
            ("Cmd+T".to_owned(), Action::CloseTab),
            ("cmd+k".to_owned(), Action::NewTab),
            ("cmd+nope".to_owned(), Action::Copy),
        ]);
        let mut errors = Vec::new();
        let km = Keymap::build(true, &user, &mut errors);
        assert_eq!(km.0["cmd+t"], Action::CloseTab);
        assert_eq!(km.0["cmd+k"], Action::NewTab);
        assert_eq!(errors.len(), 2, "{errors:?}"); // conflict on cmd+t, unknown key in cmd+nope
    }

    #[derive(Deserialize)]
    struct Vector {
        chord: String,
    }

    /// The chords the frontend derives from key events must already be in normalized form.
    #[test]
    fn frontend_vectors_are_normalized() {
        let vectors: Vec<Vector> =
            serde_json::from_str(include_str!("../../../src/keymap.vectors.json")).unwrap();
        assert!(!vectors.is_empty());
        for v in vectors {
            assert_eq!(normalize_chord(&v.chord).unwrap(), v.chord);
        }
    }
}
