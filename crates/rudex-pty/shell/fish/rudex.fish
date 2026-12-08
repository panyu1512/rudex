# Rudex shell integration for fish: OSC 133 (command blocks) and OSC 7 (cwd).
# Loaded from vendor_conf.d through XDG_DATA_DIRS; give the user's value back first.
if set -q RUDEX_XDG_DATA_DIRS
    set -gx XDG_DATA_DIRS $RUDEX_XDG_DATA_DIRS
    set -e RUDEX_XDG_DATA_DIRS
else
    set -e XDG_DATA_DIRS
end

status is-interactive; or exit

function __rudex_postexec --on-event fish_postexec
    printf '\e]133;D;%s\a' $status
end

function __rudex_prompt --on-event fish_prompt
    printf '\e]7;file://%s%s\a' $hostname $PWD
    printf '\e]133;A\a'
end

function __rudex_preexec --on-event fish_preexec
    set -l cmd (string replace -a '\\' '\\\\' -- $argv | string join '\n')
    printf '\e]133;C;%s\a' (string replace -ra '[[:cntrl:]]' '' -- $cmd)
end
