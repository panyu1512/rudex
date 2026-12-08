# Rudex — 04. Project structure

```
rudex/
├── Cargo.toml                 # workspace: members, pinned versions, lints (clippy all=deny, pedantic=warn)
├── rust-toolchain.toml        # stable + rustfmt + clippy
├── deny.toml                  # cargo-deny: bans HTTP clients (RNF-07), allowed licenses, shipped targets only
├── crates/
│   ├── rudex-pty/             # shell spawn, terminal env, shell integration install/injection
│   │   └── shell/{zsh/.zshenv,rudex.zsh,rudex.bash,fish/rudex.fish}   # shell integration (OSC 133/7)
│   ├── rudex-session/         # Session: PTY threads, coalescer, ack flow control, process-group teardown
│   ├── rudex-ai-stats/        # UsageProvider, Claude Code provider, incremental ingest, SQLite, pricing, dashboard
│   └── rudex-config/          # config.toml schema, themes, keymap, hot-reload
├── src-tauri/                 # crate rudex-app (bin `rudex`): wiring only
│   ├── tauri.conf.json        # window, CSP, bundle (app/dmg/appimage/deb/rpm), macOS ≥ 13, ad-hoc signing
│   ├── capabilities/main.json # minimal allowlist: core:event + core:window
│   ├── icons/
│   └── src/{main.rs,session.rs,config.rs,ai.rs,bench.rs}
├── src/                       # React 19 + strict TS
│   ├── main.tsx, App.tsx, index.css
│   ├── ipc/{commands.ts,bindings/}        # command wrappers + generated types (ts-rs)
│   ├── terminal/{registry.ts,blocks.ts,blockDecorations.ts,sanitize.ts}  # terminals, block state machine and drawing
│   ├── stores/{tabs.ts,config.ts,ai.ts,search.ts}                       # Zustand
│   ├── components/{TabBar,SearchBar,ConfigErrors,AiStatusBar,AiPanel}.tsx
│   └── assets/                # Geist Mono (OFL) and the Claude icon (CC0)
├── index.html, package.json, tsconfig.json, vite.config.ts, eslint.config.js
├── scripts/check-smoke.mjs    # checks the RUDEX_BENCH=smoke report in CI
├── README.md, LICENSE-MIT, LICENSE-APACHE
└── .github/workflows/
    ├── ci.yml                 # lint, tests, clippy, deny, bindings, bundle ≤ 750 KB, performance floors, shell matrix, smoke (macOS/Linux) and strace (no network)
    └── release.yml            # tag v* → draft release: .dmg/.app (universal, ad hoc), AppImage/.deb/.rpm
```

## Versions
`Cargo.toml` only declares dependencies some crate already uses.

- Rust: tauri 2.13, portable-pty 0.9, rustix 1, rusqlite 0.43 (bundled), notify 9, toml 1, serde, ts-rs 12, time 0.3.
- Frontend: React 19.3, Vite 8, @xterm/xterm 6 (+ webgl, fit, web-links, search addons), Zustand 5, Vitest 5, ESLint 10.
- **TypeScript 6.0**, not 7: typescript-eslint 8 only supports `< 6.1`. Upgrade once it does.

## Commands
| Task | Command |
|------|---------|
| Install | `npm ci` |
| Development | `npm run tauri dev` |
| Frontend checks | `npm run lint && npm run typecheck && npm test` |
| Rust checks | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Performance floors | `cargo test --release -p rudex-session -p rudex-ai-stats -- --ignored` |
| Benchmark | `npm run bench` (or `RUDEX_BENCH=smoke ./target/release/rudex`) |
| Local installers | `npm run tauri build` |
