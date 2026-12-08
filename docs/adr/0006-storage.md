# ADR-0006 — Almacenamiento

- **Estado:** Propuesto

## Decisión
- **Config, temas y keymap**: TOML en `~/.config/rudex/` (también en macOS, por convención de terminales; respeta `XDG_CONFIG_HOME`). La app nunca escribe ahí salvo para crear la plantilla inicial.
- **Datos de IA**: **SQLite** (`rusqlite` con `bundled`, WAL) en el data dir de la plataforma (`~/Library/Application Support/rudex`, `$XDG_DATA_HOME/rudex`). Es una **caché derivada y reconstruible**: los JSONL de origen siguen siendo la verdad.
- **Estado de la app** (tamaño de ventana, pestañas; restauración en v1): `state.json` en el data dir.

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| Solo memoria, re-parseando al arrancar | Con GB de JSONL se rompe el presupuesto de arranque y de CPU. |
| `redb` / `sled` (KV) | Las agregaciones por día, proyecto y modelo habría que implementarlas a mano. SQL las da gratis. |
| DuckDB | Excelente para analítica, pero añade ~20–30 MB al binario y compila despacio. El volumen (≤ millones de filas) no lo justifica. |
| JSON/Parquet en disco | No permite upserts incrementales con deduplicación de forma eficiente. |

## Consecuencias
- (+) Consultas de agregados en ms. Migraciones simples. Se puede inspeccionar con `sqlite3`.
- (−) Añade ~1 MB al binario y una compilación C (aceptable).
