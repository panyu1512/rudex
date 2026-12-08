# ADR-0002 — Parser VT

- **Estado:** Propuesto
- **Contexto:** Con xterm.js renderizando (ADR-0001), la emulación completa ocurre en el frontend. Pero Rust necesita detectar OSC 133/7/0/2 para ser el dueño de los metadatos de bloque y enviarlos en orden.

## Decisión
- Emulación completa: **solo xterm.js**.
- En Rust, **`vte`** (el parser de Alacritty) con un `Perform` mínimo que ignora todo menos `osc_dispatch`, BEL y CSI `?1049/?47/?1047 h/l` (alt-screen). Corta el stream en `Frame::Output` / `Frame::Mark` y reenvía **todos** los bytes sin tocar (xterm ignora los OSC 133 que no conoce).

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| `alacritty_terminal` completo en Rust (grid espejo) | Duplica la memoria del scrollback y la CPU de parseo. Solo aportaría la extracción de texto en Rust, que no se necesita en el MVP. Se reconsidera si llegan bloques en tarjeta o persistencia de scrollback. |
| Parsear OSC 133 solo en el frontend (`registerOscHandler`) | Más simple, pero los metadatos (exit code, tiempos) no sobrevivirían a una recarga del webview, Rust no podría testearlos en headless y la correlación de IA (RF-10) necesita el estado en Rust. |
| Parser propio con regex sobre bytes | No maneja secuencias partidas entre lecturas ni los terminadores ST/BEL. `vte` ya lo resuelve. |

## Consecuencias
- (+) Coste muy bajo (la máquina de estados de `vte` sin acciones). Testeable con fuzzing y proptest (bytes fragmentados de forma arbitraria).
- (−) Dos parsers ven el stream; hay que garantizar que coinciden en los límites de OSC. Se mitiga porque Rust no transforma los bytes: solo los observa.
