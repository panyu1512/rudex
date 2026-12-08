# ADR-0001 — Terminal rendering

- **Status:** Accepted (validated in F0)
- **Context:** We need low-latency rendering, smooth scrolling with large output and support for blocks as decorations. The stack is Tauri v2 + React, maintained by a single developer.

## Decision
**xterm.js 6.x** in the webview, with `@xterm/addon-webgl` and an automatic fallback to the DOM renderer when the WebGL context is lost (common on WebKitGTK). xterm 6 no longer has `addon-canvas`, and xterm waits 3 s for the context to be restored before switching to DOM. Validated in F0: [bench/f0.md](../bench/f0.md). Addons in use: `fit`, `web-links`, `search`, `webgl`. Blocks are drawn with `registerMarker` + `registerDecoration` (gutter and fold overlay).

## Rejected alternatives
| Alternative | Reason |
|-------------|--------|
| `alacritty_terminal` in Rust + our own WebGL renderer in the frontend fed with cell diffs | Full control, but it means writing and maintaining a renderer (glyph atlas, ligatures, selection, IME, accessibility). Serializing the grid adds latency. Not affordable for one developer. |
| Native renderer with `wgpu` (no webview) | Better theoretical performance, but it breaks the fixed stack (React) and duplicates the UI (AI panel, tabs). |
| Native terminal window + a webview only for panels | Composing native and web windows on macOS and Linux is fragile (focus, z-order, DPI). |
| Plain DOM renderer | Too slow under floods. Only used as the last fallback. |

## Consequences
- (+) Mature emulation; IME, selection and accessibility already solved. An ecosystem of addons.
- (−) Performance is tied to the webview, WebKitGTK on Linux above all (risk R3). Phase 0 needed a benchmark spike.
- (−) Output text lives in the xterm buffer: copying a block's output means reading the buffer between markers. If the scrollback drops it, the block is marked "truncated".
- (−) A fold can only cover output, not remove its lines from the grid.
