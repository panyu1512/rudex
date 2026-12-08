# Rudex — 03. Roadmap (MVP → v1)

## Contexto
Los entregables 1 (requisitos) y 2 (arquitectura + ADRs) ya están en `docs/` y en `origin/main`. El usuario ha pedido "seguir con la siguiente fase", y lo interpreto como que valida la arquitectura. Este plan es el **Entregable 3**. Siguiente: Entregable 4 (estructura y stubs, sin lógica).

Supuestos de estimación: un único dev, side project. Las estimaciones son **relativas** en tallas: S = 1, M = 2, L = 4, XL = 8 puntos. No hay fechas. Cada fase termina en algo usable y etiquetado (`v0.N`).

---

## Vista general

| Fase | Hito | Talla | Pts | Entregable usable | Depende de |
|------|------|-------|-----|-------------------|------------|
| F0 | Spike de rendimiento (go/no-go del ADR-0001) | M | 2 | Benchmark con cifras reales en macOS y en Linux | — |
| F1 | Terminal mínimo (`v0.1`) | L | 4 | Una ventana con un shell real que se usa a diario | F0 |
| F2 | Pestañas + config, temas y atajos (`v0.2`) | M | 2 | Multi-pestaña configurable por TOML | F1 |
| F3 | Bloques de comandos (`v0.3`) | XL | 8 | Bloques navegables, copiables y colapsables en zsh, bash y fish | F1 |
| F4 | Panel de IA: Claude Code (`v0.4` = **MVP**) | L | 4 | Tokens, coste, ventana de 5 h e histórico | F1 (F2 para la config) |
| F5 | Endurecimiento y distribución (`v0.5`) | L | 4 | Binarios firmados, CI con presupuestos de rendimiento y sin red | F1–F4 |
| F6 | v1: más proveedores y calidad de vida (`v1.0`) | XL | 8 | Codex, Gemini, opencode, correlación pestaña↔IA, splits y restauración | F5 |

Total ≈ 32 pts. Hasta el MVP (F0–F4): 20 pts. Ruta crítica: F0 → F1 → F3. F2 y F4 se pueden intercalar en paralelo con F3 si F3 se atasca.

---

## F0 — Spike de rendimiento · M
**Objetivo:** validar xterm.js + WebGL dentro de Tauri (sobre todo con WebKitGTK) antes de construir nada encima. El código es desechable y vive en `spikes/`, fuera del workspace.

Alcance: una ventana de Tauri, `portable-pty` con eco al canal binario y xterm.js con WebGL.

Criterios de aceptación (go/no-go):
- Arranque (RNF-01): ventana visible en < 250 ms y prompt usable en < 400 ms en macOS (Apple Silicon). En Linux (Ubuntu 24.04 en Wayland) se mide y se fija el objetivo con los datos reales.
- Latencia tecla→píxel p95 < 16 ms en ambas plataformas.
- `cat` de un fichero de 100 MB: la UI sigue respondiendo (se puede hacer Ctrl+C en < 200 ms) y no hay crash.
- Si se pierde el contexto WebGL, el fallback al renderer DOM funciona.
- **No-go** → se reabre el ADR-0001 (la alternativa es un renderer propio con `alacritty_terminal`) antes de pasar a F1.

## F1 — Terminal mínimo (`v0.1`) · L
Crates: `rudex-pty`, `rudex-session` y `src-tauri` (`rudex-term` y tauri-specta se aplazan; ver el §9 de la arquitectura). Frontend: `TerminalRegistry` y una sola vista.

Criterios de aceptación:
- Abre el shell de login del usuario (`$SHELL`) con `TERM=xterm-256color` y `COLORTERM=truecolor`.
- `vim`, `htop`, `less` y `claude` funcionan bien: alt-screen, ratón, colores y resize.
- Copiar y pegar (bracketed paste), URLs clicables y zoom de fuente.
- Al cerrar la ventana el hijo recibe SIGHUP y no quedan procesos zombi (test de integración).
- Sesión pre-lanzada (*prespawn*): se mantienen las cifras de arranque de F0.
- CI en macOS y Linux en verde: `fmt`, `clippy -D warnings`, `cargo test`, `tsc --noEmit`, `eslint`, `vitest` (la comprobación de bindings llega con tauri-specta en F2).

## F2 — Pestañas + configuración (`v0.2`) · M
Crate: `rudex-config`. Frontend: `tabsStore` con el modelo `PaneNode`, aunque la UI solo muestre leaves.

Criterios de aceptación:
- Crear, cerrar, reordenar y renombrar pestañas. El título se toma de OSC 0/2 o, si no llega, del nombre del shell (el proceso en primer plano se aplaza: requiere `libproc` en macOS).
- `~/.config/rudex/config.toml` se crea con la plantilla comentada si no existe. Un error de validación muestra fichero:línea:mensaje y la app no cae.
- Hot-reload de tema, fuente y keymap sin reiniciar.
- Los atajos por defecto usan ⌘ en macOS y Ctrl+Shift en Linux, y los conflictos se detectan y se avisan.
- Dos temas incluidos (claro y oscuro).

## F3 — Bloques de comandos (`v0.3`) · XL
Shell integration en `rudex-pty`; bloques en el frontend (`src/terminal/blocks.ts` + decoraciones), tras la revisión del ADR-0002.

Criterios de aceptación:
- La integración se inyecta sola en zsh, bash y fish y no modifica los dotfiles. Hay opt-out con `shell.integration = false`.
- Cada comando genera un bloque con comando, cwd, exit code y duración. El estado se ve en el gutter (ok, error o en curso).
- Navegar entre bloques (anterior/siguiente), copiar el comando, la salida o ambos, colapsar y expandir, y re-ejecutar.
- Los bloques con alt-screen (vim, claude) se marcan y no se colapsan a texto.
- Un shell sin integración (`ssh`, `sh`) funciona como terminal clásico sin errores (RF-05).
- Matriz de integración en CI: zsh pelado, oh-my-zsh + p10k, starship, bash y fish.
- Tests de la FSM con `@xterm/headless` (el parser real de xterm, que ya resuelve la fragmentación; la proptest del escáner deja de aplicar).
- Límites conocidos: plegar tapa la salida pero mantiene su espacio; bash < 4.4 (el de macOS) queda en modo clásico.
- **Riesgo:** es la fase más incierta (R6). Se trocea en F3a (zsh + FSM + gutter) y F3b (bash, fish, copiar, colapsar y re-ejecutar).

## F4 — Panel de IA: Claude Code (`v0.4`, MVP) · L
Crate: `rudex-ai-stats` (trait, `ClaudeCodeProvider`, SQLite, pricing y ventanas). Frontend: panel lazy y `aiStore`.

Criterios de aceptación:
- La ingesta inicial de 1 GB de JSONL tarda < 30 s en segundo plano y no bloquea la UI. Las siguientes son incrementales y tardan < 1 s tras cada append.
- No hay duplicados aunque se re-ingiera (`UNIQUE(provider, dedup_key)`). El truncado y la rotación del fichero se detectan.
- El panel muestra:
  - tokens de entrada, salida, escritura en caché y lectura en caché;
  - el coste **estimado**;
  - el modelo activo;
  - la ventana de 5 h actual (estimada);
  - el histórico por día y el desglose por proyecto y por modelo.
- Las líneas que no se reconocen se cuentan y se muestran en `ai_providers`, pero no hacen fallar la ingesta.
- Golden tests con fixtures anonimizados de al menos dos versiones de Claude Code.
- `ai_reindex` reconstruye la BD desde cero y da los mismos totales.

Medido en F4: 1 GB sintético en 1,1 s (ingesta inicial), 0,2 ms sin cambios; con los logs reales, el recuento coincide con una referencia independiente (0 líneas no reconocidas). Precios: tabla local versionada (`crates/rudex-ai-stats/pricing.toml`, fuente: precios de la API a 2026-11-03) con override en `~/.config/rudex/pricing.toml`; las escrituras en caché usan los multiplicadores estándar (×1,25 a 5 min, ×2 a 1 h). La ventana de 5 h es una estimación (empieza en la hora redonda del primer mensaje tras cerrarse la anterior).

**MVP = F0–F4.**

## F5 — Endurecimiento y distribución (`v0.5`) · L
Criterios de aceptación:
- Búsqueda en el scrollback.
- OSC 52 solo de escritura y con confirmación. OSC 8 solo con esquemas permitidos. Los títulos se sanean.
- `cargo deny` prohíbe los clientes HTTP. El paso de CI en Linux con `strace -e connect` no registra ninguna conexión que no sea AF_UNIX.
- Presupuestos de rendimiento en CI con `criterion` (scanner y coalescer): una regresión de más del 10 % falla el job.
- Release en GitHub Actions:
  - macOS: `.dmg` firmado y notarizado (hardened runtime, sin App Sandbox).
  - Linux: AppImage, .deb y .rpm.
  - Homebrew cask.
- README con instalación, configuración y la sección de privacidad ("nada sale del equipo").

Implementado en F5:
- **Seguridad:** los enlaces OSC 8 pasan por la validación `http(s)` de Rust; los títulos se sanean (caracteres de control y bidi, máx. 80); OSC 52 no se soporta.
- **Búsqueda** en el scrollback (⌘F / Ctrl+Shift+F).
- **CI:**
  - límite de tamaño del bundle;
  - suelos de rendimiento en Rust;
  - smoke de la app real en macOS y Linux;
  - `strace` sin conexiones de red.
- **Release:** workflow con tag `v*` que deja un borrador de release.
- **Documentación:** README y licencias.

Quedan fuera la notarización y Homebrew, por falta de cuenta de Apple (ver el §9 de la arquitectura).

## F6 — v1 (`v1.0`) · XL
Cada punto es independiente y se puede publicar como `v0.6`, `v0.7`… según se vaya terminando:
- Proveedores **Codex CLI**, **Gemini CLI** y **opencode** (S–M cada uno): implementar el trait, sus fixtures y activarlos o desactivarlos por config.
- **Correlación pestaña↔sesión IA** (RF-10): el proceso en primer plano y el cwd se asocian a la sesión, y el panel muestra métricas en vivo de esa pestaña.
- **Splits**: UI sobre el `PaneNode` que ya existe, con atajos y resize.
- **Restauración** del layout de pestañas y del cwd de cada una (sin scrollback).
- Accesibilidad: soporte del screen reader de xterm.js y navegación de bloques por teclado auditada.

Criterio de v1: todos los RF del documento 01 se cumplen (salvo los marcados como fuera de alcance) y todos los RNF se miden en CI o en el benchmark de release.

---

## Fuera del roadmap
Bloques tipo tarjeta, Windows, proveedores remotos, updater dentro de la app, ssh con bloques y restaurar el scrollback (todo ello ya decidido en los docs 01 y 02).

## Verificación
Revisión del documento: comprobar que las fases cubren todos los RF y RNF de `docs/01-requirements.md` y que las dependencias encajan con el workspace de `docs/02-architecture.md`.
