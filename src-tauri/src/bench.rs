//! Benchmark hooks (docs/bench/f0.md). `RUDEX_BENCH=1` makes the frontend run the automated benchmark and exit.

use std::sync::OnceLock;
use std::time::Instant;

pub static START: OnceLock<Instant> = OnceLock::new();

/// `RUDEX_BENCH=smoke` → `"smoke"`; any other value → `"full"`; unset → `None` (normal run).
#[tauri::command]
pub fn bench_mode() -> Option<&'static str> {
    let mode = std::env::var("RUDEX_BENCH").ok()?;
    Some(if mode == "smoke" { "smoke" } else { "full" })
}

/// Milliseconds since the Rust `main` started (≈ process start).
#[tauri::command]
pub fn bench_mark(label: &str) -> f64 {
    let ms = START
        .get()
        .map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0);
    if bench_mode().is_some() {
        eprintln!("[bench] {label}: {ms:.1} ms");
    }
    ms
}

#[tauri::command]
pub fn bench_report(app: tauri::AppHandle, report: &str) {
    println!("{report}");
    if bench_mode().is_some() {
        app.exit(0);
    }
}
