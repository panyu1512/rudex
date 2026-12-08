use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rudex_pty::CommandBuilder;
use rudex_session::{MAX_BATCH, MAX_UNACKED, OutputSink, READ_SIZE, Session};

#[derive(Clone)]
struct TestSink {
    out: Arc<Mutex<Vec<u8>>>,
    exit: Sender<Option<u32>>,
}

impl OutputSink for TestSink {
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.out.lock().unwrap().extend_from_slice(&bytes);
        true
    }
    fn exited(&self, code: Option<u32>) {
        let _ = self.exit.send(code);
    }
}

type Probe = (TestSink, Arc<Mutex<Vec<u8>>>, Receiver<Option<u32>>);

fn sink() -> Probe {
    let out = Arc::new(Mutex::new(Vec::new()));
    let (exit, rx) = channel();
    (
        TestSink {
            out: Arc::clone(&out),
            exit,
        },
        out,
        rx,
    )
}

fn sh(script: &str) -> CommandBuilder {
    let mut cmd = CommandBuilder::new("/bin/sh");
    cmd.args(["-c", script]);
    cmd
}

fn text(out: &Mutex<Vec<u8>>) -> String {
    String::from_utf8_lossy(&out.lock().unwrap()).into_owned()
}

#[test]
fn output_then_exit_code() {
    let session = Session::spawn(sh("printf hola; exit 3"), 80, 24).unwrap();
    let (s, out, exit) = sink();
    session.attach(s);
    assert_eq!(exit.recv_timeout(Duration::from_secs(5)).unwrap(), Some(3));
    assert!(text(&out).contains("hola"));
}

#[test]
fn output_before_attach_is_kept() {
    let session = Session::spawn(sh("printf temprano"), 80, 24).unwrap();
    sleep(Duration::from_millis(300)); // child has written and exited before anyone listens
    let (s, out, exit) = sink();
    session.attach(s);
    exit.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(text(&out).contains("temprano"));
}

#[test]
fn unacked_output_is_bounded_until_acked() {
    let session = Session::spawn(sh("yes"), 80, 24).unwrap();
    let (s, out, _exit) = sink();
    session.attach(s);
    sleep(Duration::from_millis(500));
    let first = out.lock().unwrap().len();
    assert!(first > 0);
    assert!(
        first <= MAX_UNACKED + MAX_BATCH + READ_SIZE,
        "sent {first} bytes without acks"
    );
    sleep(Duration::from_millis(200));
    assert_eq!(
        out.lock().unwrap().len(),
        first,
        "output must stall without acks"
    );

    session.ack(first);
    let deadline = Instant::now() + Duration::from_secs(2);
    while out.lock().unwrap().len() == first && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    assert!(
        out.lock().unwrap().len() > first,
        "output must resume after ack"
    );
}

#[test]
fn drop_hangs_up_the_child() {
    let session = Session::spawn(sh("sleep 100"), 80, 24).unwrap();
    let (s, _out, exit) = sink();
    session.attach(s);
    let t0 = Instant::now();
    drop(session);
    exit.recv_timeout(Duration::from_secs(2))
        .expect("child still alive 2 s after drop");
    assert!(t0.elapsed() < Duration::from_secs(2));
}

#[test]
fn drop_kills_a_child_that_ignores_sighup() {
    // Trailing `true` forces the shell to fork `sleep` instead of exec'ing it, as dash does on Linux.
    let session = Session::spawn(sh("trap '' HUP; sleep 100; true"), 80, 24).unwrap();
    let (s, _out, exit) = sink();
    session.attach(s);
    sleep(Duration::from_millis(200)); // let the trap install
    drop(session);
    exit.recv_timeout(Duration::from_secs(3))
        .expect("SIGKILL fallback did not fire");
}

#[test]
fn write_reaches_the_child() {
    let mut session = Session::spawn(sh("read line; printf \"got:%s\" \"$line\""), 80, 24).unwrap();
    let (s, out, exit) = sink();
    session.attach(s);
    session.write(b"ping\n").unwrap();
    exit.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(text(&out).contains("got:ping"));
}
