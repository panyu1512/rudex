# ADR-0001 — Renderizado del terminal

- **Estado:** Propuesto
- **Contexto:** Hace falta un render con latencia mínima, scroll fluido con salidas grandes y soporte para bloques como decoraciones. El stack es Tauri v2 + React. Lo mantiene un solo dev.

## Decisión
**xterm.js 6.x** en el webview, con `@xterm/addon-webgl` y fallback automático al renderer DOM si se pierde el contexto WebGL (algo frecuente en WebKitGTK). xterm 6 ya no tiene `addon-canvas`, y xterm espera 3 s a que se restaure el contexto antes de pasar a DOM. Validado en F0: [bench/f0.md](../bench/f0.md). Addons: `fit`, `search`, `web-links`, `unicode11`, `serialize` (v1) y `ligatures` (opcional). Los bloques se pintan con la API `registerMarker` + `registerDecoration` (gutter, fondo y colapso visual) y con overlays React posicionados a partir de los markers.

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| `alacritty_terminal` en Rust + renderer WebGL propio en el frontend que recibe diffs de celdas | Control total, pero obliga a escribir y mantener un renderer (glyph atlas, ligaduras, selección, IME, accesibilidad). Serializar el grid añade latencia. Inasumible para un dev. |
| Renderer nativo con `wgpu` (sin webview) | Mejor rendimiento teórico, pero rompe el stack fijado (React) y duplica la UI (panel de IA, pestañas). |
| Ventana nativa con el terminal + webview solo para paneles | La composición entre ventanas nativa y web en macOS y Linux es frágil (foco, z-order, DPI). |
| DOM renderer puro | Demasiado lento con floods. Solo se usa como último fallback. |

## Consecuencias
- (+) Emulación madura, IME, selección y accesibilidad resueltas. Ecosistema de addons.
- (−) Rendimiento ligado al webview, sobre todo WebKitGTK en Linux (riesgo R3). Hace falta un spike con benchmark en la fase 0.
- (−) El texto de salida vive en el buffer de xterm: copiar la salida de un bloque = leer el buffer entre markers. Si el scrollback lo descarta, el bloque queda como "truncado".
