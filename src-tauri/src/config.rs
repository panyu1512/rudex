//! Config state: loaded once in `setup`, reloaded on file changes and pushed to the webview as `config-changed`.

use std::any::Any;
use std::sync::Mutex;

use rudex_config::Loaded;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct ConfigState {
    loaded: Mutex<Loaded>,
    /// Keeps the file watcher alive for the app's lifetime.
    _watcher: Mutex<Option<Box<dyn Any + Send>>>,
}

/// Loads the config, paints the window with the theme background and starts hot-reload.
pub fn init(app: &AppHandle) {
    let dir = rudex_config::config_dir().unwrap_or_else(|| std::env::temp_dir().join("rudex")); // no $HOME: still usable
    let loaded = rudex_config::load(&dir, None);
    paint_window(app, &loaded);

    let handle = app.clone();
    let dir_to_watch = dir.clone();
    let watcher = rudex_config::watch(&dir_to_watch, move || reload(&handle, &dir))
        .map(|w| Box::new(w) as Box<dyn Any + Send>)
        .map_err(|e| crate::applog::warn(&format!("config hot-reload disabled: {e}")))
        .ok();
    app.manage(ConfigState {
        loaded: Mutex::new(loaded),
        _watcher: Mutex::new(watcher),
    });
}

/// The config as loaded now (defaults before `init`).
pub fn current(app: &AppHandle) -> rudex_config::Config {
    app.try_state::<ConfigState>()
        .and_then(|s| s.loaded.lock().ok().map(|l| l.config.clone()))
        .unwrap_or_default()
}

fn reload(app: &AppHandle, dir: &std::path::Path) {
    let state = app.state::<ConfigState>();
    let Ok(mut current) = state.loaded.lock() else {
        return;
    };
    *current = rudex_config::load(dir, Some(&current.config));
    paint_window(app, &current);
    let _ = app.emit("config-changed", &*current);
}

/// The native window background shows before the webview paints (RNF-01): match the theme.
fn paint_window(app: &AppHandle, loaded: &Loaded) {
    let hex = loaded.theme.background.0.trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_background_color(Some(tauri::window::Color(
            channel(0),
            channel(2),
            channel(4),
            255,
        )));
    }
}

impl ConfigState {
    /// `shell.integration`, read when a shell is spawned (so a change applies to new tabs).
    pub fn integration(&self) -> bool {
        self.loaded
            .lock()
            .map_or(true, |l| l.config.shell.integration)
    }
}

#[tauri::command]
pub fn config_get(state: State<'_, ConfigState>) -> Result<Loaded, String> {
    state
        .loaded
        .lock()
        .map(|l| l.clone())
        .map_err(|e| e.to_string())
}
