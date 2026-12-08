# ADR-0002 — VT parser

- **Status:** Superseded in F3 (see "F3 revision" at the end)
- **Context:** With xterm.js rendering (ADR-0001), full emulation happens in the frontend. The original plan had Rust detect OSC 133/7/0/2 so that it would own block metadata and send it in order.

## Original decision
- Full emulation: **xterm.js only**.
- In Rust, **`vte`** (Alacritty's parser) with a minimal `Perform` that ignores everything except `osc_dispatch`, BEL and CSI `?1049/?47/?1047 h/l` (alt-screen). It would split the stream into `Frame::Output` / `Frame::Mark` and forward **all** bytes untouched (xterm ignores OSC 133 sequences it does not know).

## Rejected alternatives (at the time)
| Alternative | Reason |
|-------------|--------|
| Full `alacritty_terminal` in Rust (mirror grid) | Doubles scrollback memory and parsing CPU. It would only add text extraction in Rust, which the MVP does not need. To reconsider for card-style blocks or scrollback persistence. |
| Parse OSC 133 in the frontend only (`registerOscHandler`) | Simpler, but metadata (exit code, timings) would not survive a webview reload, Rust could not test it headless, and AI correlation (RF-10) needs the state in Rust. |
| A hand-written regex parser over bytes | Does not handle sequences split across reads, nor the ST/BEL terminators. `vte` already does. |

## F3 revision (user decision)
OSC 133/7 are interpreted **in the frontend** with `term.parser.registerOscHandler`. xterm's parser calls the handler at the exact point of the stream, so the marker lands on its line with no framing and no second parser. The block state machine lives in `src/terminal/blocks.ts` and is tested on `@xterm/headless` (the same parser).

- (+) About half the code: no `vte`, no Rust↔TS binary codec, no `rudex-term`/`rudex-blocks` crates.
- (−) Blocks do not survive a webview reload (not a requirement) and Rust does not know about them. If AI correlation (RF-10) needs them, the frontend can send them over.
- The alternative was rejected for exactly those two points; they are accepted now because neither is an MVP requirement.
