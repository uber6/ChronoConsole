# ChronoConsole shell integration for bash
# Source from ~/.bashrc when CHRONO_CONSOLE=1:
#   [[ -n "$CHRONO_CONSOLE" ]] && source /path/to/bootstrap.bash

__chrono_osc() {
    printf '\033]133;%s\007' "$1"
}

__chrono_osc7() {
    printf '\033]7;file://%s%s\007' "${HOSTNAME:-localhost}" "$PWD"
}

__chrono_preexec() {
    __chrono_osc "C;${BASH_COMMAND}"
}

__chrono_precmd() {
    local exit_code=$?
    __chrono_osc7
    __chrono_osc "D;${exit_code}"
    __chrono_osc "A"
    __chrono_osc "B"
}

if [[ -n "$CHRONO_CONSOLE" ]]; then
    PROMPT_COMMAND="__chrono_precmd;${PROMPT_COMMAND:-:}"
    trap '__chrono_preexec' DEBUG
fi
