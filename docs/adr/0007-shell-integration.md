# ADR-0007 — Shell integration

- **Estado:** Aceptado (implementado en F3)

## Decisión
Scripts propios en `crates/rudex-pty/shell/`, embebidos con `include_str!` y escritos en `<data_dir>/shell-integration/` al arrancar (solo los que cambian). Se inyectan sin tocar ningún dotfile:
- **zsh**: `ZDOTDIR=<dir>/zsh`. Nuestro `.zshenv` devuelve el `ZDOTDIR` original (`RUDEX_ZDOTDIR`), carga el `.zshenv` del usuario y, si es interactivo, `rudex.zsh` (hooks con `add-zsh-hook`, que conviven con oh-my-zsh, p10k y starship). `.zprofile`/`.zshrc`/`.zlogin` se leen después del directorio del usuario.
- **bash**: `bash --init-file <dir>/rudex.bash`, que emula un shell de login (`/etc/profile` + el primero de `~/.bash_profile`, `~/.bash_login`, `~/.profile`) y añade `PROMPT_COMMAND` y `PS0`. Sin `PS0` (bash < 4.4, el de macOS) no hay bloques.
- **fish**: `XDG_DATA_DIRS` prefijado con `<dir>` (que contiene `fish/vendor_conf.d/rudex.fish`); el script restaura el valor original.
- **Secuencias**: `OSC 133;A` (prompt), `OSC 133;C;<cmd>` (ejecución; `\` y `\n` escapados, sin otros caracteres de control), `OSC 133;D;<exit>` (fin) y `OSC 7;file://<host><cwd>`. Se omite `133;B`: los prompts que se reescriben en cada `precmd` (p10k, starship) lo borrarían, y no hace falta para los bloques.
- Opt-out con `[shell] integration = false` (aplica a pestañas nuevas). Cualquier otro shell arranca como siempre (RF-05).
- Tests: shells reales sobre un PTY con un `HOME` temporal (`crates/rudex-session/tests/integration.rs`), y una matriz en CI con zsh pelado, starship y oh-my-zsh + powerlevel10k.

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| Pedir al usuario que añada una línea a su rc | Fricción y una tasa de adopción baja. Se queda como opción manual documentada. |
| Detectar los prompts por heurística (regex) | Frágil con prompts multilínea, starship y p10k. |
| Reutilizar los scripts de VS Code, WezTerm o Kitty | Las licencias y los dialectos OSC varían. Son una buena referencia, pero se escriben unos propios y mínimos. |

## Consecuencias
- (+) Funciona sin configuración en los tres shells.
- (−) Riesgo R6 (conflictos con p10k instant prompt): se mitiga con una matriz de tests de integración.
