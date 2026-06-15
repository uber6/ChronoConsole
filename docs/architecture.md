# ChronoConsole Architecture

## Overview

ChronoConsole is a Rust workspace terminal emulator with six logical subsystems:

1. **PTY/session manager** (`chrono-pty`, `chrono-session`)
2. **Terminal renderer** (`chrono-vt`, `chrono-render`)
3. **Block parser/history** (`chrono-shell-integration`, `chrono-storage`)
4. **UI shell** (`chrono-ui`)
5. **Config manager** (`chrono-config`)
6. **SSH manager** (`chrono-ssh` — stub)

## Crate Dependency Graph

```
apps/chrono-console
  └── chrono-ui
        └── chrono-session
              ├── chrono-pty
              ├── chrono-vt
              ├── chrono-shell-integration
              ├── chrono-storage
              └── chrono-config
```

## Threading Model

```
┌─────────────────────────────────────────────┐
│  Floem UI thread (16ms poll timer)          │
│  - Renders blocks / terminal lines          │
│  - Sends keyboard input to PTY writer       │
└──────────────────┬──────────────────────────┘
                   │ crossbeam channels
┌──────────────────▼──────────────────────────┐
│  PTY reader thread (per pane)               │
│  - Reads master PTY bytes                   │
│  - Emits PtyEvent::Output                   │
└──────────────────┬──────────────────────────┘
                   │
         ┌─────────┴─────────┐
         ▼                   ▼
   TermGrid (VT)      Osc133Parser (FSM)
```

## Block Model

Blocks are **visual history**, not isolated shells.

- One `portable-pty` child process per pane/tab leaf
- Shell state (`cd`, env vars, aliases) persists across all blocks in that pane
- Block boundaries detected via **OSC 133** sequences emitted by shell bootstrap scripts

### OSC 133 State Machine

```
Idle → PromptOpen(A) → InputReady(B) → Running(C) → Finished(D;exit) → Idle
```

On `133;D`: the current VT grid output is snapshotted, compressed (zstd), and stored in SQLite.

## Session Persistence

| Data | Location |
|------|----------|
| Settings | `$XDG_CONFIG_HOME/chrono-console/config.toml` |
| Block history | `$XDG_DATA_HOME/chrono-console/history.sqlite` |

## UX Modes

### Block mode (default)
Scrollable virtual list of command blocks. Each block shows command, exit code, duration, and output. Active block streams live.

### Classic mode (`classic_mode = true`)
Continuous scrollback view. Blocks are still recorded in the background for search/copy/rerun.

## Performance

- PTY I/O on background threads
- UI polls at 16ms intervals
- Floem `virtual_list` for block history
- Output cap per block (configurable, default 512 KB)
- Live grid row cap during output floods

## TUI Application Handling

When the VT grid enters alternate screen mode (vim, htop, etc.), block splitting is suspended. The active pane renders the full live grid.

## Why One Shell Per Pane

Running each command in a separate shell would lose session state. ChronoConsole keeps a single persistent shell and uses OSC markers to delineate logical command blocks — matching how Warp works under the hood.
