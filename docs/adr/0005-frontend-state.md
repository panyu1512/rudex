# ADR-0005 — Frontend state management

- **Status:** Accepted (F2)

## Decision
- **Zustand** for UI state: `useTabs` (tabs with their `PaneNode` tree, active tab, rename), `useConfig` (the resolved config), `useAi` (AI usage dashboard and the details overlay) and `useSearch` (scrollback search box). Selectors must return stable references — a fresh `[]` per call makes Zustand re-render forever (a bug found in F2).
- **Terminal registry**: an imperative module outside React (`Map<SessionId, Entry>` with the xterm instance, its block tracker and addons). React only decides which terminal is visible; instances survive re-renders and tab switches. **Bytes never go through React.**
- The AI panel data is fetched with a plain command call and refreshed on the `ai-updated` event. No TanStack Query for a single query.

## Rejected alternatives
| Alternative | Reason |
|-------------|--------|
| Redux Toolkit | Unneeded boilerplate and middleware at this size. |
| Context + useReducer | Cascading re-renders with frequent updates (title, cwd, blocks). |
| Jotai | Valid, but the tree model (pane tree) fits a store with explicit actions better. |
| TanStack Query | Built for HTTP caches. Invalidation here is a local event; one dependency too many. |

## Consequences
- (+) Small bundle (Zustand is ~1 KB) and minimal re-renders.
- (−) The lifecycle of xterm instances needs discipline (dispose on tab close, which the registry does).
