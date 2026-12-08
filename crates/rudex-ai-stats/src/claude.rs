//! Claude Code: `~/.claude/projects/<project>/<session>.jsonl`. Assistant lines carry `message.usage`; the same
//! response is logged several times (streaming, subagents), so `message.id` + `requestId` identify it.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::{Line, Tokens, UsageProvider, UsageRecord};

#[derive(Debug)]
pub struct ClaudeCode {
    root: PathBuf,
}

impl ClaudeCode {
    /// Reads `<home>/.claude/projects`.
    #[must_use]
    pub fn new(home: &Path) -> Self {
        Self::at(home.join(".claude/projects"))
    }

    #[must_use]
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(rename = "type")]
    kind: Option<String>,
    message: Option<Message>,
    request_id: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    session_id: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    /// Newer versions split cache writes by TTL (priced differently).
    cache_creation: Option<CacheCreation>,
}

#[derive(Deserialize)]
struct CacheCreation {
    #[serde(default)]
    ephemeral_5m_input_tokens: u64,
    #[serde(default)]
    ephemeral_1h_input_tokens: u64,
}

impl UsageProvider for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn roots(&self) -> Vec<PathBuf> {
        vec![self.root.clone()]
    }

    fn wants(&self, path: &Path) -> bool {
        path.extension().is_some_and(|e| e == "jsonl")
    }

    fn parse_line(&self, line: &str) -> Line {
        if !line.contains("\"usage\"") {
            return Line::Skip; // cheap pre-filter: most lines are user turns and metadata
        }
        let Ok(entry) = serde_json::from_str::<Entry>(line) else {
            return Line::Unrecognized;
        };
        if entry.kind.as_deref() != Some("assistant") {
            return Line::Skip;
        }
        let Some(message) = entry.message else {
            return Line::Unrecognized;
        };
        let Some(usage) = message.usage else {
            return Line::Skip;
        };
        let model = message.model.unwrap_or_default();
        if model == "<synthetic>" {
            return Line::Skip; // locally generated, never billed
        }
        let (Some(id), Some(ts)) = (message.id, entry.timestamp) else {
            return Line::Unrecognized;
        };
        let Ok(ts) = OffsetDateTime::parse(&ts, &Rfc3339) else {
            return Line::Unrecognized;
        };
        let (five_min, one_hour) = match usage.cache_creation {
            Some(c) if c.ephemeral_5m_input_tokens + c.ephemeral_1h_input_tokens > 0 => {
                (c.ephemeral_5m_input_tokens, c.ephemeral_1h_input_tokens)
            }
            _ => (usage.cache_creation_input_tokens, 0), // older logs: no TTL split, 5 min is the default
        };
        #[allow(clippy::cast_possible_truncation)]
        // milliseconds since 1970 fit an i64 for 292 million years
        let ts_ms = (ts.unix_timestamp_nanos() / 1_000_000) as i64;
        Line::Record(UsageRecord {
            dedup_key: format!("{id}:{}", entry.request_id.unwrap_or_default()),
            ts_ms,
            session: entry.session_id,
            project: entry.cwd,
            model,
            tokens: Tokens {
                input: usage.input_tokens,
                output: usage.output_tokens,
                cache_write_5m: five_min,
                cache_write_1h: one_hour,
                cache_read: usage.cache_read_input_tokens,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_fixture(name: &str) -> Vec<Line> {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("fixtures/claude-code")
                .join(name),
        )
        .unwrap();
        let p = ClaudeCode::at(PathBuf::new());
        text.lines().map(|l| p.parse_line(l)).collect()
    }

    fn records(lines: &[Line]) -> Vec<&UsageRecord> {
        lines
            .iter()
            .filter_map(|l| {
                if let Line::Record(r) = l {
                    Some(r)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn current_format() {
        let lines = parse_fixture("v2-current.jsonl");
        let recs = records(&lines);
        // 3 assistant lines with usage (one repeated by streaming) + 1 subagent; the synthetic one is skipped.
        assert_eq!(recs.len(), 4);
        assert_eq!(
            lines.iter().filter(|l| **l == Line::Unrecognized).count(),
            1
        );
        let first = recs[0];
        assert_eq!(first.dedup_key, "msg_a1:req_a1");
        assert_eq!(first.model, "claude-opus-5-5");
        assert_eq!(first.project.as_deref(), Some("/home/user/project-a"));
        assert_eq!(
            first.tokens,
            Tokens {
                input: 2,
                output: 181,
                cache_write_5m: 0,
                cache_write_1h: 19_663,
                cache_read: 19_746
            }
        );
        assert_eq!(first.ts_ms, 1_796_486_400_000); // 2026-12-05T16:00:00Z
        assert_eq!(
            recs[0].dedup_key, recs[1].dedup_key,
            "streaming repeats keep the same key"
        );
    }

    #[test]
    fn legacy_format_without_ttl_split() {
        let recs_owned = parse_fixture("v1-legacy.jsonl");
        let recs = records(&recs_owned);
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].tokens.cache_write_5m, 1_000);
        assert_eq!(recs[0].tokens.cache_write_1h, 0);
        assert_eq!(recs[0].model, "claude-sonnet-4-6");
    }
}
