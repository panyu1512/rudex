# ADR-0006 — Storage

- **Status:** Accepted (F2, F4)

## Decision
- **Config, themes, keymap, pricing overrides**: TOML in `~/.config/rudex/` (also on macOS, a terminal convention; `XDG_CONFIG_HOME` is honored). The app never writes there except to create the initial commented template.
- **AI data**: **SQLite** (`rusqlite` with `bundled`, WAL) in the platform data dir (`~/Library/Application Support/rudex`, `$XDG_DATA_HOME/rudex` or `~/.local/share/rudex`). It is a **derived, rebuildable cache**: the source JSONL files remain the truth. Versioned with `PRAGMA user_version` (a schema change drops and rebuilds it).
- **Shell integration scripts**: written to the same data dir (`shell-integration/`).
- **App state** (window size, tabs; restore in v1): not stored yet.

## Rejected alternatives
| Alternative | Reason |
|-------------|--------|
| Memory only, re-parsing at startup | With GBs of JSONL it breaks the startup and CPU budget. |
| `redb` / `sled` (key-value) | Aggregations by day, project and model would have to be written by hand. SQL gives them for free. |
| DuckDB | Great for analytics, but adds ~20–30 MB to the binary and compiles slowly. The volume (≤ millions of rows) does not justify it. |
| JSON/Parquet on disk | No efficient incremental upserts with deduplication. |

## Consequences
- (+) Aggregate queries in milliseconds (~3 ms on real data, ~0.5 s on 275K synthetic records). Inspectable with `sqlite3`.
- (−) Adds ~1 MB to the binary and a C build step (acceptable).
