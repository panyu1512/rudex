# Rudex shell integration for zsh: OSC 133 (command blocks) and OSC 7 (cwd).
# Hooks are added with add-zsh-hook, so they coexist with oh-my-zsh, powerlevel10k and starship.
[[ -n "${__rudex_loaded-}" ]] && return
typeset -g __rudex_loaded=1 __rudex_running=0
autoload -Uz add-zsh-hook

__rudex_precmd() {
  local ret=$?
  if (( __rudex_running )); then
    printf '\e]133;D;%s\a' "$ret"
    __rudex_running=0
  fi
  printf '\e]7;file://%s%s\a' "$HOST" "$PWD"
  printf '\e]133;A\a'
}

__rudex_preexec() {
  local cmd=${1//\\/\\\\}
  cmd=${cmd//$'\n'/\\n}
  printf '\e]133;C;%s\a' "${cmd//[[:cntrl:]]/}"
  __rudex_running=1
}

add-zsh-hook precmd __rudex_precmd
add-zsh-hook preexec __rudex_preexec
