# ChronoConsole shell integration for zsh
# Source from ~/.zshrc when CHRONO_CONSOLE=1:
#   [[ -n "$CHRONO_CONSOLE" ]] && source /path/to/bootstrap.zsh

__chrono_osc() {
    printf '\033]133;%s\007' "$1"
}

__chrono_osc7() {
    printf '\033]7;file://%s%s\007' "${HOSTNAME:-localhost}" "$PWD"
}

chrono_preexec() {
    __chrono_osc "C;$1"
}

chrono_precmd() {
    local exit_code=$?
    __chrono_osc7
    __chrono_osc "D;${exit_code}"
    __chrono_osc "A"
    __chrono_osc "B"
}

if [[ -n "$CHRONO_CONSOLE" ]]; then
    autoload -Uz add-zsh-hook
    add-zsh-hook preexec chrono_preexec
    add-zsh-hook precmd chrono_precmd
fi
