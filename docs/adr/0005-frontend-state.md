# ADR-0005 — Gestión de estado en el frontend

- **Estado:** Propuesto

## Decisión
- **Zustand** (con selectores y `subscribeWithSelector`) para el estado de UI: `tabsStore` (tabs, paneTree, activo), `sessionsStore` (info y metadatos de bloque por sesión), `uiStore` (panel de IA, paleta de comandos), `configStore` y `aiStore`.
- **`TerminalRegistry`**: un módulo imperativo fuera de React (`Map<SessionId, { term: Terminal, decoder, blocks }>`). Los componentes montan y desmontan el elemento DOM, pero la instancia de xterm sobrevive a los re-renders y a los cambios de pestaña. **Los bytes no pasan nunca por React.**
- Los datos del panel de IA se piden con un hook propio (`useIpcQuery`) que se invalida con el evento `ai://updated`. No hace falta TanStack Query para unas 5 consultas.

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| Redux Toolkit | Boilerplate y middleware innecesarios para este tamaño. |
| Context + useReducer | Re-renders en cascada con actualizaciones frecuentes (título, cwd, bloques). |
| Jotai | Válido, pero el modelo árbol (paneTree) encaja mejor en un store con acciones explícitas. |
| TanStack Query | Pensado para caché HTTP. Aquí la invalidación es por evento local; sería una dependencia de más. |

## Consecuencias
- (+) Bundle pequeño (zustand pesa ~1 KB) y re-renders mínimos.
- (−) Hay que disciplinar el ciclo de vida de las instancias xterm (dispose al cerrar la sesión). Se cubre con un test.
