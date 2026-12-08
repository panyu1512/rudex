//! Shell integration end to end: a real shell on a real PTY must emit the OSC 133 / OSC 7 sequences the frontend
//! turns into blocks. Each test uses a throwaway HOME, so the developer's dotfiles play no part.
//! `RUDEX_TEST_ZSHRC` adds lines to that .zshrc (CI runs it with starship and oh-my-zsh + powerlevel10k).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rudex_session::{OutputSink, Session};

struct Sink {
    out: Arc<Mutex<Vec<u8>>>,
    exit: Sender<Option<u32>>,
}

impl OutputSink for Sink {
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.out.lock().unwrap().extend_from_slice(&bytes);
        true
    }
    fn exited(&self, code: Option<u32>) {
        let _ = self.exit.send(code);
    }
}

struct Run {
    session: Session,
    out: Arc<Mutex<Vec<u8>>>,
    exit: Receiver<Option<u32>>,
}

impl Run {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }

    /// Waits until `needle` has appeared `n` times in the output.
    fn wait_for(&self, needle: &str, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while self.text().matches(needle).count() < n {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {n}× {needle:?}; output:\n{:?}",
                self.text()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn type_line(&mut self, line: &str) {
        self.session.write(format!("{line}\r").as_bytes()).unwrap();
    }
}

fn which(shell: &str) -> Option<PathBuf> {
    ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
        .iter()
        .map(|d| Path::new(d).join(shell))
        .find(|p| p.exists())
}

fn temp_home(tag: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("rudex-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn start(shell: &Path, home: &Path) -> Run {
    let integration = rudex_pty::install_integration(&home.join(".rudex-data")).unwrap();
    let mut cmd = rudex_pty::command_for(shell, Some(home), Some(&integration));
    cmd.env("HOME", home);
    cmd.env_remove("RUDEX_ZDOTDIR"); // never the developer's own ZDOTDIR
    cmd.env("BASH_SILENCE_DEPRECATION_WARNING", "1");
    // Ubuntu's /etc/zsh/zshrc runs compinit, which stops at an interactive "insecure directories" question on
    // CI runners (group-writable site-functions). Not ours to test.
    cmd.env("skip_global_compinit", "1");
    let session = Session::spawn(cmd, 120, 40).unwrap();
    let out = Arc::new(Mutex::new(Vec::new()));
    let (tx, exit) = channel();
    session.attach(Sink {
        out: Arc::clone(&out),
        exit: tx,
    });
    Run { session, out, exit }
}

/// Runs `true` and `false` and checks the block sequences; `with_command` is false where the shell cannot report
/// the command line (bash < 4.4).
fn check_blocks(shell: &Path, home: &Path, with_command: bool) {
    let before = listing(home);
    let mut run = start(shell, home);
    run.wait_for("\x1b]133;A\x07", 1);
    run.type_line("true");
    run.wait_for("\x1b]133;D;0\x07", 1);
    run.type_line("false");
    run.wait_for("\x1b]133;D;1\x07", 1);
    run.wait_for("\x1b]133;A\x07", 3);
    let text = run.text();
    assert!(text.contains("\x1b]7;file://"), "no OSC 7 in {text:?}");
    if with_command {
        let c_true = text.find("\x1b]133;C;true\x07").expect("C;true");
        let d_true = text.find("\x1b]133;D;0\x07").unwrap();
        let c_false = text.find("\x1b]133;C;false\x07").expect("C;false");
        assert!(
            c_true < d_true && d_true < c_false,
            "sequences out of order: {text:?}"
        );
    }
    run.type_line("exit");
    run.exit
        .recv_timeout(Duration::from_secs(10))
        .expect("shell did not exit");
    let mut after = listing(home);
    // Histories and the caches prompt frameworks write (compinit, starship, p10k) are not ours.
    let not_ours = [
        ".rudex-data",
        ".zsh_history",
        ".bash_history",
        ".zcompdump",
        ".cache",
        ".local",
        ".config",
    ];
    after.retain(|n| !not_ours.iter().any(|p| n.starts_with(p)));
    assert_eq!(
        after, before,
        "integration must not create dotfiles in HOME"
    );
}

#[test]
fn zsh_emits_blocks() {
    let Some(zsh) = which("zsh") else {
        return eprintln!("skipped: zsh not installed");
    };
    let home = temp_home("zsh");
    // An empty .zshrc avoids zsh-newuser-install; CI appends a prompt framework here.
    std::fs::write(
        home.join(".zshrc"),
        std::env::var("RUDEX_TEST_ZSHRC").unwrap_or_default(),
    )
    .unwrap();
    check_blocks(&zsh, &home, true);
}

#[test]
fn zsh_quotes_multiline_and_backslashes() {
    let Some(zsh) = which("zsh") else {
        return eprintln!("skipped: zsh not installed");
    };
    let home = temp_home("zsh-quote");
    std::fs::write(home.join(".zshrc"), "").unwrap();
    let mut run = start(&zsh, &home);
    run.wait_for("\x1b]133;A\x07", 1);
    run.type_line("echo 'a\\b'");
    run.wait_for("\x1b]133;D;0\x07", 1);
    assert!(
        run.text().contains("\x1b]133;C;echo 'a\\\\b'\x07"),
        "{:?}",
        run.text()
    );
    run.type_line("exit");
    let _ = run.exit.recv_timeout(Duration::from_secs(10));
}

#[test]
fn bash_emits_blocks() {
    let Some(bash) = which("bash") else {
        return eprintln!("skipped: bash not installed");
    };
    let version = std::process::Command::new(&bash)
        .args(["-c", "echo $((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1]))"])
        .output()
        .unwrap();
    let version: u32 = String::from_utf8_lossy(&version.stdout)
        .trim()
        .parse()
        .unwrap();
    check_blocks(&bash, &temp_home("bash"), version >= 404);
}

#[test]
fn fish_emits_blocks() {
    let Some(fish) = which("fish") else {
        return eprintln!("skipped: fish not installed");
    };
    check_blocks(&fish, &temp_home("fish"), true);
}
