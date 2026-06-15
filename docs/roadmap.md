# ChronoConsole Roadmap

## v0.1 — MVP (current)

- [x] Linux terminal emulator with Floem UI
- [x] Persistent PTY sessions per pane
- [x] OSC 133 block parsing
- [x] Tabs and split panes
- [x] Block search, copy, rerun
- [x] TOML config (shell, font, theme, keybindings)
- [x] SQLite local history

## v0.2 — Command Palette

- Floem modal overlay triggered by `Ctrl+Shift+P`
- Action registry: new tab, split, search, theme switch, classic mode toggle
- Fuzzy filter over actions

## v0.3 — Themes & Fonts

- External theme pack loader (JSON/TOML)
- Nerd Font ligature support in renderer
- Font fallback chain
- Custom color scheme editor

## v0.4 — SSH Host Manager

- `chrono-ssh` implementation with local host profiles
- `~/.config/chrono-console/ssh-hosts.toml`
- known_hosts integration
- SSH key agent support
- One-click connect opens new tab with `ssh` session

## v0.5 — tmux-Friendly Mode

- Bracketed paste passthrough
- Title reporting (OSC 0/2)
- Mouse mode passthrough
- Optional tmux control mode detection
- Session name in tab title

## v1.0 — Cross-Platform

- macOS build + notarization
- Windows ConPTY via `portable-pty`
- Font fallback per platform
- Installers (deb, AppImage, MSI, DMG)

## Never Planned

- AI chat or command generation
- LLM provider integrations
- Agent mode
- Cloud sync
- Telemetry or analytics
- Account/login system
