# Rudex

Emulador de terminal minimalista para macOS y Linux, con **bloques de comandos** y un **panel de uso de asistentes de IA** (Claude Code) que lee solo archivos locales. Construido con Rust, Tauri v2 y React.

- **Terminal real:** PTY nativo, tu shell de login, xterm.js con WebGL (y vuelta al renderer DOM si WebGL falla).
- **Bloques:** cada comando es un bloque con su estado (exit code, duración, cwd). Puedes navegar entre ellos, copiar el comando o la salida, plegarlos y volver a ejecutarlos. Funciona con zsh, fish y bash ≥ 4.4, sin tocar tus dotfiles.
- **Pestañas, temas, atajos y configuración** en TOML, con recarga en caliente.
- **Uso de IA:** tokens, coste estimado, ventana de 5 h e histórico por día, proyecto y modelo, sacados de `~/.claude/projects`.
- **Privacidad:** nada sale del equipo (ver más abajo).

Estado: **v0.4** (MVP). Diseño y decisiones en [`docs/`](docs/).

## Instalación

Descarga el instalador de la página de [Releases](https://github.com/panyu1512/rudex/releases).

### macOS (13 o superior, Apple Silicon e Intel)
Abre el `.dmg` y arrastra **Rudex** a Aplicaciones.

La app está firmada *ad-hoc* pero **no está notarizada**, porque no hay cuenta de Apple Developer. La primera vez, macOS la bloqueará:
- haz **clic derecho sobre Rudex.app → Abrir → Abrir**, o
- ve a **Ajustes del Sistema → Privacidad y seguridad → «Abrir igualmente»**.

Si prefieres la terminal: `xattr -dr com.apple.quarantine /Applications/Rudex.app`.

### Linux (Ubuntu 22.04 o superior, o equivalente; Wayland o X11)
- **AppImage:** `chmod +x Rudex_*.AppImage && ./Rudex_*.AppImage`
- **Debian/Ubuntu:** `sudo apt install ./rudex_*.deb`
- **Fedora:** `sudo dnf install ./rudex-*.rpm`

Necesita WebKitGTK 4.1, que el `.deb` y el `.rpm` instalan como dependencia.

## Compilar desde el código fuente

Requisitos: Rust estable, Node ≥ 22 y, en Linux, `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`.

```sh
npm ci
npm run tauri dev      # desarrollo
npm run tauri build    # instaladores en target/release/bundle/
```

Comprobaciones (las mismas que la CI):
```sh
npm run lint && npm run typecheck && npm test
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
npm run bench          # benchmark de la app real (la ventana tiene que estar visible)
```

## Configuración

`~/.config/rudex/config.toml` (o `$XDG_CONFIG_HOME/rudex/config.toml`) se crea la primera vez con todas las opciones comentadas. Los cambios se aplican al guardar. Si el fichero tiene un error, la app lo muestra con su número de línea y sigue funcionando con la última configuración válida.

```toml
theme = "rudex-dark"            # "rudex-light", o un fichero en ~/.config/rudex/themes/<nombre>.toml

[font]
family = "'Geist Mono', Menlo, monospace"
size = 13

[shell]
integration = true              # bloques de comandos (pestañas nuevas)

[keybindings]
"cmd+k" = "new_tab"             # tus atajos sustituyen a los predeterminados
```

**Temas:** un TOML con los colores en `#rrggbb` (`background`, `foreground`, `cursor`, `selectionBackground` y los 16 ANSI: `black` … `brightWhite`). Usa como plantilla [`crates/rudex-config/themes/rudex-dark.toml`](crates/rudex-config/themes/rudex-dark.toml).

**Precios del coste estimado:** se pueden sobrescribir por modelo en `~/.config/rudex/pricing.toml`, con el mismo formato que [`crates/rudex-ai-stats/pricing.toml`](crates/rudex-ai-stats/pricing.toml).

### Atajos predeterminados

| Acción | macOS | Linux |
|---|---|---|
| Nueva pestaña / cerrar | ⌘T / ⌘W | Ctrl+Shift+T / Ctrl+Shift+W |
| Pestaña siguiente / anterior | Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab |
| Mover pestaña | ⇧⌘← / ⇧⌘→ | Ctrl+Shift+RePág / AvPág |
| Renombrar pestaña | ⇧⌘R | Ctrl+Shift+R |
| Buscar en el historial | ⌘F | Ctrl+Shift+F |
| Bloque anterior / siguiente | ⌘↑ / ⌘↓ | Ctrl+Shift+↑ / ↓ |
| Copiar salida / comando del bloque | ⇧⌘O / ⇧⌘X | Ctrl+Shift+O / Ctrl+Shift+X |
| Plegar bloque | ⇧⌘F | Ctrl+Shift+E |
| Volver a ejecutar el bloque | ⇧⌘Enter | Ctrl+Shift+Enter |
| Detalles de uso de IA | ⇧⌘A | Ctrl+Shift+A |
| Zoom + / − / restablecer | ⌘= / ⌘− / ⌘0 | Ctrl+= / Ctrl+− / Ctrl+0 |
| Copiar / pegar | ⌘C / ⌘V | Ctrl+Shift+C / Ctrl+Shift+V |

## Shell integration

Para los bloques, Rudex carga unos scripts (zsh, bash, fish) que emiten las secuencias estándar OSC 133 y OSC 7. **No modifica ningún dotfile:** los inyecta al lanzar el shell mediante `ZDOTDIR`, `--init-file` o `XDG_DATA_DIRS`, y tu configuración se carga como siempre. Se puede desactivar con `[shell] integration = false`. Funciona con oh-my-zsh, powerlevel10k y starship, que la CI prueba.

Límites conocidos:
- **bash 3.2**, el que trae macOS, no tiene bloques (le falta `PS0`).
- **Plegar** tapa la salida pero no recupera su espacio.
- Los bloques **no sobreviven a recargar la ventana**.

## Privacidad

Rudex **no hace ninguna conexión de red**:
- No incluye clientes HTTP: `cargo deny` lo prohíbe.
- No hay telemetría ni actualizaciones automáticas.
- La CI ejecuta la app en Linux bajo `strace` y falla si aparece cualquier `connect()` a IPv4 o IPv6.

El panel de IA lee **solo** `~/.claude/projects/**/*.jsonl` y guarda una caché reconstruible en:
- macOS: `~/Library/Application Support/rudex/usage.db`
- Linux: `~/.local/share/rudex/usage.db`

Lo que almacena son contadores de tokens, modelo, fecha y carpeta del proyecto, **nunca el contenido de las conversaciones**.

En cuanto a seguridad del terminal:
- los enlaces (OSC 8 y URLs detectadas) solo se abren si son `http`/`https`;
- los títulos que envían los programas se sanean;
- un programa **no puede leer ni escribir tu portapapeles**, porque OSC 52 no está soportado.

## Licencia

Doble licencia: [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE), a tu elección.

- La tipografía Geist Mono se incluye bajo la SIL Open Font License ([texto](src/assets/fonts/GeistMono-OFL.txt)).
- El icono de Claude procede de Simple Icons (CC0). «Claude» es una marca de Anthropic y aquí solo identifica la fuente de los datos.
