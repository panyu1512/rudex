# Rudex — 02. Arquitectura

> Estado: **propuesta, pendiente de validación**. Basada en [01-requirements.md](01-requirements.md) y en estas decisiones ya tomadas: bloques como decoraciones, solo local, Claude Code en el MVP y un único dev.

## 1. Principios

1. **Rust es la fuente de verdad** de todo lo que tiene estado de sistema: procesos, PTY, metadatos de bloques, configuración y datos de IA. El webview es una capa de presentación **sin acceso al sistema de ficheros ni a la red**.
2. **Crates de dominio sin Tauri**: todo se puede testear con `cargo test` en headless. `src-tauri` solo cablea y traduce.
3. **Un único flujo ordenado por sesión**: la salida del PTY y los eventos de bloque viajan por el mismo canal binario, en orden, y así los marcadores caen en la línea exacta.
4. **La ruta caliente no toca React**: los bytes del PTY van directos a la instancia imperativa de xterm.js, sin pasar por el estado de React.
5. **Hacer menos**: un dev, side project. Se usan componentes maduros (xterm.js, portable-pty, vte, rusqlite) y solo se construye lo que diferencia al producto (bloques y panel de IA).

## 2. Diagrama de componentes

```mermaid
flowchart LR
  subgraph OS["Sistema"]
    SH["Shell zsh/bash/fish<br/>+ scripts de integración"]
    AIF["~/.claude/projects/**/*.jsonl"]
    CFG["~/.config/rudex/config.toml<br/>themes/*.toml"]
  end

  subgraph CORE["Rust core (crates de dominio)"]
    PTY["rudex-pty<br/>PtyBackend · spawn · resize<br/>shell integration env"]
    TERM["rudex-term<br/>OscScanner (vte)<br/>framing de salida"]
    BLK["rudex-blocks<br/>BlockTracker (FSM OSC 133)"]
    SES["rudex-session<br/>SessionManager · Coalescer"]
    AI["rudex-ai-stats<br/>UsageProvider trait<br/>Ingestor · SQLite · Pricing"]
    CONF["rudex-config<br/>schema · themes · keymap<br/>hot-reload"]
  end

  subgraph APP["src-tauri (rudex-app)"]
    CMD["#[tauri::command] handlers"]
    CH["ipc::Channel por sesión<br/>(frames binarios)"]
    EVT["Eventos globales"]
    CAP["capabilities/ (allowlist)"]
  end

  subgraph FE["React 19 + TS (webview)"]
    BR["ipc/ bridge tipado<br/>(bindings generados)"]
    XR["TerminalRegistry<br/>xterm.js + WebGL addon"]
    BD["BlockDecorations<br/>markers · gutter · fold"]
    ST["Zustand stores<br/>tabs · paneTree · ui · ai"]
    AIP["AI Stats Panel (lazy)"]
  end

  SH <-->|bytes| PTY
  PTY --> TERM --> BLK
  TERM --> SES
  BLK --> SES
  PTY --- SES
  AIF -->|notify + offset| AI
  CFG -->|notify| CONF

  SES --> CH
  CMD --> SES
  CMD --> AI
  CMD --> CONF
  AI --> EVT
  CONF --> EVT
  CMD -.bindings TS (specta).-> BR

  CH -->|ArrayBuffer| BR
  EVT --> BR
  BR --> XR
  BR --> BD
  BR --> ST
  ST --> AIP
  XR -->|onData / onResize| BR
  BR -->|invoke| CMD
```

### Ruta caliente (salida)

```
Hilo lector PTY (std::thread, read bloqueante, buffer 64 KiB)
  └─ OscScanner::feed(&bytes) ──► [Output(bytes) | Mark(TermEvent) …]  (orden preservado)
        └─ BlockTracker::on_event ──► BlockEvent (id, estado, metadatos)
  └─ Coalescer (bounded mpsc): ocioso → envía en el acto; salida continua → agrupa 4 ms (≤ 256 KiB)
        └─ Channel<Response(raw)>.send(frame_batch)  ──►  webview
              └─ decodeFrames(ArrayBuffer) ─► term.write(bytes) | term.write('', () => addMarker(evt))
```

- `term.write('', cb)` asegura que el marcador se cree **después** de que xterm haya parseado los bytes anteriores, así que la posición es exacta sin volver a parsear OSC en el frontend.
- Control de flujo por acks: xterm confirma (`session_ack`) los bytes ya parseados y Rust no envía más con > 1 MiB sin confirmar; el lector se bloquea y el PTY frena al programa. Sin esto, Ctrl+C con salida masiva tardaba 3 s (F0).

### Ruta caliente (entrada)
`xterm.onData` → `invoke('session_write', { id, data })` → `PtyWriter::write_all`. Es un comando Tauri por pulsación (< 1 ms de overhead medido en v2). Si el benchmark no cumple RNF-02, el plan B es un `Channel` de entrada persistente.

### Arranque (RNF-01: ventana < 250 ms, prompt < 400 ms)
1. `setup()` de Tauri: se carga la config (síncrono, < 5 ms) y se **pre-lanza la sesión 0** antes de que el webview termine de cargar. Su salida se guarda en un buffer.
2. La ventana se crea con `backgroundColor` = fondo del tema, así que no hay flash blanco.
3. El frontend llama a `app_bootstrap()` → `session_attach(0, channel)` y recibe lo que había en el buffer.
4. El panel de IA y el ingestor se cargan en diferido: el ingestor arranca 500 ms después del primer frame.

## 3. Workspace de Cargo

| Crate | Tipo | Responsabilidad | Dependencias clave | No depende de |
|-------|------|-----------------|--------------------|---------------|
| `rudex-pty` | lib | Trait `PtyBackend` y su implementación con `portable-pty`. Spawn de shell login, resize y señales, `PtyReader`/`PtyWriter`, espera y exit del hijo. Módulo `shell_integration`: detecta el shell, escribe los scripts embebidos (`include_str!`) en el data dir y construye el env (`ZDOTDIR`, `--rcfile`, `XDG_DATA_DIRS`). Proceso en primer plano (`tcgetpgrp`) para el título. | portable-pty, rustix | tauri, tokio |
| `rudex-term` | lib | `OscScanner`: parser `vte` que **solo** interpreta OSC 133 (A/B/C/D;exit), OSC 7 (cwd), OSC 0/2 (título), BEL y la entrada y salida de alt-screen (CSI ?1049). Parte el stream en `Frame::{Output, Mark}` sin copiar más de lo necesario. Codec de frames binarios (`encode`/`decode`, compartido con los tests). | vte | tauri, tokio |
| `rudex-blocks` | lib | `BlockTracker`: máquina de estados (Prompt → Input → Running → Finished/Abandoned). `BlockStore` acotado (ring buffer, N bloques por sesión). Captura el comando (texto entre B y C desde la propiedad `cmdline` de OSC 133, o desde el input si no viene), los tiempos, el cwd y el exit code. Puro: no hace I/O. | — | tauri, tokio, pty |
| `rudex-session` | lib | `Session` = PTY + scanner + tracker + coalescer. `SessionManager` (crear, attach, write, resize, close, pre-spawn). Hilos y canales. Expone un trait `FrameSink` para no depender de Tauri. | tokio, crossbeam-channel, rudex-pty/term/blocks | tauri |
| `rudex-ai-stats` | lib | Trait `UsageProvider`, `ClaudeCodeProvider`, `Ingestor` (discover → cursor por fichero → parse incremental → upsert), `UsageStore` (SQLite), `PricingTable` (TOML embebido + override), consultas de agregados, `WindowEstimator` (ventanas de 5 h) y watcher con debounce. | rusqlite (bundled), notify, serde_json, time | tauri, red |
| `rudex-config` | lib | Schema `Config` (serde + defaults + validación con mensajes legibles), `Theme` (paleta ANSI + tokens de UI), `Keymap` (parseo de acordes y detección de conflictos), rutas XDG y macOS y hot-reload. | serde, toml, notify, directories | tauri |
| `src-tauri` (`rudex-app`) | bin | Plugins mínimos, comandos, canales, eventos, menú, capabilities y `State<AppState>`. Comandos en `session.rs` y `config.rs`. **Sin lógica de dominio.** | tauri 2, todos los anteriores | — |

Grafo de dependencias, acíclico: `pty, term, blocks, config, ai-stats` → `session (pty+term+blocks)` → `app`. Sin crate `ipc` ni `xtask`: los DTOs de payload viven en el crate que los define (p. ej. `rudex-config`) con `#[derive(TS)]`, y las tareas auxiliares son tests o pasos de CI.

## 4. Contratos IPC

### 4.1 Commands (request/response, `invoke`)

| Command | Entrada | Salida | Notas |
|---------|---------|--------|-------|
| `app_bootstrap` | — | `BootstrapInfo { version, platform, config: ConfigDto, theme: ThemeDto, keymap: KeymapDto, prespawned: Option<SessionId> }` | Una única llamada al arrancar. |
| `session_create` | `CreateSessionOpts { cwd?, shell?, cols, rows }`, `output: Channel` | `SessionInfo` | |
| `session_attach` | `id`, `output: Channel` | `SessionInfo` | Para la sesión pre-lanzada; vuelca su buffer. |
| `session_write` | `id`, `data: String` | `()` | Input del teclado y paste (bracketed lo gestiona xterm). |
| `session_resize` | `id`, `cols`, `rows`, `cell_px?` | `()` | Con debounce en el frontend (~16 ms). |
| `session_close` | `id` | `()` | SIGHUP → espera → SIGKILL. |
| `session_info` | `id` | `SessionInfo` | cwd, título, pid y estado de la integración. |
| `blocks_list` | `id`, `after?: BlockId`, `limit` | `Vec<BlockDto>` | Rehidratar tras recargar el webview. |
| `block_rerun` | `id`, `block` | `()` | Escribe el comando en el PTY. |
| `config_get` | — | `ConfigDto` | |
| `config_reveal` | — | `()` | Abre el fichero en el editor del sistema desde Rust (`open`/`xdg-open`). |
| `ai_providers` | — | `Vec<ProviderStatus>` | id, enabled, roots, ficheros, último ingest y errores. |
| `ai_summary` | `UsageQuery { range, provider?, project?, model? }` | `UsageSummary` | Totales de tokens y coste estimado. |
| `ai_timeseries` | `UsageQuery`, `bucket: Day \| Hour` | `Vec<UsageBucket>` | |
| `ai_breakdown` | `UsageQuery`, `by: Project \| Model \| Provider` | `Vec<UsageGroup>` | |
| `ai_window` | `provider` | `WindowEstimate { start, end, tokens, cost, messages, active_model }` | Etiquetado como estimación. |
| `ai_reindex` | `provider?` | `()` | Reconstruye desde cero (borra los cursores). |

Todos devuelven `Result<T, IpcError { code, message }>`, con un `code` enumerado y estable.

### 4.2 Canal por sesión (`tauri::ipc::Channel<tauri::ipc::Response>`, binario)

Formato de frame (little endian), concatenados en un lote:

```
[u8 tag][u32 len][len bytes payload]
tag 0x01 OUTPUT   payload = bytes crudos del PTY
tag 0x02 EVENT    payload = JSON de SessionEvent (poco frecuente)
```

```ts
type SessionEvent =
  | { type: "blockStarted";  block: BlockDto }        // OSC 133;C
  | { type: "blockFinished"; id: BlockId; exitCode: number | null; finishedAt: string }
  | { type: "promptStarted"; id: BlockId }            // OSC 133;A
  | { type: "cwdChanged";    cwd: string }
  | { type: "titleChanged";  title: string }
  | { type: "altScreen";     active: boolean }
  | { type: "bell" }
  | { type: "integration";   detected: boolean }
  | { type: "exited";        code: number | null };
```

Se usa un único canal para que el orden entre salida y eventos sea total. JSON solo en eventos raros, nunca en la salida.

### 4.3 Eventos globales (`emit`)

| Evento | Payload | Origen |
|--------|---------|--------|
| `config://changed` | `{ config, theme, keymap, errors[] }` | watcher de rudex-config |
| `ai://updated` | `{ provider, newRecords, lastTimestamp }` | Ingestor (con debounce de 1 s) |
| `ai://error` | `{ provider, message }` | Ingestor |

### 4.4 Generación de tipos
`ts-rs` genera `src/ipc/bindings/*.ts` (tipos de payload) al ejecutar `cargo test`; los wrappers de comandos están escritos a mano en `src/ipc/commands.ts` (ADR-0004). En CI, un paso tras los tests falla si `src/ipc/bindings` tiene cambios sin commitear. El codec de frames tiene una implementación espejo en TS, cubierta por tests de golden files que se comparten con Rust.

## 5. Modelo de datos

```rust
// rudex-session
pub struct SessionId(u32);
pub struct Session {
    id: SessionId,
    shell: ShellKind,              // Zsh | Bash | Fish | Other(String)
    pid: u32,
    size: TermSize,                // cols, rows, cell_px
    cwd: Option<PathBuf>,          // OSC 7
    title: String,
    integration: IntegrationState, // Unknown | Active | Absent (RF-05)
    state: SessionState,           // Running | Exited { code: Option<i32> }
    created_at: OffsetDateTime,
}

// rudex-blocks
pub struct BlockId(u64);           // monotónico por sesión
pub struct Block {
    id: BlockId,
    command: Option<String>,
    cwd: Option<PathBuf>,
    prompt_at: OffsetDateTime,
    started_at: Option<OffsetDateTime>,
    finished_at: Option<OffsetDateTime>,
    exit_code: Option<i32>,
    state: BlockState,             // Prompt | Input | Running | Finished | Abandoned
    used_alt_screen: bool,         // vim, claude… → el bloque no se puede colapsar a texto
}
// Duración = derivada (finished_at - started_at); no se almacena.
// La salida NO vive en Rust: el texto lo extrae el frontend del buffer de xterm entre markers.
```

```ts
// Frontend (layout y UI: su dueño es el frontend; las sesiones, Rust)
interface Tab { id: TabId; titleOverride?: string; root: PaneNode; activePane: PaneId }
type PaneNode =
  | { kind: "leaf";  id: PaneId; sessionId: SessionId }
  | { kind: "split"; id: PaneId; dir: "row" | "col"; ratio: number; a: PaneNode; b: PaneNode };
// MVP: cada Tab tiene un único leaf. Los splits solo añaden UI; el modelo no cambia.
interface BlockView { blockId: BlockId; startMarker: IMarker; endMarker?: IMarker; collapsed: boolean }
```

```rust
// rudex-ai-stats
pub struct ProviderId(&'static str);    // "claude-code", "codex", …
pub struct UsageRecord {
    provider: ProviderId,
    dedup_key: String,                   // claude: message.id + requestId
    timestamp: OffsetDateTime,           // UTC
    session_id: Option<String>,
    project: Option<PathBuf>,            // cwd normalizado
    model: Option<String>,
    tokens: TokenUsage,
    reported_cost_usd: Option<f64>,      // si el proveedor lo da (opencode)
    source: SourceRef,                   // fichero + offset (trazabilidad)
}
pub struct TokenUsage { input: u64, output: u64, cache_write: u64, cache_read: u64, reasoning: Option<u64> }
// El coste se calcula en la consulta con PricingTable, así que un cambio de precios re-tarifica el histórico.
```

### Trait de proveedor

```rust
pub trait UsageProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn display_name(&self) -> &str;
    /// Raíces a vigilar (ya resueltas con el home del usuario y el override de config).
    fn roots(&self, env: &ProviderEnv) -> Vec<PathBuf>;
    /// Ficheros fuente actuales bajo las raíces.
    fn discover(&self, env: &ProviderEnv) -> Result<Vec<SourceFile>, ProviderError>;
    /// Parseo incremental desde `from`; devuelve el nuevo cursor. Tolerante: las líneas
    /// desconocidas se cuentan en `stats.skipped`, nunca hacen fallar el fichero.
    fn ingest(&self, file: &SourceFile, from: Cursor, sink: &mut dyn RecordSink)
        -> Result<IngestOutcome, ProviderError>;
    /// Política de ventana de uso, si aplica (Claude: 5 h desde el primer mensaje del bloque).
    fn window_policy(&self) -> Option<WindowPolicy> { None }
}
pub struct Cursor { offset: u64, inode: u64, len_at_read: u64 } // detecta truncado y rotación
```

Es síncrono a propósito: es I/O local y se ejecuta en `spawn_blocking`. Registrar un proveedor nuevo es una línea en el `ProviderRegistry`.

### Esquema SQLite (`<data_dir>/rudex/usage.db`)

```
usage_records(id PK, provider, dedup_key, ts, session_id, project, model,
              input, output, cache_write, cache_read, reasoning, reported_cost,
              source_path, source_offset, UNIQUE(provider, dedup_key))
ingest_cursors(provider, path, inode, offset, len, updated_at, PK(provider, path))
schema_version(v)
INDEX(ts), INDEX(provider, ts), INDEX(project, ts)
```

Modo WAL. Migraciones con `rusqlite_migration`. La BD es una **caché reconstruible**: borrarla solo cuesta un reindex.

## 6. Seguridad

- **Capabilities** (`src-tauri/capabilities/main.json`): solo `core:default` reducido (window y event) y los permisos autogenerados de **nuestros** comandos. No se incluyen `plugin-fs`, `plugin-shell`, `plugin-http` ni `plugin-opener` en el webview.
- **CSP**: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src ipc: http://ipc.localhost; font-src 'self'`.
- **Sin red**: ninguna dependencia con cliente HTTP en el grafo de la app (`cargo deny` con bans: `reqwest`, `hyper`, `ureq`). En CI, un paso del workflow de Linux lanza la app headless bajo `strace -e trace=connect` (Linux) y falla si hay algún `connect` que no sea AF_UNIX.
- **Escapes**: OSC 52 solo de escritura, con confirmación configurable; OSC 8 solo con esquemas `http(s)`/`file`, abiertos desde Rust tras validar; títulos saneados (control chars y longitud).
- **Rutas IA**: solo se leen las raíces declaradas por cada proveedor (canonicalizadas y sin seguir symlinks fuera de la raíz).

## 7. Estrategia de tests

| Nivel | Qué | Dónde |
|-------|-----|-------|
| Unit | FSM de bloques (tabla de transiciones), scanner OSC (fragmentado arbitrario: property tests con `proptest`), codec de frames, parseo de config y keymap, parser JSONL de Claude, precios y ventanas | cada crate |
| Golden | Fixtures JSONL reales anonimizados por versión de Claude Code; frames binarios compartidos Rust↔TS | `fixtures/` |
| Integración | PTY real: spawn de `bash --norc` y zsh con la integración, comandos y asserts sobre los `BlockEvent`; ingest sobre un directorio temporal con append incremental | `crates/*/tests/` |
| Frontend | Vitest: decodeFrames, stores, BlockDecorations con xterm headless | `src/**/*.test.ts` |
| E2E (v1) | WebDriver de Tauri (Linux) para el smoke test | `e2e/` |
| Bench | `criterion` del scanner y el coalescer; harness de throughput (`cat` de 100 MB) y de latencia | `benches/` (`cargo bench`) |

## 8. ADRs

| # | Decisión | Fichero |
|---|----------|---------|
| 0001 | Renderizado: xterm.js (WebGL) en el webview | [adr/0001-rendering.md](adr/0001-rendering.md) |
| 0002 | Parser VT: xterm.js completo + `vte` en Rust solo para OSC | [adr/0002-vt-parser.md](adr/0002-vt-parser.md) |
| 0003 | PTY: `portable-pty` detrás de un trait | [adr/0003-pty.md](adr/0003-pty.md) |
| 0004 | IPC: canal binario ordenado por sesión + commands tipados con specta | [adr/0004-ipc.md](adr/0004-ipc.md) |
| 0005 | Estado del frontend: Zustand + registro imperativo de terminales | [adr/0005-frontend-state.md](adr/0005-frontend-state.md) |
| 0006 | Almacenamiento: SQLite (caché) + TOML (config) | [adr/0006-storage.md](adr/0006-storage.md) |
| 0007 | Shell integration: scripts embebidos e inyección por env | [adr/0007-shell-integration.md](adr/0007-shell-integration.md) |

## 9. Desviaciones aplicadas al implementar
| Fase | Desviación | Motivo |
|------|------------|--------|
| F1 | `rudex-pty` sin trait `PtyBackend`: funciones sobre portable-pty | Hay un solo backend; el trait llega si aparece un segundo. |
| F1 | `rudex-term` sin codec de frames todavía | En F1 solo viajan bytes de salida; el framing llega en F3 con los eventos de bloque. |
| F1 | Sin tauri-specta: wrappers TS a mano en `src/ipc/commands.ts` | tauri-specta no tipa el canal binario y en F1 solo hay 5 comandos con argumentos primitivos. Entra en F2 con los DTOs de config. |
| F1 | Shell que termina → la app se cierra | Ventana única; en F2 se cerrará la pestaña. |
| F2 | ts-rs en lugar de tauri-specta (solo tipos de payload) | tauri-specta sigue en RC y no tipa el canal binario (ADR-0004). |
| F2 | Título de pestaña: OSC 0/2 o el nombre del shell | El proceso en primer plano necesita `libproc` (`unsafe`) en macOS; se aplaza. |
| F2 | Shell que termina → se cierra su pestaña; la última cierra la app | Comportamiento estándar de los terminales con pestañas. |

## 10. Fuera de alcance (explícito)
Bloques tipo tarjeta y editor de input propio · Windows/ConPTY · proveedores remotos o APIs · sync entre máquinas · bloques sobre ssh (sin integración remota se degrada a RF-05) · renderer nativo (wgpu) · updater dentro de la app (por la regla de "sin red") · restaurar el scrollback.
