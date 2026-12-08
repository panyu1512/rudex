//! Performance floor for the PTY → coalescer → sink path (ignored by default; CI runs it in release).
//! The floor is about a third of a laptop's figure: it catches a collapse, not noise (shared CI runners).

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use rudex_pty::CommandBuilder;
use rudex_session::{OutputSink, Session};

const MIB: usize = 1024 * 1024;
const FLOOR_MIB_PER_S: f64 = 12.0; // ~36 MiB/s on an M3 Pro: the macOS PTY (≈1 KiB reads) is the bottleneck, not xterm

/// Reports each batch so the test can acknowledge it, like the webview does after parsing.
struct Counting(Sender<Option<usize>>);

impl OutputSink for Counting {
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.0.send(Some(bytes.len())).is_ok()
    }
    fn exited(&self, _code: Option<u32>) {
        let _ = self.0.send(None);
    }
}

#[test]
#[ignore = "performance: run with --release -- --ignored"]
fn hundred_mib_through_the_session() {
    let mut cmd = CommandBuilder::new("/bin/sh");
    cmd.args([
        "-c",
        "yes 'Rudex throughput 0123456789 abcdefghijklmnopqrstuvwxyz' | head -c 104857600",
    ]);
    let session = Session::spawn(cmd, 120, 40).unwrap();
    let (tx, rx) = channel();
    let start = Instant::now();
    session.attach(Counting(tx));
    let mut total = 0;
    while let Ok(Some(n)) = rx.recv_timeout(Duration::from_secs(60)) {
        total += n;
        session.ack(n);
    }
    let secs = start.elapsed().as_secs_f64();
    #[allow(clippy::cast_precision_loss)]
    let rate = total as f64 / MIB as f64 / secs;
    println!(
        "{} MiB in {secs:.2} s = {rate:.0} MiB/s (floor {FLOOR_MIB_PER_S})",
        total / MIB
    );
    assert!(total >= 100 * MIB, "only {total} bytes arrived");
    assert!(
        rate >= FLOOR_MIB_PER_S,
        "{rate:.0} MiB/s is below the {FLOOR_MIB_PER_S} MiB/s floor"
    );
}
