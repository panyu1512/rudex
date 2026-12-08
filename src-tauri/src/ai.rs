//! AI usage panel: ingests local Claude Code logs in the background, re-reads them when they change, and serves
//! the dashboard. Everything stays on this machine (RNF-07).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rudex_ai_stats::{ClaudeCode, Dashboard, Pricing, SessionSummary, Store, UsageProvider};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AiState {
    db: PathBuf,
    provider: Arc<ClaudeCode>,
    /// The writer connection; the dashboard opens its own (WAL lets both run at once).
    writer: Arc<Mutex<Option<Store>>>,
    /// File watchers on the provider roots; held only to keep them running.
    #[allow(dead_code)]
    watchers: Mutex<Vec<notify::RecommendedWatcher>>,
}

/// Starts ingesting after the first frame is up (the terminal comes first: RNF-01).
pub fn init(app: &AppHandle) {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let db = rudex_pty::data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("rudex"))
        .join("usage.db");
    let state = AiState {
        db,
        provider: Arc::new(ClaudeCode::new(&home)),
        writer: Arc::new(Mutex::new(None)),
        watchers: Mutex::new(Vec::new()),
    };
    let (writer, provider, db) = (
        Arc::clone(&state.writer),
        Arc::clone(&state.provider),
        state.db.clone(),
    );
    app.manage(state);
    if !crate::config::current(app).ai.claude_code {
        return crate::applog::info(
            "AI usage off ([ai] claude_code = false): ~/.claude is not read",
        );
    }

    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("ai-ingest".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            match Store::open(&db) {
                Ok(store) => {
                    *writer
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(store);
                }
                Err(e) => return crate::applog::error(&format!("AI usage disabled: {e}")),
            }
            run_ingest(&app, &writer, provider.as_ref());
            // shortcut: watches the roots that exist now; a ~/.claude/projects created later is picked up on restart.
            let roots: Vec<PathBuf> = provider
                .roots()
                .into_iter()
                .filter(|r| r.is_dir())
                .collect();
            let mut watchers = Vec::new();
            for root in roots {
                let (app, writer, provider) =
                    (app.clone(), Arc::clone(&writer), Arc::clone(&provider));
                match rudex_config::watch(&root, move || {
                    run_ingest(&app, &writer, provider.as_ref());
                }) {
                    Ok(w) => watchers.push(w),
                    Err(e) => {
                        crate::applog::warn(&format!(
                            "AI usage live updates disabled for {}: {e}",
                            root.display()
                        ));
                    }
                }
            }
            if let Some(state) = app.try_state::<AiState>() {
                *state
                    .watchers
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = watchers;
            }
        });
}

fn run_ingest(app: &AppHandle, writer: &Mutex<Option<Store>>, provider: &dyn UsageProvider) {
    let mut guard = writer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(store) = guard.as_mut() else { return };
    match rudex_ai_stats::ingest(store, provider) {
        Ok(stats) if stats.files_read > 0 => {
            let _ = app.emit("ai-updated", ());
        }
        Ok(_) => {}
        Err(e) => crate::applog::error(&format!("AI usage ingest failed: {e}")),
    }
}

fn pricing() -> (Pricing, Vec<String>) {
    match rudex_config::config_dir() {
        Some(dir) => Pricing::with_overrides(&dir.join("pricing.toml")),
        None => (Pricing::builtin(), Vec::new()),
    }
}

#[tauri::command]
pub fn ai_dashboard(state: State<'_, AiState>) -> Result<Dashboard, String> {
    let store = Store::open(&state.db).map_err(|e| e.to_string())?;
    let (pricing, errors) = pricing();
    #[allow(clippy::cast_possible_truncation)] // ms since 1970 fit an i64
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let mut dashboard = rudex_ai_stats::dashboard(&store, state.provider.id(), &pricing, now)
        .map_err(|e| e.to_string())?;
    dashboard.status.pricing_errors = errors;
    Ok(dashboard)
}

/// The assistant session a pane is running: started in `cwd` at or after `since_ms` (RF-10).
#[tauri::command]
pub fn ai_session(
    state: State<'_, AiState>,
    cwd: &str,
    since_ms: i64,
) -> Result<Option<SessionSummary>, String> {
    let store = Store::open(&state.db).map_err(|e| e.to_string())?;
    rudex_ai_stats::session_summary(&store, state.provider.id(), cwd, since_ms, &pricing().0)
        .map_err(|e| e.to_string())
}

/// Rebuilds the cache from the logs (e.g. after a format change).
#[tauri::command]
pub fn ai_reindex(app: AppHandle, state: State<'_, AiState>) {
    let (writer, provider) = (Arc::clone(&state.writer), Arc::clone(&state.provider));
    let _ = std::thread::Builder::new()
        .name("ai-reindex".into())
        .spawn(move || {
            if let Some(store) = writer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_mut()
            {
                let _ = store.reset(provider.id());
            }
            run_ingest(&app, &writer, provider.as_ref());
            let _ = app.emit("ai-updated", ());
        });
}
