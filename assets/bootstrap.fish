# ChronoConsole shell integration for fish
# Source from ~/.config/fish/config.fish when CHRONO_CONSOLE=1

function __chrono_osc -a code
    printf '\033]133;%s\007' $code
end

function __chrono_osc7
    printf '\033]7;file://%s%s\007' (hostname) $PWD
end

function chrono_preexec --on-event fish_preexec
    __chrono_osc "C;$argv"
end

function chrono_precmd --on-event fish_prompt
    set -l exit_code $status
    __chrono_osc7
    __chrono_osc "D;$exit_code"
    __chrono_osc A
    __chrono_osc B
end
