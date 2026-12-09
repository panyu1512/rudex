//! opencode (≥ 2.x) keeps its sessions in a SQLite database, not in log files, so it has its own ingest instead of
//! the line-based `UsageProvider`. Only token counts, model, time, cost and the session directory are read, and only
//! through `json_extract` in SQL: message text never reaches Rust. The database also holds account credentials;
//! no query here touches those tables.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, params};

use crate::ingest::record_stats;
use crate::{IngestStats, Result, Store};

pub const OPENCODE: &str = "opencode";

/// Where opencode keeps its data: `$XDG_DATA_HOME/opencode`, else `~/.local/share/opencode` (on macOS too).
#[must_use]
pub fn opencode_dir(home: &Path) -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".local/share"), PathBuf::from)
        .join("opencode")
}

/// Reads the responses created or updated since the last run. A missing database is simply empty; one whose
/// schema is not the expected one (another opencode version) counts as unrecognized and never fails the ingest.
///
/// # Errors
/// On an error in Rudex's own database.
pub fn ingest_opencode(store: &mut Store, db: &Path) -> Result<IngestStats> {
    let Ok(meta) = std::fs::metadata(db) else {
        return Ok(IngestStats::default());
    };
    let key = db.to_string_lossy();
    let inode = meta.ino();
    let since = match store.cursor(OPENCODE, &key)? {
        Some((i, last_updated)) if i == inode => last_updated.cast_signed(),
        _ => -1, // new or replaced database: read it all (upserts keep totals right)
    };

    let mut stats = IngestStats {
        files_read: 1,
        ..IngestStats::default()
    };
    let Ok(rows) = read(db, since) else {
        stats.unrecognized = 1;
        record_stats(store, OPENCODE, stats.unrecognized)?;
        return Ok(stats);
    };

    // Only a database with new responses counts as read, so its other writes do not refresh the panel.
    stats.files_read = usize::from(!rows.is_empty());
    let mut last = since;
    let tx = store.conn.transaction()?;
    {
        // A response is written while it streams: the latest version of each wins.
        let mut upsert = tx.prepare_cached(
            "INSERT INTO usage (provider, dedup_key, ts, session, project, model, input, output, cw5, cw1h, cr, cost)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)
             ON CONFLICT (provider, dedup_key) DO UPDATE SET ts = ?3, session = ?4, project = ?5, model = ?6,
                input = ?7, output = ?8, cw5 = ?9, cr = ?10, cost = ?11",
        )?;
        for r in rows {
            last = last.max(r.updated);
            let Some(input) = r.input else {
                continue; // failed response: nothing billed
            };
            let Some(model) = r.model else {
                stats.unrecognized += 1;
                continue;
            };
            let n = |v: Option<i64>| v.unwrap_or(0).max(0);
            stats.new_records += upsert.execute(params![
                OPENCODE,
                r.id,
                r.created.unwrap_or(r.updated),
                r.session,
                r.directory,
                model,
                n(Some(input)),
                n(r.output) + n(r.reasoning), // reasoning is billed as output
                n(r.cache_write),
                n(r.cache_read),
                r.cost,
            ])?;
        }
        tx.execute(
            "INSERT INTO cursors (provider, path, inode, offset) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (provider, path) DO UPDATE SET inode = ?3, offset = ?4",
            params![OPENCODE, key, inode.cast_signed(), last],
        )?;
    }
    tx.commit()?;
    record_stats(store, OPENCODE, stats.unrecognized)?;
    Ok(stats)
}

struct Row {
    id: String,
    session: String,
    directory: Option<String>,
    updated: i64,
    created: Option<i64>,
    model: Option<String>,
    input: Option<i64>,
    output: Option<i64>,
    reasoning: Option<i64>,
    cache_read: Option<i64>,
    cache_write: Option<i64>,
    cost: Option<f64>,
}

fn read(db: &Path, since: i64) -> rusqlite::Result<Vec<Row>> {
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let mut stmt = conn.prepare(
        "SELECT m.id, m.session_id, s.directory, m.time_updated,
                json_extract(m.data, '$.time.created'), json_extract(m.data, '$.model.id'),
                json_extract(m.data, '$.tokens.input'), json_extract(m.data, '$.tokens.output'),
                json_extract(m.data, '$.tokens.reasoning'), json_extract(m.data, '$.tokens.cache.read'),
                json_extract(m.data, '$.tokens.cache.write'), json_extract(m.data, '$.cost')
         FROM session_message m JOIN session_v2 s ON s.id = m.session_id
         WHERE m.type = 'assistant' AND m.time_updated > ?1
         ORDER BY m.time_updated",
    )?;
    stmt.query_map([since], |r| {
        Ok(Row {
            id: r.get(0)?,
            session: r.get(1)?,
            directory: r.get(2)?,
            updated: r.get(3)?,
            created: r.get(4)?,
            model: r.get(5)?,
            input: r.get(6)?,
            output: r.get(7)?,
            reasoning: r.get(8)?,
            cache_read: r.get(9)?,
            cache_write: r.get(10)?,
            cost: r.get(11)?,
        })
    })?
    .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ingest::tests::TempDir;

    /// The parts of opencode 2.4's schema that are read, plus a credential table that must never be.
    pub(crate) fn fixture(dir: &Path) -> (PathBuf, Connection) {
        let db = dir.join("opencode.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT NOT NULL, title TEXT);
             CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL,
                seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE credential (id TEXT PRIMARY KEY, secret TEXT NOT NULL);
             INSERT INTO credential VALUES ('c', 'do-not-read');
             INSERT INTO session_v2 VALUES ('ses_1', '/w', 'private title');",
        )
        .unwrap();
        (db, conn)
    }

    pub(crate) fn assistant(conn: &Connection, id: &str, updated: i64, data: &str) {
        conn.execute(
            "INSERT INTO session_message VALUES (?1, 'ses_1', 'assistant', ?2, ?2, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET time_updated = ?2, data = ?3",
            params![id, updated, data],
        )
        .unwrap();
    }

    fn reply(created: i64, input: u64, output: u64, reasoning: u64, cost: f64) -> String {
        format!(
            r#"{{"time":{{"created":{created},"completed":{created}}},"model":{{"id":"m-1","providerID":"p"}},"content":[{{"type":"text","text":"secret answer"}}],"cost":{cost},"tokens":{{"input":{input},"output":{output},"reasoning":{reasoning},"cache":{{"read":7,"write":3}}}}}}"#
        )
    }

    /// dedup key, input, output, cw5, cr, cost, project
    type Stored = (String, i64, i64, i64, i64, Option<f64>, Option<String>);

    fn rows(store: &Store) -> Vec<Stored> {
        let mut stmt = store
            .conn
            .prepare("SELECT dedup_key, input, output, cw5, cr, cost, project FROM usage WHERE provider = 'opencode' ORDER BY dedup_key")
            .unwrap();
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .unwrap()
        .map(std::result::Result::unwrap)
        .collect()
    }

    #[test]
    fn reads_responses_incrementally_and_keeps_the_latest_version() {
        let dir = TempDir::new("opencode");
        let (db, conn) = fixture(&dir.0);
        let mut store = Store::open(&dir.0.join("u.db")).unwrap();

        assistant(&conn, "msg_a", 100, &reply(90, 1000, 20, 5, 0.5));
        // A failed response carries no tokens: nothing was billed.
        assistant(
            &conn,
            "msg_err",
            101,
            r#"{"time":{"created":95},"model":{"id":"m-1"},"error":{"name":"x"}}"#,
        );
        conn.execute("INSERT INTO session_message VALUES ('u1', 'ses_1', 'user', 9, 1, 1, '{\"text\":\"hi\"}')", []).unwrap();

        let s = ingest_opencode(&mut store, &db).unwrap();
        assert_eq!((s.new_records, s.unrecognized), (1, 0));
        assert_eq!(
            rows(&store),
            vec![("msg_a".into(), 1000, 25, 3, 7, Some(0.5), Some("/w".into()))]
        );

        // Nothing new: nothing read.
        assert_eq!(ingest_opencode(&mut store, &db).unwrap().new_records, 0);

        // The same response finished streaming (more output), and a new one arrived.
        assistant(&conn, "msg_a", 200, &reply(90, 1000, 40, 5, 0.75));
        assistant(&conn, "msg_b", 201, &reply(150, 10, 1, 0, 0.0));
        assert_eq!(ingest_opencode(&mut store, &db).unwrap().new_records, 2);
        let r = rows(&store);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].2, r[0].5), (45, Some(0.75)));
    }

    #[test]
    fn missing_database_is_empty_and_an_unknown_schema_is_unrecognized() {
        let dir = TempDir::new("opencode-bad");
        let mut store = Store::open(&dir.0.join("u.db")).unwrap();
        assert_eq!(
            ingest_opencode(&mut store, &dir.0.join("nope.db")).unwrap(),
            IngestStats::default()
        );

        let db = dir.0.join("opencode.db");
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE message (id TEXT);")
            .unwrap();
        let s = ingest_opencode(&mut store, &db).unwrap();
        assert_eq!((s.new_records, s.unrecognized), (0, 1));
    }
}
