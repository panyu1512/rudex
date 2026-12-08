//! F0 spike: one PTY session streamed to the webview over a raw binary channel.
//! shortcut: single session, code lives in the app crate; F1 moves it into rudex-pty / rudex-session.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

/// Upper bound of one IPC message; the sender merges queued reads up to this size.
const MAX_BATCH: usize = 256 * 1024;
/// Flow control: bytes sent to the webview but not yet acknowledged as parsed by xterm.js.
/// Bounds the backlog, and with it the time Ctrl+C takes to show its effect.
const MAX_UNACKED: usize = 1024 * 1024;
/// While output keeps flowing, gather reads for up to this long before sending one message.
const COALESCE: Duration = Duration::from_millis(4);

/// Bench counters: IPC messages and bytes sent (read by `bench_report`).
pub static SENT_MSGS: AtomicUsize = AtomicUsize::new(0);
pub static SENT_BYTES: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
pub struct PtyState(Mutex<Option<Session>>);

struct Session {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    unacked: Arc<(Mutex<usize>, Condvar)>,
    _child: Box<dyn portable_pty::Child + Send + Sync>,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[tauri::command]
pub fn session_create(
    state: State<'_, PtyState>,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let pair = native_pty_system()
        .openpty(size(cols, rows))
        .map_err(|e| e.to_string())?;
    let mut cmd = CommandBuilder::new_default_prog(); // user's $SHELL as a login shell
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    if let Some(home) = std::env::var_os("HOME") {
        cmd.cwd(home);
    }
    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave); // otherwise reads never hit EOF after the shell exits

    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

    // Bounded queue: when the webview falls behind, the reader blocks and the PTY applies back-pressure to the program.
    let (tx, rx) = sync_channel::<Vec<u8>>(16);
    thread::Builder::new()
        .name("pty-reader".into())
        .spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;

    let unacked = Arc::new((Mutex::new(0usize), Condvar::new()));
    let in_flight = Arc::clone(&unacked);
    thread::Builder::new()
        .name("pty-sender".into())
        .spawn(move || send_loop(&rx, &output, &in_flight))
        .map_err(|e| e.to_string())?;

    *state.0.lock().map_err(|e| e.to_string())? = Some(Session {
        writer,
        master: pair.master,
        unacked,
        _child: child,
    });
    Ok(())
}

/// Idle → send the first read at once (keystroke echo). Busy (last send < `COALESCE` ago) → gather reads
/// for up to `COALESCE`, so a flood becomes few large IPC messages instead of thousands of ~1 KiB ones.
fn send_loop(
    rx: &Receiver<Vec<u8>>,
    output: &Channel<InvokeResponseBody>,
    unacked: &(Mutex<usize>, Condvar),
) {
    let mut last_send: Option<Instant> = None;
    while let Ok(mut batch) = rx.recv() {
        if last_send.is_some_and(|t| t.elapsed() < COALESCE) {
            let deadline = Instant::now() + COALESCE;
            while batch.len() < MAX_BATCH {
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(more) => batch.extend_from_slice(&more),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        let _ = output.send(InvokeResponseBody::Raw(batch));
                        return;
                    }
                }
            }
        }
        {
            let (lock, cvar) = unacked;
            let Ok(guard) = lock.lock() else { return };
            let Ok(mut n) = cvar.wait_while(guard, |n| *n >= MAX_UNACKED) else {
                return;
            };
            *n += batch.len();
        }
        SENT_MSGS.fetch_add(1, Ordering::Relaxed);
        SENT_BYTES.fetch_add(batch.len(), Ordering::Relaxed);
        if output.send(InvokeResponseBody::Raw(batch)).is_err() {
            return;
        }
        last_send = Some(Instant::now());
    }
}

fn with_session<T>(
    state: &State<'_, PtyState>,
    f: impl FnOnce(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    f(guard.as_mut().ok_or("no session")?)
}

#[tauri::command]
pub fn session_write(state: State<'_, PtyState>, data: String) -> Result<(), String> {
    with_session(&state, |s| {
        s.writer
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn session_resize(state: State<'_, PtyState>, cols: u16, rows: u16) -> Result<(), String> {
    with_session(&state, |s| {
        s.master.resize(size(cols, rows)).map_err(|e| e.to_string())
    })
}

/// xterm.js acknowledges bytes once parsed; frees room for the sender.
#[tauri::command]
pub fn session_ack(state: State<'_, PtyState>, bytes: usize) -> Result<(), String> {
    with_session(&state, |s| {
        let (lock, cvar) = &*s.unacked;
        let mut n = lock.lock().map_err(|e| e.to_string())?;
        *n = n.saturating_sub(bytes);
        cvar.notify_all();
        Ok(())
    })
}
