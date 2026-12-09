//! SQLite cache of usage records (ADR-0006). Derived data only: a schema change drops and rebuilds it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::Result;

const SCHEMA_VERSION: i64 = 2; // 2: `cost` reported by the provider

pub struct Store {
    pub(crate) conn: Connection,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

impl Store {
    /// Opens (creating if needed) the database. Several connections may be open: WAL lets the dashboard read
    /// while the ingestor writes.
    ///
    /// # Errors
    /// If the file cannot be created or opened.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != SCHEMA_VERSION {
            conn.execute_batch(
                "DROP TABLE IF EXISTS usage; DROP TABLE IF EXISTS cursors; DROP TABLE IF EXISTS provider_stats;",
            )?;
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS usage (
                provider TEXT NOT NULL, dedup_key TEXT NOT NULL, ts INTEGER NOT NULL,
                session TEXT, project TEXT, model TEXT NOT NULL,
                input INTEGER NOT NULL, output INTEGER NOT NULL, cw5 INTEGER NOT NULL, cw1h INTEGER NOT NULL,
                cr INTEGER NOT NULL,
                cost REAL, -- USD as the provider itself reports it (opencode); NULL: priced from pricing.toml
                PRIMARY KEY (provider, dedup_key)) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS usage_ts ON usage (provider, ts);
             CREATE TABLE IF NOT EXISTS cursors (
                provider TEXT NOT NULL, path TEXT NOT NULL, inode INTEGER NOT NULL, offset INTEGER NOT NULL,
                PRIMARY KEY (provider, path));
             CREATE TABLE IF NOT EXISTS provider_stats (
                provider TEXT PRIMARY KEY, unrecognized INTEGER NOT NULL, last_ingest INTEGER);",
        )?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self { conn })
    }

    pub(crate) fn cursor(&self, provider: &str, path: &str) -> Result<Option<(u64, u64)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT inode, offset FROM cursors WHERE provider = ?1 AND path = ?2",
                params![provider, path],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?.cast_unsigned(),
                        r.get::<_, i64>(1)?.cast_unsigned(),
                    ))
                },
            )
            .optional()?)
    }

    /// Forgets everything read from `provider`, so the next ingest starts from scratch.
    ///
    /// # Errors
    /// On a database error.
    pub fn reset(&mut self, provider: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        for table in ["usage", "cursors", "provider_stats"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE provider = ?1"),
                [provider],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
