//! Incremental ingest: each file is read from where the last run stopped (offset + inode), and only complete
//! lines are consumed. A file that shrank or was replaced is read again from the start; duplicates are ignored by
//! the primary key, so re-reading never double counts.

use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::{Line, Result, Store, UsageProvider};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IngestStats {
    pub files_read: usize,
    pub new_records: usize,
    pub unrecognized: usize,
}

/// Reads whatever is new in the provider's files.
///
/// # Errors
/// On a database error. Unreadable files are skipped: one bad file must not stop the rest.
pub fn ingest(store: &mut Store, provider: &dyn UsageProvider) -> Result<IngestStats> {
    let mut files = Vec::new();
    for root in provider.roots() {
        collect(&root, provider, &mut files);
    }
    let mut stats = IngestStats::default();
    for path in files {
        if let Ok(Some(file_stats)) = ingest_file(store, provider, &path) {
            stats.files_read += 1;
            stats.new_records += file_stats.new_records;
            stats.unrecognized += file_stats.unrecognized;
        }
    }
    record_stats(store, provider.id(), stats.unrecognized)?;
    Ok(stats)
}

/// Adds this run's unrecognized count and marks the ingest time.
pub(crate) fn record_stats(store: &Store, provider: &str, unrecognized: usize) -> Result<()> {
    #[allow(clippy::cast_possible_truncation)] // ms since 1970 fit an i64
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    store.conn.execute(
        "INSERT INTO provider_stats (provider, unrecognized, last_ingest) VALUES (?1, ?2, ?3)
         ON CONFLICT (provider) DO UPDATE SET unrecognized = unrecognized + ?2, last_ingest = ?3",
        params![
            provider,
            i64::try_from(unrecognized).unwrap_or(i64::MAX),
            now
        ],
    )?;
    Ok(())
}

/// Files under `dir` the provider wants. Symlinks are not followed: only what really lives under the root is read.
fn collect(dir: &Path, provider: &dyn UsageProvider, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect(&path, provider, out);
        } else if meta.is_file() && provider.wants(&path) {
            out.push(path);
        }
    }
}

/// `Ok(None)` when there was nothing new.
fn ingest_file(
    store: &mut Store,
    provider: &dyn UsageProvider,
    path: &Path,
) -> Result<Option<IngestStats>> {
    let key = path.to_string_lossy();
    let meta = std::fs::metadata(path)?;
    let (inode, len) = (meta.ino(), meta.len());
    let start = match store.cursor(provider.id(), &key)? {
        Some((i, offset)) if i == inode && offset <= len => offset,
        _ => 0, // new, replaced or truncated: read it all again (dedup keeps totals right)
    };
    if start == len {
        return Ok(None);
    }

    let mut reader = BufReader::new(File::open(path)?);
    reader.seek(SeekFrom::Start(start))?;
    let mut stats = IngestStats::default();
    let mut consumed = 0u64;
    let mut buf = Vec::new();
    let tx = store.conn.transaction()?;
    {
        let mut insert = tx.prepare_cached(
            "INSERT OR IGNORE INTO usage (provider, dedup_key, ts, session, project, model, input, output, cw5, cw1h, cr)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        loop {
            buf.clear();
            let n = reader.read_until(b'\n', &mut buf)?;
            if n == 0 || buf.last() != Some(&b'\n') {
                break; // EOF, or a line still being written: picked up next time
            }
            consumed += n as u64;
            let Ok(line) = std::str::from_utf8(&buf) else {
                stats.unrecognized += 1;
                continue;
            };
            match provider.parse_line(line.trim_end()) {
                Line::Record(r) => {
                    let t = r.tokens;
                    stats.new_records += insert.execute(params![
                        provider.id(),
                        r.dedup_key,
                        r.ts_ms,
                        r.session,
                        r.project,
                        r.model,
                        t.input.cast_signed(),
                        t.output.cast_signed(),
                        t.cache_write_5m.cast_signed(),
                        t.cache_write_1h.cast_signed(),
                        t.cache_read.cast_signed(),
                    ])?;
                }
                Line::Unrecognized => stats.unrecognized += 1,
                Line::Skip => {}
            }
        }
        tx.execute(
            "INSERT INTO cursors (provider, path, inode, offset) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (provider, path) DO UPDATE SET inode = ?3, offset = ?4",
            params![
                provider.id(),
                key,
                inode.cast_signed(),
                (start + consumed).cast_signed()
            ],
        )?;
    }
    tx.commit()?;
    Ok(Some(stats))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use super::*;
    use crate::ClaudeCode;

    pub(crate) struct TempDir(pub PathBuf);
    impl TempDir {
        pub(crate) fn new(tag: &str) -> Self {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("rudex-ai-{tag}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("fixtures/claude-code")
                .join(name),
        )
        .unwrap()
    }

    fn count(store: &Store) -> i64 {
        store
            .conn
            .query_row("SELECT count(*) FROM usage", [], |r| r.get(0))
            .unwrap()
    }

    fn setup() -> (TempDir, Store, ClaudeCode, PathBuf) {
        let dir = TempDir::new("ingest");
        let logs = dir.0.join("projects/-home-user-project-a");
        std::fs::create_dir_all(&logs).unwrap();
        let store = Store::open(&dir.0.join("usage.db")).unwrap();
        let provider = ClaudeCode::at(dir.0.join("projects"));
        (dir, store, provider, logs.join("s1.jsonl"))
    }

    #[test]
    fn dedups_and_counts_unrecognized() {
        let (_dir, mut store, provider, file) = setup();
        std::fs::write(&file, fixture("v2-current.jsonl")).unwrap();
        let stats = ingest(&mut store, &provider).unwrap();
        assert_eq!(
            (stats.files_read, stats.new_records, stats.unrecognized),
            (1, 3, 1)
        );
        assert_eq!(count(&store), 3);
        assert_eq!(
            ingest(&mut store, &provider).unwrap().files_read,
            0,
            "nothing new"
        );
    }

    #[test]
    fn appends_are_read_incrementally_and_partial_lines_wait() {
        let (_dir, mut store, provider, file) = setup();
        let legacy = fixture("v1-legacy.jsonl");
        let mut lines = legacy.lines();
        let first_two = lines
            .by_ref()
            .take(2)
            .fold(String::new(), |acc, l| acc + l + "\n");
        let last = lines.next().unwrap();
        std::fs::write(&file, &first_two).unwrap();
        assert_eq!(ingest(&mut store, &provider).unwrap().new_records, 1);

        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        f.write_all(&last.as_bytes()[..20]).unwrap(); // half a line, no newline yet
        assert_eq!(ingest(&mut store, &provider).unwrap().new_records, 0);
        f.write_all(&last.as_bytes()[20..]).unwrap();
        f.write_all(b"\n").unwrap();
        assert_eq!(ingest(&mut store, &provider).unwrap().new_records, 1);
        assert_eq!(count(&store), 2);
    }

    #[test]
    fn truncated_or_replaced_files_are_reread_without_double_counting() {
        let (_dir, mut store, provider, file) = setup();
        std::fs::write(&file, fixture("v2-current.jsonl")).unwrap();
        ingest(&mut store, &provider).unwrap();
        std::fs::write(&file, fixture("v1-legacy.jsonl")).unwrap(); // shorter: truncated and rewritten
        let stats = ingest(&mut store, &provider).unwrap();
        assert_eq!(stats.new_records, 2);
        assert_eq!(count(&store), 5);
    }

    /// Performance floor (ignored by default; CI runs it in release). 100 MB takes ~0.1 s on a laptop.
    #[test]
    #[ignore = "performance: run with --release -- --ignored"]
    fn hundred_mb_ingest_stays_fast() {
        let (_dir, mut store, provider, file) = setup();
        let pad = "x".repeat(1500);
        let mut text = String::new();
        let mut n = 0;
        while text.len() < 100_000_000 {
            use std::fmt::Write as _;
            let _ = writeln!(
                text,
                r#"{{"type":"assistant","message":{{"id":"m{n}","model":"claude-opus-5-5","content":"{pad}","usage":{{"input_tokens":5,"output_tokens":100,"cache_read_input_tokens":20000}}}},"requestId":"r{n}","timestamp":"2026-12-01T10:00:00Z","cwd":"/w"}}"#
            );
            n += 1;
        }
        std::fs::write(&file, &text).unwrap();
        let start = std::time::Instant::now();
        let stats = ingest(&mut store, &provider).unwrap();
        let secs = start.elapsed().as_secs_f64();
        println!(
            "{} records from 100 MB in {secs:.2} s (budget 3 s)",
            stats.new_records
        );
        assert_eq!(stats.new_records, n);
        assert!(secs < 3.0, "100 MB took {secs:.2} s");
    }

    #[test]
    fn reset_then_ingest_gives_the_same_totals() {
        let (_dir, mut store, provider, file) = setup();
        std::fs::write(
            &file,
            fixture("v2-current.jsonl") + &fixture("v1-legacy.jsonl"),
        )
        .unwrap();
        ingest(&mut store, &provider).unwrap();
        let before: i64 = store
            .conn
            .query_row(
                "SELECT sum(input + output + cw5 + cw1h + cr) FROM usage",
                [],
                |r| r.get(0),
            )
            .unwrap();
        store.reset(provider.id()).unwrap();
        assert_eq!(count(&store), 0);
        ingest(&mut store, &provider).unwrap();
        let after: i64 = store
            .conn
            .query_row(
                "SELECT sum(input + output + cw5 + cw1h + cr) FROM usage",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(before, after);
    }
}
