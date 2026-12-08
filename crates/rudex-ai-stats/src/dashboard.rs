//! What the AI panel shows: totals for today / 7 / 30 days, a 30-day series, top projects and models, and the
//! current 5-hour usage window. All costs are estimates (see pricing.rs).

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use ts_rs::TS;

use crate::{LONG_CONTEXT, Pricing, Result, Store, Tokens};

/// Claude's usage limits reset in 5-hour windows that start with the first message after the previous one ended.
/// Not exposed locally: estimated like other tools do, with the start rounded down to the hour.
const WINDOW_MS: i64 = 5 * 3_600_000;
const HOUR_MS: i64 = 3_600_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Summary {
    pub tokens: Tokens,
    /// Estimated USD, over the models that have a price.
    pub cost: f64,
    #[ts(type = "number")]
    pub messages: u64,
    /// Some usage is from a model without a price, so `cost` is a lower bound.
    pub partial_cost: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Day {
    /// Local date, `YYYY-MM-DD`.
    pub date: String,
    pub summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Group {
    pub name: String,
    pub summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageWindow {
    #[ts(type = "number")]
    pub start_ms: i64,
    #[ts(type = "number")]
    pub end_ms: i64,
    pub summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Status {
    #[ts(type = "number")]
    pub records: u64,
    #[ts(type = "number")]
    pub files: u64,
    /// Lines that looked like usage but could not be read (log format changed?).
    #[ts(type = "number")]
    pub unrecognized: u64,
    #[ts(type = "number | null")]
    pub last_ingest_ms: Option<i64>,
    pub unpriced_models: Vec<String>,
    /// Problems in the user's pricing.toml (filled in by the app; built-in prices still apply).
    pub pricing_errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Dashboard {
    pub provider: String,
    pub today: Summary,
    pub last7: Summary,
    pub last30: Summary,
    /// Oldest first, one entry per day (empty days included).
    pub days: Vec<Day>,
    /// Last 30 days, most expensive first.
    pub projects: Vec<Group>,
    pub models: Vec<Group>,
    /// The 5-hour window in progress, if any.
    pub window: Option<UsageWindow>,
    pub active_model: Option<String>,
    pub status: Status,
}

/// Accumulates rows of (model, long-context?, tokens, count), pricing each as it goes.
#[derive(Default)]
struct Acc {
    summary: Summary,
}

impl Acc {
    fn add(
        &mut self,
        pricing: &Pricing,
        unpriced: &mut Vec<String>,
        model: &str,
        long: bool,
        tokens: &Tokens,
        n: u64,
    ) {
        self.summary.tokens.add(tokens);
        self.summary.messages += n;
        if let Some(c) = pricing.cost(model, tokens, long) {
            self.summary.cost += c;
        } else {
            self.summary.partial_cost = true;
            if !unpriced.iter().any(|m| m == model) {
                unpriced.push(model.to_owned());
            }
        }
    }
}

fn tokens(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Tokens> {
    let get = |i: usize| row.get::<_, i64>(first + i).map(i64::cast_unsigned);
    Ok(Tokens {
        input: get(0)?,
        output: get(1)?,
        cache_write_5m: get(2)?,
        cache_write_1h: get(3)?,
        cache_read: get(4)?,
    })
}

/// # Errors
/// On a database error.
#[allow(clippy::too_many_lines)] // one pass per query, in panel order; splitting would only add plumbing
pub fn dashboard(
    store: &Store,
    provider: &str,
    pricing: &Pricing,
    now_ms: i64,
) -> Result<Dashboard> {
    let conn = &store.conn;
    let mut unpriced = Vec::new();

    // Local calendar: today, and the first instants of the 7- and 30-day ranges (SQLite applies the OS time zone).
    let (today, day7, day30, cutoff30): (String, String, String, i64) = conn.query_row(
        "SELECT date(?1 / 1000, 'unixepoch', 'localtime'),
                date(?1 / 1000, 'unixepoch', 'localtime', '-6 days'),
                date(?1 / 1000, 'unixepoch', 'localtime', '-29 days'),
                CAST(strftime('%s', date(?1 / 1000, 'unixepoch', 'localtime', '-29 days'), 'utc') AS INTEGER) * 1000",
        [now_ms],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;

    let sums = "sum(input), sum(output), sum(cw5), sum(cw1h), sum(cr), count(*)";
    let long = format!("(input + cw5 + cw1h + cr) > {LONG_CONTEXT}");

    let mut by_day: BTreeMap<String, Acc> = BTreeMap::new();
    let mut by_model: BTreeMap<String, Acc> = BTreeMap::new();
    let (mut today_acc, mut acc7, mut acc30) = (Acc::default(), Acc::default(), Acc::default());
    let mut stmt = conn.prepare(&format!(
        "SELECT date(ts / 1000, 'unixepoch', 'localtime') AS d, model, {long}, {sums}
         FROM usage WHERE provider = ?1 AND ts >= ?2 GROUP BY d, model, 3"
    ))?;
    let rows = stmt.query_map(params![provider, cutoff30], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            tokens(r, 3)?,
            r.get::<_, i64>(8)?.cast_unsigned(),
        ))
    })?;
    for row in rows {
        let (date, model, is_long, t, n) = row?;
        let mut add = |acc: &mut Acc| acc.add(pricing, &mut unpriced, &model, is_long, &t, n);
        add(by_day.entry(date.clone()).or_default());
        add(by_model.entry(model.clone()).or_default());
        add(&mut acc30);
        if date >= day7 {
            add(&mut acc7);
        }
        if date == today {
            add(&mut today_acc);
        }
    }

    let mut by_project: BTreeMap<String, Acc> = BTreeMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT coalesce(project, ''), model, {long}, {sums} FROM usage WHERE provider = ?1 AND ts >= ?2 GROUP BY 1, 2, 3"
    ))?;
    let rows = stmt.query_map(params![provider, cutoff30], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            tokens(r, 3)?,
            r.get::<_, i64>(8)?.cast_unsigned(),
        ))
    })?;
    for row in rows {
        let (project, model, is_long, t, n) = row?;
        by_project
            .entry(project)
            .or_default()
            .add(pricing, &mut unpriced, &model, is_long, &t, n);
    }

    let window = current_window(store, provider, pricing, now_ms, &mut unpriced)?;
    let active_model: Option<String> = conn
        .query_row(
            "SELECT model FROM usage WHERE provider = ?1 ORDER BY ts DESC LIMIT 1",
            [provider],
            |r| r.get(0),
        )
        .optional()?;

    let (records, files, unrecognized, last_ingest_ms) = conn.query_row(
        "SELECT (SELECT count(*) FROM usage WHERE provider = ?1),
                (SELECT count(*) FROM cursors WHERE provider = ?1),
                (SELECT coalesce(sum(unrecognized), 0) FROM provider_stats WHERE provider = ?1),
                (SELECT max(last_ingest) FROM provider_stats WHERE provider = ?1)",
        [provider],
        |r| {
            Ok((
                r.get::<_, i64>(0)?.cast_unsigned(),
                r.get::<_, i64>(1)?.cast_unsigned(),
                r.get::<_, i64>(2)?.cast_unsigned(),
                r.get::<_, Option<i64>>(3)?,
            ))
        },
    )?;

    Ok(Dashboard {
        provider: provider.to_owned(),
        today: today_acc.summary,
        last7: acc7.summary,
        last30: acc30.summary,
        days: calendar(&day30, 30)
            .into_iter()
            .map(|date| {
                let summary = by_day.remove(&date).map(|a| a.summary).unwrap_or_default();
                Day { date, summary }
            })
            .collect(),
        projects: ranked(by_project, 8),
        models: ranked(by_model, 8),
        window,
        active_model,
        status: Status {
            records,
            files,
            unrecognized,
            last_ingest_ms,
            unpriced_models: unpriced,
            pricing_errors: Vec::new(),
        },
    })
}

fn ranked(groups: BTreeMap<String, Acc>, top: usize) -> Vec<Group> {
    let mut list: Vec<Group> = groups
        .into_iter()
        .map(|(name, a)| Group {
            name,
            summary: a.summary,
        })
        .collect();
    list.sort_by(|a, b| {
        b.summary
            .cost
            .total_cmp(&a.summary.cost)
            .then(b.summary.messages.cmp(&a.summary.messages))
    });
    list.truncate(top);
    list
}

/// `n` consecutive dates starting at `first` (`YYYY-MM-DD`).
fn calendar(first: &str, n: usize) -> Vec<String> {
    let parts: Vec<i32> = first.split('-').filter_map(|p| p.parse().ok()).collect();
    let Some(&[y, m, d]) = parts.get(..3) else {
        return Vec::new();
    };
    let Ok(month) = u8::try_from(m)
        .ok()
        .and_then(|m| time::Month::try_from(m).ok())
        .ok_or(())
    else {
        return Vec::new();
    };
    let Ok(mut date) = time::Date::from_calendar_date(y, month, u8::try_from(d).unwrap_or(1))
    else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            u8::from(date.month()),
            date.day()
        ));
        let Some(next) = date.next_day() else { break };
        date = next;
    }
    out
}

/// Replays the last 24 h of messages into 5-hour windows and returns the one still open at `now_ms`.
fn current_window(
    store: &Store,
    provider: &str,
    pricing: &Pricing,
    now_ms: i64,
    unpriced: &mut Vec<String>,
) -> Result<Option<UsageWindow>> {
    let mut stmt = store.conn.prepare(&format!(
        "SELECT ts, model, {LONG_CONTEXT} < (input + cw5 + cw1h + cr), input, output, cw5, cw1h, cr
         FROM usage WHERE provider = ?1 AND ts >= ?2 AND ts <= ?3 ORDER BY ts"
    ))?;
    let rows = stmt.query_map(params![provider, now_ms - 24 * HOUR_MS, now_ms], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            tokens(r, 3)?,
        ))
    })?;
    let mut window: Option<(i64, Acc)> = None;
    for row in rows {
        let (ts, model, is_long, t) = row?;
        if window
            .as_ref()
            .is_none_or(|(start, _)| ts >= start + WINDOW_MS)
        {
            window = Some((ts - ts.rem_euclid(HOUR_MS), Acc::default()));
        }
        if let Some((_, acc)) = window.as_mut() {
            acc.add(pricing, unpriced, &model, is_long, &t, 1);
        }
    }
    Ok(window
        .filter(|(start, _)| now_ms < start + WINDOW_MS)
        .map(|(start_ms, acc)| UsageWindow {
            start_ms,
            end_ms: start_ms + WINDOW_MS,
            summary: acc.summary,
        }))
}

/// Usage of one assistant session (e.g. the `claude` running in a pane).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionSummary {
    pub session_id: String,
    #[ts(type = "number")]
    pub started_ms: i64,
    pub summary: Summary,
    /// Model of the latest response.
    pub model: Option<String>,
}

/// The session started in `project` at or after `since_ms` (the earliest such one), with all its usage.
/// shortcut: two sessions started in the same directory at nearly the same time can be confused; telling them
/// apart needs the assistant's pid, which its logs do not record.
///
/// # Errors
/// On a database error.
pub fn session_summary(
    store: &Store,
    provider: &str,
    project: &str,
    since_ms: i64,
    pricing: &Pricing,
) -> Result<Option<SessionSummary>> {
    let conn = &store.conn;
    let found: Option<(String, i64)> = conn
        .query_row(
            "SELECT session, min(ts) AS first FROM usage
             WHERE provider = ?1 AND project = ?2 AND session IS NOT NULL
             GROUP BY session HAVING first >= ?3 ORDER BY first LIMIT 1",
            params![provider, project, since_ms],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((session_id, started_ms)) = found else {
        return Ok(None);
    };

    let mut acc = Acc::default();
    let mut unpriced = Vec::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT model, (input + cw5 + cw1h + cr) > {LONG_CONTEXT}, input, output, cw5, cw1h, cr
         FROM usage WHERE provider = ?1 AND session = ?2"
    ))?;
    let rows = stmt.query_map(params![provider, session_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, tokens(r, 2)?))
    })?;
    for row in rows {
        let (model, is_long, t) = row?;
        acc.add(pricing, &mut unpriced, &model, is_long, &t, 1);
    }
    let model = conn
        .query_row(
            "SELECT model FROM usage WHERE provider = ?1 AND session = ?2 ORDER BY ts DESC LIMIT 1",
            params![provider, session_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some(SessionSummary {
        session_id,
        started_ms,
        summary: acc.summary,
        model,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClaudeCode, UsageProvider, ingest};

    fn line(id: &str, ts_ms: i64, model: &str, cwd: &str, input: u64, output: u64) -> String {
        let ts =
            time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts_ms) * 1_000_000).unwrap();
        let ts = ts
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        format!(
            r#"{{"type":"assistant","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":{input},"output_tokens":{output}}}}},"requestId":"r{id}","timestamp":"{ts}","cwd":"{cwd}"}}"#
        )
    }

    fn store_with(lines: &[String]) -> (crate::ingest::tests::TempDir, Store, ClaudeCode) {
        let dir = crate::ingest::tests::TempDir::new("dash");
        std::fs::create_dir_all(dir.0.join("p")).unwrap();
        std::fs::write(dir.0.join("p/s.jsonl"), lines.join("\n") + "\n").unwrap();
        let mut store = Store::open(&dir.0.join("u.db")).unwrap();
        let provider = ClaudeCode::at(dir.0.join("p"));
        ingest(&mut store, &provider).unwrap();
        (dir, store, provider)
    }

    const NOW: i64 = 1_796_486_400_000; // 2026-12-05T16:00:00Z

    /// A response in assistant session `session`.
    fn in_session(id: &str, ts_ms: i64, cwd: &str, session: &str, model: &str) -> String {
        line(id, ts_ms, model, cwd, 1_000_000, 0)
            .replace(r#""cwd":"#, &format!(r#""sessionId":"{session}","cwd":"#))
    }

    #[test]
    fn session_summary_picks_the_session_started_after_the_command() {
        let (_d, store, provider) = store_with(&[
            in_session("old", NOW - 3 * HOUR_MS, "/w", "s-old", "claude-opus-5-5"), // before the pane's command
            in_session(
                "a1",
                NOW - HOUR_MS + 1_000,
                "/w",
                "s-mine",
                "claude-opus-5-5",
            ),
            in_session("a2", NOW - 30 * 60_000, "/w", "s-mine", "claude-sonnet-5-5"), // $4 + $2
            in_session("b1", NOW - 20 * 60_000, "/w", "s-later", "claude-opus-5-5"), // started later: another pane
            in_session(
                "x1",
                NOW - HOUR_MS + 2_000,
                "/elsewhere",
                "s-other",
                "claude-opus-5-5",
            ),
        ]);
        let pricing = Pricing::builtin();
        let s = session_summary(&store, provider.id(), "/w", NOW - HOUR_MS, &pricing)
            .unwrap()
            .unwrap();
        assert_eq!(s.session_id, "s-mine");
        assert_eq!(s.summary.messages, 2);
        assert!((s.summary.cost - 6.0).abs() < 1e-9);
        assert_eq!(s.model.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(s.started_ms, NOW - HOUR_MS + 1_000);
    }

    #[test]
    fn session_summary_none_without_a_later_session_or_in_another_dir() {
        let (_d, store, provider) = store_with(&[in_session(
            "o",
            NOW - 3 * HOUR_MS,
            "/w",
            "s-old",
            "claude-opus-5-5",
        )]);
        let pricing = Pricing::builtin();
        assert!(
            session_summary(&store, provider.id(), "/w", NOW - HOUR_MS, &pricing)
                .unwrap()
                .is_none()
        );
        assert!(
            session_summary(&store, provider.id(), "/nope", 0, &pricing)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn ranges_series_groups_and_costs() {
        let day = 24 * HOUR_MS;
        let (_d, store, provider) = store_with(&[
            line("a", NOW - HOUR_MS, "claude-opus-5-5", "/w/a", 1_000_000, 0), // $4
            line(
                "b",
                NOW - 3 * day,
                "claude-sonnet-5-5",
                "/w/b",
                1_000_000,
                0,
            ), // $2
            line(
                "c",
                NOW - 20 * day,
                "claude-sonnet-5-5",
                "/w/b",
                1_000_000,
                0,
            ), // $2
            line("d", NOW - 40 * day, "claude-opus-5-5", "/w/a", 1_000_000, 0), // out of range
            line("e", NOW - 2 * HOUR_MS, "mystery-model", "/w/a", 5, 5),
        ]);
        let d = dashboard(&store, provider.id(), &Pricing::builtin(), NOW).unwrap();
        assert_eq!(d.days.len(), 30);
        assert_eq!(
            d.days.last().unwrap().summary.messages + d.days[d.days.len() - 2].summary.messages,
            2,
            "a and e are within the last day or two"
        );
        assert!((d.last30.cost - 8.0).abs() < 1e-9 && d.last30.partial_cost);
        assert!((d.last7.cost - 6.0).abs() < 1e-9);
        assert_eq!(d.last30.messages, 4);
        let projects: Vec<(&str, f64)> = d
            .projects
            .iter()
            .map(|g| (g.name.as_str(), g.summary.cost))
            .collect();
        assert_eq!(projects.len(), 2);
        assert!(
            projects.iter().all(|(_, c)| (c - 4.0).abs() < 1e-9),
            "{projects:?}"
        ); // /w/a: $4 + unpriced, /w/b: $2 + $2
        assert_eq!(d.models[0].name, "claude-sonnet-5-5");
        assert_eq!(d.status.unpriced_models, vec!["mystery-model".to_owned()]);
        assert_eq!((d.status.records, d.status.files), (5, 1));
        assert_eq!(d.active_model.as_deref(), Some("claude-opus-5-5"));
    }

    #[test]
    fn five_hour_window_chains_and_rounds_to_the_hour() {
        let (_d, store, provider) = store_with(&[
            line(
                "w1",
                NOW - 9 * HOUR_MS + 600_000,
                "claude-opus-5-5",
                "/w",
                1,
                1,
            ), // window 07:00–12:00
            line(
                "w2",
                NOW - 5 * HOUR_MS + 600_000,
                "claude-opus-5-5",
                "/w",
                1,
                1,
            ), // 11:10 still in it
            line(
                "w3",
                NOW - 3 * HOUR_MS + 1_200_000,
                "claude-opus-5-5",
                "/w",
                1,
                1,
            ), // 13:20 → window 13:00–18:00
            line("w4", NOW - 60_000, "claude-opus-5-5", "/w", 1, 1),
        ]);
        let w = dashboard(&store, provider.id(), &Pricing::builtin(), NOW)
            .unwrap()
            .window
            .unwrap();
        assert_eq!(w.start_ms, NOW - 3 * HOUR_MS);
        assert_eq!(w.end_ms, NOW + 2 * HOUR_MS);
        assert_eq!(w.summary.messages, 2);
    }

    #[test]
    fn no_window_after_five_quiet_hours() {
        let (_d, store, provider) =
            store_with(&[line("x", NOW - 6 * HOUR_MS, "claude-opus-5-5", "/w", 1, 1)]);
        assert!(
            dashboard(&store, provider.id(), &Pricing::builtin(), NOW)
                .unwrap()
                .window
                .is_none()
        );
    }

    #[test]
    fn calendar_crosses_month_ends() {
        assert_eq!(
            calendar("2026-02-27", 3),
            ["2026-02-27", "2026-02-28", "2026-03-01"]
        );
    }
}
