# Rudex shell integration for bash: OSC 133 (command blocks) and OSC 7 (cwd).
# Rudex starts `bash --init-file <this>`, so first do what a login shell would.
[ -r /etc/profile ] && . /etc/profile
for __rudex_f in ~/.bash_profile ~/.bash_login ~/.profile; do
  if [ -r "$__rudex_f" ]; then . "$__rudex_f"; break; fi
done
unset __rudex_f

if [ -z "${__rudex_loaded-}" ]; then
  __rudex_loaded=1
  __rudex_first=1

  __rudex_precmd() {
    local ret=$?
    # PS0 runs in a subshell and cannot flag "a command ran": the frontend ignores a D without a C (empty Enter).
    if [ -z "$__rudex_first" ]; then printf '\e]133;D;%s\a' "$ret"; fi
    __rudex_first=
    printf '\e]7;file://%s%s\a' "$HOSTNAME" "$PWD"
    printf '\e]133;A\a'
    return $ret
  }
  PROMPT_COMMAND="__rudex_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}"

  # PS0 (bash >= 4.4) prints right before a command runs. Older bash (macOS ships 3.2) gets blocks without the
  # command text or duration.
  if (( BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )); then
    __rudex_preexec() {
      local cmd
      cmd=$(HISTTIMEFORMAT= builtin history 1)
      cmd=${cmd#*[0-9][[:space:]]}
      cmd=${cmd#"${cmd%%[![:space:]]*}"}
      cmd=${cmd//\\/\\\\}
      cmd=${cmd//$'\n'/\\n}
      printf '\e]133;C;%s\a' "${cmd//[[:cntrl:]]/}"
    }
    PS0='$(__rudex_preexec)'"${PS0-}"
  fi
fi
