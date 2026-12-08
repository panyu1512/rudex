//! F0 spike: benchmark hooks. `RUDEX_BENCH=1` makes the frontend run the automated benchmark and exit.

use std::sync::OnceLock;
use std::time::Instant;

pub static START: OnceLock<Instant> = OnceLock::new();

#[tauri::command]
pub fn bench_enabled() -> bool {
    std::env::var_os("RUDEX_BENCH").is_some()
}

/// Milliseconds since the Rust `main` started (≈ process start).
#[tauri::command]
pub fn bench_mark(label: &str) -> f64 {
    let ms = START
        .get()
        .map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0);
    eprintln!("[bench] {label}: {ms:.1} ms");
    ms
}

#[tauri::command]
pub fn bench_report(app: tauri::AppHandle, report: &str) {
    let msgs = crate::pty::SENT_MSGS.load(std::sync::atomic::Ordering::Relaxed);
    let bytes = crate::pty::SENT_BYTES.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "[bench] ipc: {msgs} messages, {} KiB avg",
        bytes / msgs.max(1) / 1024
    );
    println!("{report}");
    if bench_enabled() {
        app.exit(0);
    }
}
