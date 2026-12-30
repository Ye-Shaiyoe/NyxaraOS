# Interactive Shell Subsystem (`/bin/nsh`)

Nyxara's primary interactive shell is **`/bin/nsh`** (`userland/sh/main.rs`, `userland/sh/parser.rs`, `userland/sh/state.rs`), a freestanding `#![no_std]`, zero-allocation Rust ELF running in **Ring 3** inside its own isolated address space. It reuses `rust/src/line_editor.rs` and `userland/rust/nyxrt.rs` directly, preserving 1:1 visual and feature parity with the Ring 0 fallback shell (`rust/src/shell.rs`, `rust/src/shell_lang.rs`, `rust/src/commands/`).

## Architecture

At boot, kernel PID 1 spawns `/bin/nsh` and respawns it if it exits or crashes (falling back to `shell::run_shell()` only if `/bin/nsh` is absent from initrd). Inside `/bin/nsh`:

1. Initializes default environment variables (`PATH=/bin`, `HOME=/`, `USER=nyxara`, `HOSTNAME=NyxaraOS`, `SHELL=/bin/nsh`, `PWD=<cwd>`) and loads persistent history from `/.nyxara_history`.
2. Renders the dynamic prompt via `SYS_CONSOLE_CTL` + `write(1)`: `nyxara@NyxaraOS:<cwd> > ` (or `[<status>] > ` in Light Red when the previous exit status is non-zero).
3. Blocks on `SYS_POLL_EVENT` while the kernel polls PS/2 keyboard input, network RX (`net::poll()`), and—when the VBE Linear Framebuffer is active—PS/2 mouse hover/clicks and cursor rendering.
4. Updates `LineEditor` (`MAX_LINE_LEN = 256`) and redraws modified cells or selection highlights via `SYS_CONSOLE_CTL`.
5. On `Enter`, commits non-empty lines to `/.nyxara_history`, parses chaining/pipelines/redirections in Ring 3, and dispatches:
   - **Ring 3 parent builtins** (`cd`, `pwd`, `env`, `export`, `unset`, `alias`, `unalias`, `whoami`, `hostname`, `uname`, `true`, `false`, `exit`, `quit`).
   - **External Ring 3 ELFs** (`/bin/*`, any path containing `/`, `rhello`, `rstat`, `rhead`, `hello`, `demo`, `forktest`, NyxC programs, nested `nsh -c "..."`) via `fork()` + `pipe()` + `dup2()` + `execve()` + `waitpid()`.
   - **Kernel-hosted commands** (hardware, networking, NyxFS/VFS, Rich-Canvas widgets, filters) via `SYS_KERNEL_EXEC`. Piped or redirected commands still `fork()` and bridge FD 0/1 cleanly across Ring 0 ↔ Ring 3.

## Line Editing & Navigation Keybindings

| Shortcut / Key | Function | Description |
|---|---|---|
| **`Enter` / `Return`** | Submit | Executes the command line in the active buffer |
| **`Ctrl + C`** | Cancel | Discards current input line and prints `^C` on a fresh prompt |
| **`Ctrl + L`** | Clear Screen | Clears the console and redraws the prompt and active input |
| **`Ctrl + R`** | Reverse Search | Cycles backward through history matching the current buffer substring |
| **`Tab`** | Complete | Completes commands, aliases, `$VAR` names, `/bin` programs, or VFS filenames |
| **`Shift + Tab`** | Clear Selection | Clears active text selection without deleting characters |
| **`Left` / `Right`** | Move Cursor | Moves cursor by one character (clears selection) |
| **`Ctrl + Left` / `Ctrl + Right`** | Word Jump | Moves cursor backward or forward by word |
| **`Home` / `Ctrl + A`** | Line Start | Moves cursor to offset 0 |
| **`End` / `Ctrl + E`** | Line End | Moves cursor to the end of the line |
| **`Shift + Left` / `Right` / `Home` / `End`** | Select | Extends text selection range (replaced or deleted on edit) |
| **`Backspace`** | Delete Back | Deletes active selection or character before cursor |
| **`Delete` / `Ctrl + D`** | Delete Forward | Deletes active selection or character under cursor |
| **`Ctrl + W` / `Alt + Backspace`** | Kill Word Back | Deletes the word preceding the cursor |
| **`Alt + Delete`** | Kill Word Forward | Deletes the word following the cursor |
| **`Ctrl + K`** | Kill to End | Erases characters from cursor to end of line |
| **`Ctrl + U`** | Kill Line | Clears the entire current line buffer |
| **`Up` / `Down`** | History | Navigates command history while preserving any unsubmitted draft |
| **Mouse Left-Click** | Canvas / Cursor | Activates Rich-Canvas widgets or moves the input cursor to the clicked cell |

## Shell Language (`userland/sh/parser.rs` & `rust/src/shell_lang.rs`)

Both `/bin/nsh`'s zero-allocation parser (`userland/sh/parser.rs`) and the kernel fallback parser (`rust/src/shell_lang.rs`) support:
- **Quoting & Escapes**: Single quotes (`'...'`, literal), double quotes (`"..."`, expands `$VAR`/`$?`), and backslash escapes (`\`).
- **Variable Expansion**: `$VAR`, `${VAR}`, and `$?` (last exit code).
- **Aliases**: Alias expansion on the leading command word; quoting bypasses alias lookup.
- **Pipelines & Redirections**:
  - `cmd1 | cmd2`: In `/bin/nsh`, uses real POSIX `pipe()` + `fork()` + `dup2()` + `waitpid()` across Ring 3 ELFs and kernel-hosted commands (`SYS_KERNEL_EXEC` reads redirected/piped FD 0 and captures stdout into FD 1).
  - `>`, `>>`, `<`: Truncate output, append output, and redirect VFS file input via `open()` + `dup2()`.
- **Command Chaining**: `;` (always), `&&` (run if previous exit status `== 0`), `||` (run if previous exit status `!= 0`).
- **External ELF Resolution**: Commands containing `/` or resolved in `$PATH` (default `/bin`) execute as isolated Ring 3 ELF32 processes.
- **Non-interactive Subshells**: `/bin/nsh -c "<command>"` runs a command string and exits with its status.

## Persistent Command History

- **Capacity**: Holds up to 16 commands (`HISTORY_CAPACITY`).
- **VFS Persistence**: `/bin/nsh` loads from and saves to absolute `/.nyxara_history` via `open`/`read`/`write`/`close` syscalls so history stays unified across `cd`.
- **Duplicate Suppression**: Skips empty commands and consecutive identical entries.
