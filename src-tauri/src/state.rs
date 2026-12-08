//! Window layout persistence (tabs, panes, each pane's cwd), so a relaunch restores it. The layout itself is the
//! frontend's (`src/layout.ts`); Rust stores it and only reads `startupCwd` to start the prespawned shell there.

use std::path::{Path, PathBuf};

const FILE: &str = "state.json";
/// A layout is a few KB; anything bigger is not ours.
const MAX_BYTES: u64 = 1024 * 1024;

fn path() -> Option<PathBuf> {
    rudex_pty::data_dir().map(|d| d.join(FILE))
}

/// The saved layout JSON, if there is a readable one.
pub fn load() -> Option<String> {
    let path = path()?;
    if std::fs::metadata(&path).ok()?.len() > MAX_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// The directory the first pane was in, if it still exists.
pub fn startup_cwd(state: &str) -> Option<PathBuf> {
    let value: serde_json::Value = serde_json::from_str(state).ok()?;
    existing_dir(value.get("startupCwd")?.as_str()?)
}

/// `Some` only for an existing absolute directory: saved paths can be stale or edited by hand.
pub fn existing_dir(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    (p.is_absolute() && p.is_dir()).then(|| p.to_path_buf())
}

/// Atomic: write a temporary file, then rename over the old one, so a crash never leaves half a JSON.
fn save_to(path: &Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, path)
}

#[tauri::command]
pub fn state_load() -> Option<String> {
    load()
}

#[tauri::command]
pub fn state_save(json: String) -> Result<(), String> {
    if json.len() as u64 > MAX_BYTES || serde_json::from_str::<serde_json::Value>(&json).is_err() {
        return Err("refusing to save an invalid layout".into());
    }
    let path = path().ok_or("no data directory")?;
    save_to(&path, &json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_cwd_only_for_existing_absolute_dirs() {
        let tmp = std::env::temp_dir();
        let ok = format!(
            r#"{{"version":1,"startupCwd":{}}}"#,
            serde_json::to_string(&tmp).unwrap()
        );
        assert_eq!(
            startup_cwd(&ok).unwrap().canonicalize().unwrap(),
            tmp.canonicalize().unwrap()
        );
        assert_eq!(
            startup_cwd(r#"{"startupCwd":"/definitely/not/here"}"#),
            None
        );
        assert_eq!(startup_cwd(r#"{"startupCwd":"relative/dir"}"#), None);
        assert_eq!(startup_cwd(r#"{"startupCwd":42}"#), None);
        assert_eq!(startup_cwd("not json"), None);
    }

    #[test]
    fn save_is_atomic_and_replaces() {
        let dir = std::env::temp_dir().join(format!("rudex-state-{}", std::process::id()));
        let file = dir.join(FILE);
        save_to(&file, r#"{"v":1}"#).unwrap();
        save_to(&file, r#"{"v":2}"#).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"v":2}"#);
        assert!(
            !file.with_extension("json.tmp").exists(),
            "temporary file left behind"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
