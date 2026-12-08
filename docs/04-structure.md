# Rudex — 04. Estructura del proyecto

Esqueleto sin lógica. Cada fichero `.rs`/`.ts` contiene solo el comentario de su responsabilidad; la implementación empieza en F0/F1 (docs/03-roadmap.md).

```
rudex/
├── Cargo.toml                 # workspace: miembros, versiones fijadas, lints (clippy all=deny, pedantic=warn)
├── rust-toolchain.toml        # stable + rustfmt + clippy
├── deny.toml                  # cargo-deny: prohíbe clientes HTTP (RNF-07) y fija licencias permitidas
├── crates/
│   ├── rudex-pty/             # PtyBackend, spawn, resize, señales
│   │   └── shell/{zsh/.zshenv,rudex.zsh,rudex.bash,fish/rudex.fish}   # shell integration (OSC 133/7)
│   ├── rudex-session/         # Session, SessionManager, coalescer
│   ├── rudex-ai-stats/        # UsageProvider, ClaudeCodeProvider, SQLite
│   └── rudex-config/          # Config TOML, temas, keymap
├── src-tauri/                 # crate rudex-app (bin `rudex`): solo cableado
│   ├── tauri.conf.json        # ventana, CSP, bundle (app/dmg/appimage/deb/rpm), macOS ≥ 13
│   ├── capabilities/main.json # allowlist mínima: core:event + core:window
│   ├── icons/                 # placeholder generado con `tauri icon`
│   └── src/{main.rs,session.rs,config.rs,bench.rs}
├── src/                       # React 19 + TS strict
│   ├── main.tsx, App.tsx
│   ├── ipc/{commands.ts,bindings/}       # wrappers de comandos + tipos generados (ts-rs)
│   ├── terminal/{registry.ts,blocks.ts,blockDecorations.ts}  # TerminalRegistry, FSM de bloques y su dibujo
│   ├── stores/{tabs.ts,ai.ts}            # Zustand
│   └── components/
├── index.html, package.json, tsconfig.json, vite.config.ts, eslint.config.js
├── scripts/check-smoke.mjs     # valida el informe de RUDEX_BENCH=smoke en la CI
├── README.md, LICENSE-MIT, LICENSE-APACHE
└── .github/workflows/
    ├── ci.yml                 # lint, tests, clippy, deny, bindings, bundle ≤ 750 KB, suelos de rendimiento, matriz de shells, smoke (macOS/Linux) y strace sin red
    └── release.yml            # tag v* → borrador de release: .dmg/.app (universal, ad-hoc), AppImage/.deb/.rpm
```

## Versiones previstas (a 2026-12-08)
En `Cargo.toml` solo se declaran las dependencias que algún crate usa ya; el resto se añade con esta versión cuando haga falta.

- Rust: tauri 2.13, tauri-build 2.8, portable-pty 0.9, vte 0.15, rusqlite 0.43 (bundled), notify 9, toml 1, specta/tauri-specta 2.0 RC (fijadas con `=`).
- Frontend: React 19.3, Vite 8, @xterm/xterm 6, Zustand 5, Vitest 5, ESLint 10.
- **TypeScript 6.0** y no 7: typescript-eslint 8 solo soporta `< 6.1`. Se sube cuando lo soporte.

## Comandos
| Tarea | Comando |
|-------|---------|
| Instalar | `npm ci` |
| Desarrollo | `npm run tauri dev` |
| Checks frontend | `npm run lint && npm run typecheck && npm test` |
| Checks Rust | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Release local | `npm run tauri build` |
