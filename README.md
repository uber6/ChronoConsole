# ChronoConsole

A local-first, privacy-focused terminal emulator for Linux. Modern block-based command history inspired by Warp — with **no AI**, no cloud sync, no telemetry, and no accounts.

## Principles

- **Local-first**: all history and settings stay on your machine
- **Privacy-focused**: no network calls, no telemetry, no LLM integrations
- **Real shell sessions**: one persistent PTY per tab/pane — `cd`, `export`, and aliases persist
- **Block history**: commands are visual blocks for search, copy, and rerun — optional classic scrollback mode

## Requirements (Linux)

- Rust 1.85+ (edition 2024)
- Build tools: `build-essential`, `pkg-config`, `libfontconfig-dev`
- Vulkan or compatible GPU drivers (Floem/wgpu fallback to CPU renderer if unavailable)
- A display server: X11 (`DISPLAY` set) or Wayland with a running compositor

**WSL note:** If `WAYLAND_DISPLAY` is set but no compositor socket exists, ChronoConsole automatically unsets it and falls back to X11. Ensure an X server is running (WSLg or VcXsrv) and `DISPLAY` is set. A bundled JetBrains Mono font is installed on first run for environments without system fonts.

```bash
# Debian/Ubuntu
sudo apt install build-essential pkg-config libfontconfig-dev libxkbcommon-dev libwayland-dev
```

## Build & Run

```bash
cargo build --release
cargo run -p chrono-console
```

## Shell Integration (OSC 133)

For block detection, source the bootstrap script for your shell when `CHRONO_CONSOLE=1`:

**Zsh** (`~/.zshrc`):
```bash
[[ -n "$CHRONO_CONSOLE" ]] && source /path/to/ChronoConsole/assets/bootstrap.zsh
```

**Bash** (`~/.bashrc`):
```bash
[[ -n "$CHRONO_CONSOLE" ]] && source /path/to/ChronoConsole/assets/bootstrap.bash
```

**Fish** (`~/.config/fish/config.fish`):
```fish
if test -n "$CHRONO_CONSOLE"
    source /path/to/ChronoConsole/assets/bootstrap.fish
end
```

Without integration, the terminal still works — blocks fall back to implicit single-block mode. Path completion in the command input also uses the shell's current directory (OSC 7); without bootstrap, completion lists files relative to the session's initial working directory only.

**Path completion:** Press Tab while typing a path (`./`, `../`, `~/`, or `/`) to open a filename list. Use arrow keys to move, Enter to insert, **Escape** to dismiss. **Ctrl+]** is an alternate dismiss shortcut. Directory listings with a trailing `/` include dotfiles.

## Configuration

Config file: `~/.config/chrono-console/config.toml`

```toml
[shell]
program = "/bin/zsh"
args = ["-l"]

[font]
family = "JetBrains Mono"
size = 14.0

[theme]
name = "chrono-dark"  # or "chrono-light"

[keybindings]
new_tab = "Ctrl+Shift+T"
split_vertical = "Ctrl+Shift+D"
split_horizontal = "Ctrl+Shift+E"
focus_next_pane = "Ctrl+Tab"
search_blocks = "Ctrl+Shift+F"
command_palette = "Ctrl+Shift+P"

[performance]
block_output_cap_kb = 512
live_grid_row_cap = 10000

classic_mode = false
```

## Keyboard Shortcuts

| Action | Default |
|--------|---------|
| New tab | Ctrl+Shift+T |
| Split vertical | Ctrl+Shift+D |
| Split horizontal | Ctrl+Shift+E |
| Focus next pane | Ctrl+Tab |
| Search blocks | Ctrl+Shift+F |

## Project Structure

```
apps/chrono-console     # Binary entry point
crates/chrono-core      # Shared types
crates/chrono-pty       # PTY session manager
crates/chrono-vt        # VT grid (alacritty_terminal)
crates/chrono-render    # Terminal rendering helpers
crates/chrono-shell-integration  # OSC 133 block parser
crates/chrono-storage   # SQLite block history
crates/chrono-session   # Session/tab/pane manager
crates/chrono-config    # TOML settings
crates/chrono-ui        # Floem UI
crates/chrono-ssh       # SSH manager stub (roadmap)
```

## Tests

```bash
cargo test
```

## Documentation

- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)

## License

MIT
