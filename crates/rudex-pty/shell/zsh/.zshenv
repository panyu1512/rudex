# Rudex shell integration (zsh). Rudex points ZDOTDIR here; hand it back to the user before anything else runs,
# so .zprofile, .zshrc and .zlogin load from the user's own directory as usual.
if [[ -n "${RUDEX_ZDOTDIR+set}" ]]; then
  ZDOTDIR="$RUDEX_ZDOTDIR"
else
  unset ZDOTDIR
fi
unset RUDEX_ZDOTDIR
[[ -f "${ZDOTDIR:-$HOME}/.zshenv" ]] && source "${ZDOTDIR:-$HOME}/.zshenv"
[[ -o interactive && -n "${RUDEX_INTEGRATION_DIR-}" ]] && source "$RUDEX_INTEGRATION_DIR/rudex.zsh"
unset RUDEX_INTEGRATION_DIR
