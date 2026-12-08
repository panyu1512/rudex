// Hide the extra console window on Windows release builds; harmless elsewhere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::needless_pass_by_value)] // #[tauri::command] receives State, AppHandle and args by value

mod bench;
mod ipc;
mod pty;

fn main() {
    bench::START.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .manage(pty::PtyState::default())
        .setup(|_| {
            bench::bench_mark("tauri_setup");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pty::session_create,
            pty::session_write,
            pty::session_resize,
            pty::session_ack,
            bench::bench_enabled,
            bench::bench_mark,
            bench::bench_report,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Rudex");
}
