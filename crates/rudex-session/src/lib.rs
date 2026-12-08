//! Session = PTY + reader + output coalescer + ack-based flow control. No Tauri dependency: output goes to an
//! [`OutputSink`]. Numbers validated in F0 (docs/bench/f0.md).

use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use rudex_pty::{CommandBuilder, MasterPty, native_pty_system, size};
use rustix::process::{Pid, Signal, kill_process_group};

/// Upper bound of one message; the sender merges queued reads up to this size.
pub const MAX_BATCH: usize = 256 * 1024;
/// Bytes sent but not yet acknowledged by the consumer. Bounds the backlog, and with it Ctrl+C latency.
pub const MAX_UNACKED: usize = 1024 * 1024;
/// Size of one PTY read.
pub const READ_SIZE: usize = 64 * 1024;
/// While output keeps flowing, gather reads for up to this long before sending.
const COALESCE: Duration = Duration::from_millis(4);
/// Grace period between SIGHUP and SIGKILL when a session is dropped.
const KILL_GRACE: Duration = Duration::from_millis(500);

/// Where a session's output goes (the webview channel in the app, a buffer in tests).
pub trait OutputSink: Send + Sync + 'static {
    /// Sends one batch. Returning `false` stops the session's output for good.
    fn send(&self, bytes: Vec<u8>) -> bool;
    /// Called once, after the last output, when the child exited. `None` if killed by a signal.
    fn exited(&self, code: Option<u32>);
}

#[derive(Default)]
struct State {
    sink: Option<Arc<dyn OutputSink>>,
    unacked: usize,
    exited: bool,
    exit_code: Option<u32>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> Option<MutexGuard<'_, State>> {
        self.state.lock().ok()
    }

    /// Blocks until a sink is attached and there is room under `MAX_UNACKED`, then reserves `len` bytes.
    fn reserve(&self, len: usize) -> Option<Arc<dyn OutputSink>> {
        let guard = self.lock()?;
        let mut s = self
            .changed
            .wait_while(guard, |s| s.sink.is_none() || s.unacked >= MAX_UNACKED)
            .ok()?;
        s.unacked += len;
        s.sink.clone()
    }

    fn wait_exit(&self) -> Option<(Arc<dyn OutputSink>, Option<u32>)> {
        let guard = self.lock()?;
        let s = self
            .changed
            .wait_while(guard, |s| s.sink.is_none() || !s.exited)
            .ok()?;
        Some((s.sink.clone()?, s.exit_code))
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        if let Some(mut s) = self.lock() {
            f(&mut s);
            self.changed.notify_all();
        }
    }
}

pub struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    pid: Option<u32>,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("pid", &self.pid)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Spawns `cmd` on a new PTY. Output is buffered (bounded) until [`Session::attach`].
    ///
    /// # Errors
    /// If the PTY cannot be opened or the command cannot be spawned.
    pub fn spawn(cmd: CommandBuilder, cols: u16, rows: u16) -> io::Result<Self> {
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(io::Error::other)?;
        let mut child = pair.slave.spawn_command(cmd).map_err(io::Error::other)?;
        drop(pair.slave); // otherwise reads never hit EOF after the child exits

        let reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let writer = pair.master.take_writer().map_err(io::Error::other)?;
        let pid = child.process_id();
        let shared = Arc::new(Shared::default());

        // Bounded queue: when the consumer falls behind, the reader blocks and the PTY throttles the program.
        let (tx, rx) = sync_channel::<Vec<u8>>(16);
        spawn_named("pty-reader", move || read_loop(reader, &tx))?;
        let s = Arc::clone(&shared);
        spawn_named("pty-sender", move || send_loop(&rx, &s))?;
        let s = Arc::clone(&shared);
        spawn_named("pty-waiter", move || {
            // Always reaped here, so no zombie survives the session.
            let code = child.wait().ok().map(|status| status.exit_code());
            s.update(|st| {
                st.exited = true;
                st.exit_code = code;
            });
        })?;

        Ok(Self {
            master: pair.master,
            writer,
            pid,
            shared,
        })
    }

    /// Connects the output. Anything produced before (prespawn) is delivered first.
    pub fn attach(&self, sink: impl OutputSink) {
        self.shared.update(|s| s.sink = Some(Arc::new(sink)));
    }

    /// # Errors
    /// If the PTY is closed.
    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.writer.write_all(data)
    }

    /// # Errors
    /// If the PTY rejects the new size.
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.master
            .resize(size(cols, rows))
            .map_err(io::Error::other)
    }

    /// The consumer has processed `bytes`; frees room for more output.
    pub fn ack(&self, bytes: usize) {
        self.shared
            .update(|s| s.unacked = s.unacked.saturating_sub(bytes));
    }
}

impl Drop for Session {
    /// SIGHUP to the shell's process group now, SIGKILL after a grace period. The group, not the pid: a child
    /// that ignores SIGHUP (or a shell that forked instead of exec'ing, like dash) would keep the PTY open.
    fn drop(&mut self) {
        // The shell is a session leader (portable-pty calls setsid), so its pid is the group id.
        let Some(pgid) = self.pid.and_then(|p| Pid::from_raw(p.cast_signed())) else {
            return;
        };
        let _ = kill_process_group(pgid, Signal::HUP);
        let _ = spawn_named("pty-reaper", move || {
            thread::sleep(KILL_GRACE);
            let _ = kill_process_group(pgid, Signal::KILL); // ESRCH if everyone already left: ignored
        });
    }
}

fn spawn_named(name: &str, f: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name(name.into()).spawn(f).map(drop)
}

fn read_loop(mut reader: Box<dyn Read + Send>, tx: &std::sync::mpsc::SyncSender<Vec<u8>>) {
    let mut buf = vec![0u8; READ_SIZE];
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
}

/// Idle → the first read goes out at once (keystroke echo). Busy (last send < `COALESCE` ago) → gather reads for
/// up to `COALESCE`, so a flood becomes few large messages instead of thousands of ~1 KiB ones (macOS PTY reads).
fn send_loop(rx: &Receiver<Vec<u8>>, shared: &Shared) {
    let mut last_send: Option<Instant> = None;
    let mut eof = false;
    while !eof {
        let Ok(mut batch) = rx.recv() else { break };
        if last_send.is_some_and(|t| t.elapsed() < COALESCE) {
            let deadline = Instant::now() + COALESCE;
            while batch.len() < MAX_BATCH {
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(more) => batch.extend_from_slice(&more),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        eof = true;
                        break;
                    }
                }
            }
        }
        let Some(sink) = shared.reserve(batch.len()) else {
            return;
        };
        if !sink.send(batch) {
            return;
        }
        last_send = Some(Instant::now());
    }
    // shortcut: exit is reported at PTY EOF, so a background job still holding the tty keeps the session open; watch the waiter too if that bites.
    if let Some((sink, code)) = shared.wait_exit() {
        sink.exited(code);
    }
}
