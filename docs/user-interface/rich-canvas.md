# Unified Rich-Canvas Terminal

Nyxara OS features a **Unified Rich-Canvas Terminal** (`rust/src/canvas.rs`, `rust/src/canvas_core.rs`) that fuses a classic command-line stream with TrueColor inline graphics, charts, pixel buffers, and live PS/2 mouse interactivity—without separating CLI and GUI into two disconnected worlds.

## Why It Differs from Linux TTY and Windows Console

- **Single Kernel Framebuffer Stream**: Unlike POSIX TTY/PTY streams (which serialize raw ANSI byte sequences and require hacks like Sixel) or Windows Console/GDI separation, Nyxara's shell writes directly to the 32-bit VBE Linear Framebuffer alongside `FONT_8X16` glyphs.
- **Scroll-Synchronized Hitboxes**: Every interactive widget emitted into the terminal stream registers its bounding box in `HitboxRegistry` (`rust/src/canvas_core.rs`). When `framebuffer::scroll_up_one()` shifts screen pixels up by `FONT_H` (16 px), all registered hitboxes automatically shift upward by 16 px and evict off-screen widgets (`y + h <= 0`).
- **Pipeline-Safe Dual Mode**: When output is captured by a shell pipe (`|`), redirected (`>`, `>>`), toggled off (`canvas off`), or running in 80x25 VGA text mode, commands automatically fall back to plain ASCII output.

---

## Core Capabilities

### 1. Live Mouse Interactivity in the Shell
While waiting at the shell prompt (`rust/src/shell.rs`), PS/2 mouse packets (IRQ 12) update the pointer overlay and canvas hitboxes in real time:
- **Hover Highlighting**: `HitboxRegistry::update_hover()` detects pointer entry/exit transitions and redraws only the affected widget borders (`border_color` vs `hover_border`).
- **Left-Click Actions**: Clicking an interactive chip or button executes its bound `WidgetAction::RunCommand(...)` directly from the terminal (echoed as `[canvas] <command>`) or populates the line editor (`WidgetAction::FillCommand(...)`).
- **Right-Click Inspection**: File chips bind secondary actions (e.g., opening `hex <path>` or `stat <path>`).
- **Click-to-Position Prompt Cursor**: Left-clicking anywhere along the active command input line moves the `LineEditor` cursor to the clicked character cell (`LineEditor::set_cursor()`).

### 2. Rich Inline Command Outputs
When `canvas::is_rich_enabled()` is active:
- **`ls`**: Renders directories (`[DIR]`), executables (`[ELF]`), and regular files (`[FILE]`) as wrapping rounded chips with size badges. Left-click opens directories (`cd <path> && ls`), runs ELF binaries (`run <path>`), or opens files in `mway`; right-click inspects with `hex` or `stat`. Pass `ls -p` or `ls -1` for plain text output.
- **`free` / `meminfo`**: Renders inline PMM Physical Memory and Kernel Heap usage gauge bars (including a yellow peak-allocation marker tick) plus a clickable `[Run VMM Self-Test]` chip.
- **`ps`**: Renders per-task rounded cards with color-coded state labels (`running`, `ready`, `sleep`, `zombie`) and relative CPU tick bars.

### 3. Inline Canvas Widgets (`canvas` & `hex`)

| Command | Description |
|---|---|
| `canvas` / `canvas status` | Display active framebuffer dimensions, rich-mode state, live hitbox count, and quick-launch chips. |
| `canvas demo` | Render the full showcase: gradient banner, PMM/Heap gauges, telemetry bar chart, waveform sparkline, 64x64 inline pixel emblem, and interactive action chips. |
| `canvas on` / `canvas off` | Enable or disable rich inline widget rendering for shell commands. |
| `canvas palette` | Display 16 clickable Catppuccin/VGA color swatch chips (`color <idx> 0`). |
| `canvas chart <k:v ...>` | Render an inline TrueColor vertical bar chart (e.g. `canvas chart Boot:12 Heap:45 Net:64`). |
| `canvas hex <file> [off]` / `hex <file> [off]` | Open an inline byte-class color-coded hex + ASCII inspector (`256B` per page) with clickable `[Prev]`, `[Next]`, and `[Open in mway]` buttons. |
| `canvas img <file.ppm>` | Parse and render Netpbm `P3` (ASCII) or `P6` (binary) RGB images inline in the terminal stream, scaled proportionally to fit. |
| `canvas clear` | Clear all active widget hitboxes without clearing terminal text. |

---

## Architecture & Pixel Primitives

### `rust/src/framebuffer.rs`
To keep text, widgets, and the software mouse sprite artifact-free:
- Drawing primitives (`clear_screen_color`, `fill_rect`, `putchar`, `putchar_at`, `gradient_h_rect`, `draw_rect_outline`, `draw_rounded_chip`, `draw_text_px`, `draw_text_transparent`, `draw_line`, `hide_cursor`, `show_cursor`) call `hide_mouse_cursor()` before modifying video memory so `MOUSE_SAVED_BG` never restores stale pixels over newly drawn content.
- `scroll_up_one()` invokes `canvas::on_scroll_up(FONT_H)` and `clear_screen_color()` invokes `canvas::on_clear()`.

### `rust/src/canvas_core.rs`
Pure `#![no_std]` logic decoupled from hardware pointers and host-tested via `make test-canvas` (`tests/canvas_test.rs`):
- `HitboxRegistry`: Bounded widget store (`MAX_HITBOX_WIDGETS = 128`) handling scroll shifting, off-screen eviction, reverse-order hit-testing, and hover transition detection.
- `parse_ppm()`: Validates Netpbm `P3`/`P6` headers, strips `#` comments, enforces `MAX_PPM_PIXELS` (`512 * 512`), and produces `0x00RRGGBB` pixel arrays.
- `parse_chart_args()` & `classify_byte()`: Input parsing and byte-class categorization (`Null`, `Whitespace`, `Printable`, `Control`) for the hex inspector.
