//! Session commands: the webview end of rudex-session. Each tab owns one session.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use rudex_session::{OutputSink, Session};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

/// Where the shell-integration scripts live; `None` if they could not be installed (shells then run plain).
pub struct Integration(pub Option<std::path::PathBuf>);

/// Installs the integration scripts once per launch.
pub fn install_integration() -> Integration {
    let dir = rudex_pty::data_dir().and_then(|d| {
        rudex_pty::install_integration(&d)
            .map_err(|e| crate::applog::warn(&format!("shell integration disabled: {e}")))
            .ok()
    });
    Integration(dir)
}

/// The user's shell in `cwd` (else HOME), with the Rudex hooks when `shell.integration` is on.
pub fn shell(app: &AppHandle, cwd: Option<&std::path::Path>) -> rudex_pty::CommandBuilder {
    let enabled = app.state::<crate::config::ConfigState>().integration();
    let dir = app.try_state::<Integration>().and_then(|i| i.0.clone());
    rudex_pty::shell_command(cwd, dir.as_deref().filter(|_| enabled))
}

/// Id of the session spawned before the webview loads (RNF-01).
pub const PRESPAWNED: u32 = 0;

pub struct Sessions {
    map: Mutex<HashMap<u32, Session>>,
    next_id: AtomicU32,
}

impl Sessions {
    pub fn with_prespawned(session: Session) -> Self {
        Self {
            map: Mutex::new(HashMap::from([(PRESPAWNED, session)])),
            next_id: AtomicU32::new(PRESPAWNED + 1),
        }
    }
}

#[derive(Serialize)]
pub struct SessionInfo {
    id: u32,
    shell: String,
}

struct ChannelSink {
    id: u32,
    output: Channel<InvokeResponseBody>,
    app: AppHandle,
}

impl OutputSink for ChannelSink {
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.output.send(InvokeResponseBody::Raw(bytes)).is_ok()
    }

    /// The shell ended (or its tab was closed): drop the tab; with no tabs left, quit.
    fn exited(&self, _code: Option<u32>) {
        let _ = self.app.emit("session-exited", self.id);
        let sessions = self.app.state::<Sessions>();
        let Ok(mut map) = sessions.map.lock() else {
            return;
        };
        map.remove(&self.id);
        if map.is_empty() {
            self.app.exit(0);
        }
    }
}

fn with<T>(
    state: &State<'_, Sessions>,
    id: u32,
    f: impl FnOnce(&mut Session) -> std::io::Result<T>,
) -> Result<T, String> {
    let mut sessions = state.map.lock().map_err(|e| e.to_string())?;
    let session = sessions
        .get_mut(&id)
        .ok_or_else(|| format!("no session {id}"))?;
    f(session).map_err(|e| e.to_string())
}

fn info(id: u32) -> SessionInfo {
    SessionInfo {
        id,
        shell: rudex_pty::shell_name(),
    }
}

#[tauri::command]
pub fn session_attach(
    app: AppHandle,
    state: State<'_, Sessions>,
    id: u32,
    output: Channel<InvokeResponseBody>,
) -> Result<SessionInfo, String> {
    with(&state, id, |s| {
        s.attach(ChannelSink { id, output, app });
        Ok(info(id))
    })
}

#[tauri::command]
pub fn session_create(
    app: AppHandle,
    state: State<'_, Sessions>,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
    cwd: Option<String>,
) -> Result<SessionInfo, String> {
    // A restored or inherited cwd may no longer exist: fall back to HOME rather than fail.
    let cwd = cwd.as_deref().and_then(crate::state::existing_dir);
    let session =
        Session::spawn(shell(&app, cwd.as_deref()), cols, rows).map_err(|e| e.to_string())?;
    let id = state.next_id.fetch_add(1, Ordering::Relaxed);
    session.attach(ChannelSink { id, output, app });
    state
        .map
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id, session);
    Ok(info(id))
}

/// Closing a tab: dropping the session hangs up its process group; `exited` then cleans up.
#[tauri::command]
pub fn session_close(state: State<'_, Sessions>, id: u32) -> Result<(), String> {
    let session = state.map.lock().map_err(|e| e.to_string())?.remove(&id);
    drop(session); // outside the lock: `exited` needs it
    Ok(())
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
