//! AI usage panel: ingests local Claude Code logs and opencode's database in the background, re-reads them when they change, and serves
//! the dashboard. Everything stays on this machine (RNF-07).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rudex_ai_stats::{
    ClaudeCode, Dashboard, IngestStats, OPENCODE, Pricing, SessionSummary, Store, UsageProvider,
};
use tauri::{AppHandle, Emitter, Manager, State};

/// Where usage comes from: Claude Code's JSONL logs, or opencode's SQLite database.
#[derive(Clone)]
enum Source {
    Claude(Arc<ClaudeCode>),
    /// opencode's data directory (`opencode.db` inside).
    OpenCode(PathBuf),
}

impl Source {
    fn id(&self) -> &'static str {
        match self {
            Self::Claude(p) => p.id(),
            Self::OpenCode(_) => OPENCODE,
        }
    }

    /// Directories watched for changes.
    fn roots(&self) -> Vec<PathBuf> {
        match self {
            Self::Claude(p) => p.roots(),
            Self::OpenCode(dir) => vec![dir.clone()],
        }
    }

    fn ingest(&self, store: &mut Store) -> rudex_ai_stats::Result<IngestStats> {
        match self {
            Self::Claude(p) => rudex_ai_stats::ingest(store, p.as_ref()),
            Self::OpenCode(dir) => rudex_ai_stats::ingest_opencode(store, &dir.join("opencode.db")),
        }
    }
}

pub struct AiState {
    db: PathBuf,
    /// The enabled sources (`[ai]` in the config, read at launch).
    sources: Vec<Source>,
    /// The writer connection; the dashboard opens its own (WAL lets both run at once).
    writer: Arc<Mutex<Option<Store>>>,
    /// File watchers on the source roots; held only to keep them running.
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
    let ai = crate::config::current(app).ai;
    let mut sources = Vec::new();
    if ai.claude_code {
        sources.push(Source::Claude(Arc::new(ClaudeCode::new(&home))));
    }
    if ai.opencode {
        sources.push(Source::OpenCode(rudex_ai_stats::opencode_dir(&home)));
    }
    if !ai.claude_code || !ai.opencode {
        crate::applog::info(&format!(
            "AI usage sources: claude_code = {}, opencode = {} (disabled ones are never read)",
            ai.claude_code, ai.opencode
        ));
    }
    let state = AiState {
        db,
        sources: sources.clone(),
        writer: Arc::new(Mutex::new(None)),
        watchers: Mutex::new(Vec::new()),
    };
    let (writer, db) = (Arc::clone(&state.writer), state.db.clone());
    app.manage(state);
    if sources.is_empty() {
        return;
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
            let mut watchers = Vec::new();
            for source in sources {
                run_ingest(&app, &writer, &source);
                // shortcut: watches the roots that exist now; one created later is picked up on restart.
                for root in source.roots().into_iter().filter(|r| r.is_dir()) {
                    let (app, writer, source) = (app.clone(), Arc::clone(&writer), source.clone());
                    match rudex_config::watch(&root, move || run_ingest(&app, &writer, &source)) {
                        Ok(w) => watchers.push(w),
                        Err(e) => crate::applog::warn(&format!(
                            "AI usage live updates disabled for {}: {e}",
                            root.display()
                        )),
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

fn run_ingest(app: &AppHandle, writer: &Mutex<Option<Store>>, source: &Source) {
    let mut guard = writer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(store) = guard.as_mut() else { return };
    match source.ingest(store) {
        Ok(stats) if stats.files_read > 0 => {
            let _ = app.emit("ai-updated", ());
        }
        Ok(_) => {}
        Err(e) => crate::applog::error(&format!("AI usage ingest ({}) failed: {e}", source.id())),
    }
}

fn pricing() -> (Pricing, Vec<String>) {
    match rudex_config::config_dir() {
        Some(dir) => Pricing::with_overrides(&dir.join("pricing.toml")),
        None => (Pricing::builtin(), Vec::new()),
    }
}

/// `provider`: one provider id, or `None` for all of them together.
#[tauri::command]
pub fn ai_dashboard(
    state: State<'_, AiState>,
    provider: Option<&str>,
) -> Result<Dashboard, String> {
    let store = Store::open(&state.db).map_err(|e| e.to_string())?;
    let (pricing, errors) = pricing();
    #[allow(clippy::cast_possible_truncation)] // ms since 1970 fit an i64
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let mut dashboard =
        rudex_ai_stats::dashboard(&store, provider, &pricing, now).map_err(|e| e.to_string())?;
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
    rudex_ai_stats::session_summary(&store, "claude-code", cwd, since_ms, &pricing().0)
        .map_err(|e| e.to_string())
}

/// Rebuilds the cache from the logs (e.g. after a format change).
#[tauri::command]
pub fn ai_reindex(app: AppHandle, state: State<'_, AiState>) {
    let (writer, sources) = (Arc::clone(&state.writer), state.sources.clone());
    let _ = std::thread::Builder::new()
        .name("ai-reindex".into())
        .spawn(move || {
            if let Some(store) = writer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_mut()
            {
                for source in &sources {
                    let _ = store.reset(source.id());
                }
            }
            for source in &sources {
                run_ingest(&app, &writer, source);
            }
            let _ = app.emit("ai-updated", ());
        });
}
