//! Estimated cost. Prices are a local, versioned table (pricing.toml) the user can override; nothing is fetched.
//! Costs are computed when queried, so a price change re-prices the whole history.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::Tokens;

const BUILTIN: &str = include_str!("../pricing.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    models: BTreeMap<String, Price>,
}

/// USD per million tokens.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Price {
    input: f64,
    output: f64,
    cache_read: Option<f64>,
    cache_write_5m: Option<f64>,
    cache_write_1h: Option<f64>,
    long_context: Option<LongContext>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LongContext {
    input: f64,
    output: f64,
}

#[derive(Debug, Clone)]
pub struct Pricing {
    models: BTreeMap<String, Price>,
}

impl Pricing {
    /// # Panics
    /// Never in practice: the embedded table is parsed by a test.
    #[must_use]
    pub fn builtin() -> Self {
        let file: File = toml::from_str(BUILTIN).expect("embedded pricing.toml parses");
        Self {
            models: file.models,
        }
    }

    /// The built-in table with `path` (if it exists) laid over it, model by model. Problems come back as messages;
    /// the built-in prices still apply.
    #[must_use]
    pub fn with_overrides(path: &Path) -> (Self, Vec<String>) {
        let mut pricing = Self::builtin();
        let Ok(text) = std::fs::read_to_string(path) else {
            return (pricing, Vec::new());
        };
        match toml::from_str::<File>(&text) {
            Ok(file) => {
                pricing.models.extend(file.models);
                (pricing, Vec::new())
            }
            Err(e) => (
                pricing,
                vec![format!("{}: {}", path.display(), e.message())],
            ),
        }
    }

    /// Exact id, else the id without a date suffix (`-20250101`), else the longest known prefix.
    fn lookup(&self, model: &str) -> Option<&Price> {
        if let Some(p) = self.models.get(model) {
            return Some(p);
        }
        let undated = model
            .rsplit_once('-')
            .filter(|(_, d)| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()));
        if let Some(p) = undated.and_then(|(base, _)| self.models.get(base)) {
            return Some(p);
        }
        self.models
            .iter()
            .filter(|(k, _)| model.starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, p)| p)
    }

    /// `None` for a model without a price.
    #[must_use]
    pub fn cost(&self, model: &str, t: &Tokens, long_context: bool) -> Option<f64> {
        let p = self.lookup(model)?;
        let (input, output) = match (&p.long_context, long_context) {
            (Some(l), true) => (l.input, l.output),
            _ => (p.input, p.output),
        };
        #[allow(clippy::cast_precision_loss)] // token counts are far below 2^52
        let dollars = |rate: f64, n: u64| rate * n as f64 / 1_000_000.0;
        Some(
            dollars(input, t.input)
                + dollars(output, t.output)
                + dollars(p.cache_read.unwrap_or(input * 0.1), t.cache_read)
                + dollars(p.cache_write_5m.unwrap_or(input * 1.25), t.cache_write_5m)
                + dollars(p.cache_write_1h.unwrap_or(input * 2.0), t.cache_write_1h),
        )
    }

    #[must_use]
    pub fn knows(&self, model: &str) -> bool {
        self.lookup(model).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn builtin_parses_and_prices_every_token_kind() {
        let p = Pricing::builtin();
        let t = Tokens {
            input: 1_000_000,
            output: 1_000_000,
            cache_write_5m: 1_000_000,
            cache_write_1h: 1_000_000,
            cache_read: 1_000_000,
        };
        // Opus 5.5: 4 + 20 + 0.20 (listed) + 5 (1.25×) + 8 (2×)
        assert!(close(p.cost("claude-opus-5-5", &t, false).unwrap(), 37.2));
    }

    #[test]
    fn long_context_rates_apply_only_where_listed() {
        let p = Pricing::builtin();
        let t = Tokens {
            input: 1_000_000,
            output: 1_000_000,
            ..Tokens::default()
        };
        assert!(close(p.cost("claude-haiku-5-5", &t, false).unwrap(), 0.6));
        assert!(close(p.cost("claude-haiku-5-5", &t, true).unwrap(), 3.0));
        assert!(close(p.cost("claude-opus-5-5", &t, true).unwrap(), 24.0));
    }

    #[test]
    fn dated_and_suffixed_ids_resolve_and_unknown_is_none() {
        let p = Pricing::builtin();
        assert!(p.knows("claude-haiku-4-5-20251001"));
        assert!(p.knows("claude-opus-4-8[1m]"));
        assert!(!p.knows("gpt-9"));
        assert_eq!(p.cost("gpt-9", &Tokens::default(), false), None);
    }

    #[test]
    fn user_file_overrides_per_model_and_reports_errors() {
        let dir = std::env::temp_dir().join(format!("rudex-pricing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pricing.toml");
        std::fs::write(
            &file,
            "[models.\"claude-opus-5-5\"]\ninput = 1.0\noutput = 2.0\n",
        )
        .unwrap();
        let (p, errors) = Pricing::with_overrides(&file);
        assert_eq!(errors, Vec::<String>::new());
        let t = Tokens {
            input: 1_000_000,
            ..Tokens::default()
        };
        assert!(close(p.cost("claude-opus-5-5", &t, false).unwrap(), 1.0));
        assert!(
            p.knows("claude-sonnet-5-5"),
            "other models keep built-in prices"
        );
        std::fs::write(&file, "[models.x]\ninput = \"cheap\"\n").unwrap();
        let (_, errors) = Pricing::with_overrides(&file);
        assert_eq!(errors.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
