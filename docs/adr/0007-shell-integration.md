# ADR-0007 — Shell integration

- **Estado:** Propuesto

## Decisión
Scripts propios (`rudex.zsh`, `rudex.bash`, `rudex.fish`) embebidos con `include_str!` y escritos en `<data_dir>/shell-integration/` al arrancar, solo si cambia el hash. Se inyectan sin tocar los dotfiles del usuario:
- **zsh**: `ZDOTDIR` temporal cuyo `.zshenv`/`.zshrc` restaura el `ZDOTDIR` original, hace `source` de los dotfiles del usuario y después instala los hooks (`precmd`/`preexec`).
- **bash**: `bash --rcfile <script>`, que carga `~/.bashrc` y después instala `PROMPT_COMMAND` + trap DEBUG (o `bash-preexec` embebido).
- **fish**: `XDG_DATA_DIRS` prefijado con un directorio que contiene `fish/vendor_conf.d/rudex.fish`.
- Secuencias: `OSC 133;A` (prompt), `;B` (fin de prompt), `;C;cmdline=<urlencoded>` (ejecución), `;D;<exit>` (fin) y `OSC 7` (cwd).
- Variable `RUDEX_SHELL_INTEGRATION=1` para evitar la doble inyección en subshells. Opt-out con `shell.integration = false`.

## Alternativas descartadas
| Alternativa | Motivo |
|-------------|--------|
| Pedir al usuario que añada una línea a su rc | Fricción y una tasa de adopción baja. Se queda como opción manual documentada. |
| Detectar los prompts por heurística (regex) | Frágil con prompts multilínea, starship y p10k. |
| Reutilizar los scripts de VS Code, WezTerm o Kitty | Las licencias y los dialectos OSC varían. Son una buena referencia, pero se escriben unos propios y mínimos. |

## Consecuencias
- (+) Funciona sin configuración en los tres shells.
- (−) Riesgo R6 (conflictos con p10k instant prompt): se mitiga con una matriz de tests de integración.
