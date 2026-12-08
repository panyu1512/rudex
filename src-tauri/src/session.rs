//! Session commands: the webview end of rudex-session.
//! shortcut: one window, so a finished shell closes the app; F2 (tabs) closes the tab instead.

use std::collections::HashMap;
use std::sync::Mutex;

use rudex_session::{OutputSink, Session};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};

/// Id of the session spawned before the webview loads (RNF-01).
pub const PRESPAWNED: u32 = 0;

#[derive(Default)]
pub struct Sessions(pub Mutex<HashMap<u32, Session>>);

struct ChannelSink {
    output: Channel<InvokeResponseBody>,
    app: AppHandle,
}

impl OutputSink for ChannelSink {
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.output.send(InvokeResponseBody::Raw(bytes)).is_ok()
    }

    fn exited(&self, _code: Option<u32>) {
        self.app.exit(0);
    }
}

fn with<T>(
    state: &State<'_, Sessions>,
    id: u32,
    f: impl FnOnce(&mut Session) -> std::io::Result<T>,
) -> Result<T, String> {
    let mut sessions = state.0.lock().map_err(|e| e.to_string())?;
    let session = sessions
        .get_mut(&id)
        .ok_or_else(|| format!("no session {id}"))?;
    f(session).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn session_attach(
    app: AppHandle,
    state: State<'_, Sessions>,
    id: u32,
    output: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    with(&state, id, |s| {
        s.attach(ChannelSink { output, app });
        Ok(())
    })
}

#[tauri::command]
pub fn session_write(state: State<'_, Sessions>, id: u32, data: String) -> Result<(), String> {
    with(&state, id, |s| s.write(data.as_bytes()))
}

#[tauri::command]
pub fn session_resize(
    state: State<'_, Sessions>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    with(&state, id, |s| s.resize(cols, rows))
}

/// The webview has parsed `bytes`; flow control (ADR-0004).
#[tauri::command]
pub fn session_ack(state: State<'_, Sessions>, id: u32, bytes: usize) -> Result<(), String> {
    with(&state, id, |s| {
        s.ack(bytes);
        Ok(())
    })
}

/// Only plain web links: the URL comes from terminal output, which any program can write.
fn is_allowed_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|host_and_path| !host_and_path.is_empty())
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[tauri::command]
pub fn open_url(url: &str) -> Result<(), String> {
    if !is_allowed_url(url) {
        return Err(format!("refused to open {url:?}"));
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(url)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::is_allowed_url;

    #[test]
    fn only_http_links_open() {
        assert!(is_allowed_url("https://example.com/a?b=c#d"));
        assert!(is_allowed_url("HTTP://example.com"));
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ssh://host",
            "https://",
            "https://exa mple.com",
            "https://example.com\n--args",
            "-a Calculator",
            "",
        ] {
            assert!(!is_allowed_url(bad), "{bad:?} must be refused");
        }
    }
}
