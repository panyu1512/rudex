# Rudex — 01. Análisis de requisitos (validado)

## Contexto
Repo `rudex` vacío (greenfield): solo `.agents/skills` (rust-skills, software-architecture, typescript-advanced-types) y `skills-lock.json`. No hay código que reutilizar. Este documento es el **Entregable 1**; los entregables 2–4 (arquitectura, roadmap, estructura/stubs) se producirán **solo tras tu validación**, uno a uno. No se escribirá código de implementación.

---

## 1. Requisitos funcionales (refinados)

| ID | Requisito | Detalle / criterio verificable |
|----|-----------|-------------------------------|
| RF-01 | PTY nativo | Spawn de shell login (zsh/bash/fish) con `TERM=xterm-256color`, `COLORTERM=truecolor`; resize (SIGWINCH), señales, cierre limpio y recolección del proceso hijo. |
| RF-02 | Emulación VT/ANSI completa | SGR 256/truecolor, alt-screen (vim, htop, **Claude Code/Codex son TUIs**), bracketed paste, mouse reporting (SGR 1006), OSC 8 hyperlinks, OSC 52 clipboard (con permiso), Unicode/emoji/grafemas anchos, ligaduras opcionales. |
| RF-03 | Shell integration | Scripts inyectados automáticamente (zsh vía `ZDOTDIR`, bash vía `--rcfile`, fish vía `XDG_DATA_DIRS`/`vendor_conf.d`) que emiten OSC 133 A/B/C/D y OSC 7 (cwd). Debe convivir con starship, powerlevel10k, oh-my-zsh. |
| RF-04 | Bloques de comandos | Bloque = prompt + comando + salida + metadatos (exit code, inicio/fin, duración, cwd, shell). Operaciones: navegar (prev/next), seleccionar, copiar comando / salida / ambos, colapsar/expandir, re-ejecutar. Estado visual (ok/error/en curso). |
| RF-05 | Degradación sin integración | Si el shell no emite OSC 133 (ssh remoto, `sudo -s`, shell desconocido) → modo terminal clásico sin bloques, sin romper nada. |
| RF-06 | Pestañas | Crear/cerrar/reordenar/renombrar; título dinámico (OSC 0/2 o proceso en primer plano). Modelo interno preparado para **árbol de paneles** (split) aunque la UI del MVP solo exponga pestañas. |
| RF-07 | Panel IA: métricas | Tokens input/output/cache-write/cache-read, coste estimado, modelo activo, nº de sesiones/mensajes; agregación por día, proyecto, modelo y proveedor. |
| RF-08 | Panel IA: ventana de uso | Estimación de consumo en la ventana de límite (p. ej. bloques de 5 h de Claude) y "sesión actual". Marcado explícitamente como **estimación**. |
| RF-09 | Proveedores pluggables | Trait Rust por proveedor (descubrimiento de fuentes, parseo incremental, normalización a `UsageRecord`). Activables/desactivables por config. |
| RF-10 | Correlación pestaña ↔ sesión IA | (Deseable) detectar que en una pestaña corre `claude`/`codex`/… (árbol de procesos + cwd) y mostrar métricas en vivo de esa sesión. |
| RF-11 | Configuración TOML | `~/.config/rudex/config.toml` con validación, valores por defecto, hot-reload, errores legibles. |
| RF-12 | Temas | Paletas (16 ANSI + fg/bg/cursor/selection) + tokens de UI; temas en ficheros TOML importables. |
| RF-13 | Atajos | Keymap declarativo, conflictos detectados, defaults por plataforma (⌘ en macOS, Ctrl+Shift en Linux). |
| RF-14 | Básicos de terminal | Búsqueda en scrollback, selección/copia, URLs clicables, zoom de fuente, scrollback configurable. |

## 2. Requisitos no funcionales

| ID | Requisito | Métrica objetivo / cómo se mide |
|----|-----------|--------------------------------|
| RNF-01 | Arranque | Ventana visible con el fondo del tema en < 250 ms; prompt usable en < 400 ms en macOS con Apple Silicon (medido en frío). Linux: se fija tras la medición de F0. |
| RNF-02 | Latencia de input | Tecla→píxel p95 < 16 ms (1 frame a 60 Hz); objetivo stretch < 8 ms. Medido con `typometer`-like harness. |
| RNF-03 | Throughput | `cat` de 100 MB / `yes` durante 10 s sin congelar la UI; UI a ≥ 55 fps durante flood; memoria acotada por scrollback. |
| RNF-04 | Scroll | Scroll suave con 100k+ líneas de scrollback y miles de bloques (virtualización). |
| RNF-05 | Modularidad | Workspace Cargo; crates de dominio **sin dependencia de Tauri**, testeables con `cargo test` headless. |
| RNF-06 | Seguridad | Capabilities Tauri en allowlist mínima (sin `fs`, `shell`, `http` plugins expuestos al webview); CSP estricta; IPC tipado; lectura de datos IA solo en Rust, solo local, sin telemetría. |
| RNF-07 | Privacidad | Cero tráfico de red saliente por defecto (verificable en CI con test de sandbox/`nettop`/strace). |
| RNF-08 | Calidad | `clippy -D warnings` (pedantic selectivo), `rustfmt`, `eslint` + `tsc --noEmit` strict, tests unit + integración (PTY real en CI), CI matrix macOS (arm64) + Linux (x86_64). |
| RNF-09 | Portabilidad | macOS ≥ 13, Linux con WebKitGTK 4.1 (X11 y Wayland). |
| RNF-10 | Observabilidad interna | `tracing` con niveles; log local rotado; nada remoto. |

## 3. Supuestos

1. Un único dev, side project; las estimaciones serán relativas (puntos/T-shirt).
2. Uso local mono-usuario; no hay sincronización entre máquinas.
3. Los formatos de log de los CLIs de IA **no son contratos públicos** y cambiarán; se aceptan parsers versionados y tolerantes.
4. Fuentes de datos IA candidatas (a validar en el entregable 2):
   - **Claude Code**: `~/.claude/projects/<cwd-slug>/<session>.jsonl` → `message.usage` (`input_tokens`, `output_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`), `message.model`, `timestamp`, `cwd`, `sessionId`. Deduplicar por `message.id`/`requestId`.
   - **Codex CLI**: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` → eventos `token_count` (acumulados; hay que diferenciar), modelo en `turn_context`.
   - **Gemini CLI**: `~/.gemini/tmp/<project-hash>/` (chats/logs) y telemetría local opcional a fichero; cobertura de tokens parcial.
   - **opencode**: `~/.local/share/opencode/storage/` (JSON por mensaje con `tokens` y `cost`).
   - Precios: tabla local versionada (TOML embebido + override de usuario), nunca descargada automáticamente.
5. El "uso de la ventana de límite" no está expuesto localmente → se **estima** a partir de los registros.
6. Distribución inicial: binarios firmados macOS (.dmg) y Linux (AppImage/.deb); auto-update fuera del MVP.

## 4. Riesgos

| # | Riesgo | Prob. | Impacto | Mitigación |
|---|--------|-------|---------|-----------|
| R1 | **Bloques vs. renderizado**: un emulador clásico es una única rejilla; los bloques estilo "tarjeta" requieren segmentar el grid por OSC 133, y chocan con alt-screen, reflow y salidas que reescriben líneas previas. | Alta | Alto | Decisión central del ADR de render (xterm.js + decorations/markers vs. `alacritty_terminal` en Rust con grid por bloque). Spike técnico previo al MVP. |
| R2 | **Throughput IPC Tauri**: eventos JSON saturan con floods. | Alta | Alto | `tauri::ipc::Channel` con payload binario, coalescing por frame (~8–16 ms), back-pressure en el lector PTY. |
| R3 | **WebKitGTK en Linux**: WebGL/Canvas más lento, bugs de compositing (Wayland/NVIDIA), arranque más lento → RNF-01/02 en riesgo. | Alta | Alto | Benchmark temprano; fallback renderer Canvas/DOM; documentar `WEBKIT_DISABLE_DMABUF_RENDERER`. |
| R4 | Arranque RNF-01 con webview + bundle React. | Media | Medio | Ventana pre-pintada con color de tema, spawn del PTY en paralelo a la carga del webview, bundle mínimo con code-splitting (panel IA lazy). |
| R5 | Formatos de logs IA cambian sin aviso. | Alta | Medio | Parsers tolerantes (`serde` con campos opcionales), tests con fixtures por versión, métrica de "líneas no reconocidas". |
| R6 | Shell integration rompe configuraciones del usuario (p10k instant prompt, starship, plugins). | Media | Medio | Inyección no invasiva y encadenada al rc original; opt-out; matriz de tests con prompts populares. |
| R7 | Coste estimado incorrecto (precios cambian, tiers, caché, batch). | Alta | Bajo | Etiquetar "estimado", tabla de precios versionada y editable. |
| R8 | Ficheros IA grandes (GB de JSONL). | Media | Medio | Ingesta incremental por offset + índice SQLite; watcher con debounce. |
| R9 | Firma/notarización macOS y sandbox limitan acceso a `~/.claude` etc. | Media | Medio | Distribuir fuera de App Store (sin App Sandbox), con hardened runtime. |
| R10 | Seguridad de secuencias de escape (OSC 52, hyperlinks, títulos maliciosos). | Media | Medio | OSC 52 lectura deshabilitada, escritura con confirmación; sanitizar títulos/URLs. |

## 5. Decisiones ya tomadas (respuestas recibidas)
- **Bloques**: terminal clásico + bloques como decoraciones OSC 133 sobre el scrollback (gutter, colapsar, copiar). Las tarjetas estilo Warp quedan fuera del alcance → R1 baja a impacto medio.
- **Red**: solo local, **absoluto**. Ningún proveedor remoto; ventana de límite y coste siempre estimados. RNF-07 pasa a ser un test de CI obligatorio.
- **IA en el MVP**: solo **Claude Code**. Codex, Gemini y opencode pasan a v1, pero el trait se diseña desde el inicio para ellos.
- **Equipo**: 1 dev, side project → roadmap en hitos pequeños y entregables, con estimación en T-shirt sizes y spikes acotados.

## 6. Preguntas abiertas → resueltas (criterio: lo estándar en terminales actuales)

| # | Pregunta | Decisión | Por qué |
|---|----------|----------|---------|
| 1 | Linux de referencia | Ubuntu 24.04 LTS y Fedora estable, **Wayland primero** (GNOME/KDE) y X11 soportado. WebKitGTK 4.1 como único webview. Paquetes: AppImage, .deb y .rpm (los que genera el bundler de Tauri). | Es lo que soporta Tauri v2 de serie y lo que usan Ghostty o WezTerm. |
| 2 | Licencia | **MIT OR Apache-2.0** (dual). | Es la convención del ecosistema Rust y es compatible con xterm.js (MIT), vte y portable-pty. |
| 3 | Restaurar sesiones en v1 | Solo el **layout de pestañas y el cwd** de cada pestaña. El scrollback no. | Es lo que hacen Ghostty y WezTerm. Restaurar el contenido obligaría a serializar buffers y guardar en disco salidas que pueden ser sensibles. |
| 4 | ssh con bloques | **Fuera de alcance.** En remoto se degrada a terminal clásico (RF-05). | Hace falta instalar la integración en el host remoto. Kitty y Ghostty lo ofrecen como extra posterior. |
| 5 | Auto-update | **Sin updater en la app.** Distribución por GitHub Releases, Homebrew cask y los paquetes .deb/.rpm; las actualizaciones las gestiona el gestor de paquetes. | La regla "nada sale del equipo" es absoluta, y un updater hace peticiones de red. |
| — | Salida de bloque en Rust | Se queda en el buffer de xterm. Si el scrollback la descarta, el bloque se marca como "truncado". | Es el estándar de las implementaciones con decoraciones (VS Code, iTerm2). Evita duplicar memoria. |
| — | tauri-specta (RC) | Se usa. Plan B: `ts-rs` con wrappers escritos a mano. | Es el generador de bindings de facto para Tauri v2. |
| — | Riesgo WebKitGTK | La **Fase 0** del roadmap es una prueba técnica corta con benchmark de rendimiento y latencia. | Es el mayor riesgo técnico. |

---

## Siguientes pasos (tras tu validación)
- **Entregable 2 – Arquitectura**: diagrama de componentes, workspace Cargo (`rudex-pty`, `rudex-term`, `rudex-blocks`, `rudex-ai-stats`, `rudex-config`, `rudex-session`, `src-tauri`), contratos IPC (commands/events/channels), modelo de datos (Session, Tab, PaneTree, Block, UsageRecord) y ADRs (render, parser VT, estado frontend, almacenamiento). → parar y pedir validación.
- **Entregable 3 – Roadmap** MVP → v1 con hitos, criterios de aceptación y estimación relativa. → parar.
- **Entregable 4 – Estructura**: árbol, `Cargo.toml` workspace, `package.json`, tsconfig, vite, `tauri.conf.json`, capabilities y stubs vacíos. Solo entonces se crearán ficheros en el repo.

## Verificación
Este entregable se valida por revisión: confirmar requisitos, supuestos y responder a las preguntas abiertas. Las respuestas se incorporan antes de iniciar el Entregable 2.
