//! AI-assistant usage, read only from local files (RNF-07). Each provider parses its own logs; the ingestor copies
//! them incrementally into SQLite, a cache that can always be rebuilt from the logs (ADR-0006); the dashboard
//! aggregates them with estimated costs.

mod claude;
mod dashboard;
mod ingest;
mod opencode;
mod pricing;
mod store;

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

pub use claude::ClaudeCode;
pub use dashboard::{
    Dashboard, Day, Group, SessionSummary, Status, Summary, UsageWindow, dashboard, session_summary,
};
pub use ingest::{IngestStats, ingest};
pub use opencode::{OPENCODE, ingest_opencode, opencode_dir};
pub use pricing::Pricing;
pub use store::Store;

/// Prompts above this many tokens (input + cache) are billed at long-context rates on some models.
pub const LONG_CONTEXT: u64 = 100_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Tokens {
    #[ts(type = "number")]
    pub input: u64,
    #[ts(type = "number")]
    pub output: u64,
    #[ts(type = "number")]
    pub cache_write_5m: u64,
    #[ts(type = "number")]
    pub cache_write_1h: u64,
    #[ts(type = "number")]
    pub cache_read: u64,
}

impl Tokens {
    /// Everything sent to the model: what long-context pricing is measured on.
    #[must_use]
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }

    pub fn add(&mut self, other: &Self) {
        self.input += other.input;
        self.output += other.output;
        self.cache_write_5m += other.cache_write_5m;
        self.cache_write_1h += other.cache_write_1h;
        self.cache_read += other.cache_read;
    }
}

/// One billed model response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    /// Unique per response: logs repeat the same response on several lines.
    pub dedup_key: String,
    pub ts_ms: i64,
    pub session: Option<String>,
    pub project: Option<String>,
    pub model: String,
    pub tokens: Tokens,
}

/// What a provider makes of one log line.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Record(UsageRecord),
    /// A line that carries no usage (user turns, metadata).
    Skip,
    /// Looked like usage but could not be read: counted, never fatal (formats change without notice).
    Unrecognized,
}

/// A source of usage records: the files to read and how to read one line of them.
pub trait UsageProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// Directories to scan (and watch). Missing ones are simply empty.
    fn roots(&self) -> Vec<PathBuf>;
    fn wants(&self, path: &Path) -> bool;
    fn parse_line(&self, line: &str) -> Line;
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Db(rusqlite::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Db(e) => write!(f, "usage database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
