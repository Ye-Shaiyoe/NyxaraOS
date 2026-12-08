# Interactive Shell Subsystem

The Nyxara interactive shell (`rust/src/shell.rs`, `rust/src/shell_lang.rs`, `rust/src/line_editor.rs`, `rust/src/commands/`) provides a Unix-like console environment featuring persistent command history, Emacs/Readline line editing, selection, tab completion, reverse history search, pipelines, I/O redirection, environment variables, aliases, and Unified Rich-Canvas mouse interaction.

## Architecture

The shell runs in a continuous Read-Eval-Print Loop (REPL) inside `shell::run_shell()`:

1. Initializes environment defaults (`commands::init_shell()`) and loads `.nyxara_history` from the VFS.
2. Renders the dynamic prompt: `nyxara <cwd> > ` (with `[<status>] > ` in Light Red when the previous command returned a non-zero exit code).
3. Polls PS/2 keyboard input (`keyboard_getchar()`), network RX (`net::poll()`), and—when the VBE Linear Framebuffer is active—PS/2 mouse hover/clicks (`poll_canvas_mouse()`), sleeping with `hlt` while idle.
4. Updates `LineEditor` (`MAX_LINE_LEN = 70`) and redraws modified cells or selection highlights.
5. On `Enter`, commits non-empty lines to persistent history (`.nyxara_history`) and passes the input to `commands::handle_command()`.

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

## Shell Language (`rust/src/shell_lang.rs`)

`ShellState` parses and expands command lines before dispatch:
- **Quoting & Escapes**: Single quotes (`'...'`, literal), double quotes (`"..."`, expands `$VAR`/`$?`), backslash escapes (`\`), and `#` comments.
- **Variable & Tilde Expansion**: `$VAR`, `${VAR}`, `$?` (last exit code), and `~` / `~/...` (`HOME`, defaulting to `/`).
- **Aliases**: Recursive alias expansion with cycle protection; quoting a command (e.g. `'ls'`) bypasses alias lookup.
- **Pipelines & Redirections**:
  - `cmd1 | cmd2`: Captures stdout via `vga::begin_capture()` / `end_capture()` (used by both kernel `print!` and `SYS_WRITE` on fd 1/2) and feeds it into `PIPE_STDIN` (`SYS_READ` on fd 0 and filter builtins).
  - `>`, `>>`, `<`: Truncate output, append output, and redirect VFS file input into command stdin.
- **Command Chaining**: `;` (always), `&&` (run if previous exit status `== 0`), `||` (run if previous exit status `!= 0`).
- **External ELF Resolution**: Unrecognized commands are searched in `$PATH` (default `/bin`) and executed as Ring 3 ELF32 processes (`sys::run_elf_binary()`).

## Persistent Command History

- **Capacity**: Holds up to 16 commands (`HISTORY_CAPACITY`) in `CommandHistory`.
- **VFS Persistence**: Loaded from and saved to `.nyxara_history`.
- **Duplicate Suppression**: Skips empty commands and consecutive identical entries.
