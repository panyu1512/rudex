// Hide the extra console window on Windows release builds; harmless elsewhere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::needless_pass_by_value)] // #[tauri::command] receives State, AppHandle and args by value

mod bench;
mod ipc;
mod session;

use tauri::Manager;
use tauri::webview::PageLoadEvent;

fn main() {
    bench::START.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .manage(session::Sessions::default())
        .setup(|app| {
            bench::bench_mark("window_created"); // config windows exist by now: RNF-01 "window visible"
            // Prespawn: the shell starts while the webview is still loading (RNF-01).
            let shell = rudex_session::Session::spawn(rudex_pty::shell_command(None), 80, 24)?;
            app.state::<session::Sessions>()
                .0
                .lock()
                .map_err(|e| e.to_string())?
                .insert(session::PRESPAWNED, shell);
            Ok(())
        })
        .on_page_load(|_, payload| {
            if payload.event() == PageLoadEvent::Started {
                bench::bench_mark("page_load_started");
            }
        })
        .invoke_handler(tauri::generate_handler![
            session::session_attach,
            session::session_write,
            session::session_resize,
            session::session_ack,
            session::open_url,
            bench::bench_enabled,
            bench::bench_mark,
            bench::bench_report,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Rudex");
}
