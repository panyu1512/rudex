// Hide the extra console window on Windows release builds; harmless elsewhere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::needless_pass_by_value)] // #[tauri::command] receives State, AppHandle and args by value

mod ai;
mod applog;
mod bench;
mod config;
mod session;
mod state;

use tauri::Manager as _;
use tauri::webview::PageLoadEvent;

fn main() {
    bench::START.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .setup(|app| {
            bench::bench_mark("window_created"); // config windows exist by now: RNF-01 "window visible"
            if let Ok(dir) = app.path().app_log_dir() {
                applog::init(&dir);
            }
            config::init(app.handle());
            // Prespawn: the shell starts while the webview is still loading (RNF-01).
            app.manage(session::install_integration());
            // Prespawn in the first pane's saved directory, so a restored layout needs no `cd` typed into the shell.
            let cwd = state::load().and_then(|s| state::startup_cwd(&s));
            let shell = rudex_session::Session::spawn(
                session::shell(app.handle(), cwd.as_deref()),
                80,
                24,
            )?;
            app.manage(session::Sessions::with_prespawned(shell));
            ai::init(app.handle());
            Ok(())
        })
        .on_page_load(|_, payload| {
            if payload.event() == PageLoadEvent::Started {
                bench::bench_mark("page_load_started");
            }
        })
        .invoke_handler(tauri::generate_handler![
            session::session_attach,
            session::session_create,
            session::session_close,
            config::config_get,
            state::state_load,
            state::state_save,
            ai::ai_dashboard,
            ai::ai_session,
            ai::ai_reindex,
            session::session_write,
            session::session_resize,
            session::session_ack,
            session::open_url,
            bench::bench_mode,
            bench::bench_mark,
            bench::bench_report,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Rudex");
}
