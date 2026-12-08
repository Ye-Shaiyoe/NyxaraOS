# Framebuffer Engine & Graphical Applications

Nyxara OS includes a 32-bit Linear Framebuffer (LFB) graphics engine (`rust/src/framebuffer.rs`), an embedded Terminus 8x16 bitmap font (`rust/src/font.rs`), a software mouse cursor sprite compositor, the [Unified Rich-Canvas Terminal](rich-canvas.md), and an interactive graphical drawing application (`paint`).

## Linear Framebuffer (LFB) Architecture

When booted into VBE graphics mode (`800x600` or `1024x768` at 32 bpp), video memory is treated as a continuous linear array of 32-bit TrueColor pixels:

- **Color Encoding**: `0x00RRGGBB` (8 bits per channel).
- **Pixel Offset Formula**:
  ```rust
  let offset = y * fb_pitch_words + x;
  ```
- **Catppuccin Mocha Palette**: Standard 16-color VGA indices map to Catppuccin Mocha TrueColor values (`COLOR_TABLE` / `framebuffer::palette`, e.g., Lavender `0xB4BEFE`, Sapphire `0x74C7EC`, Mauve `0xCBA6F7`, Text `0xCDD6F4`, Surface0 `0x181825`, Base `0x000000`).
- **Drawing Primitives**: `put_pixel`, `fill_rect`, `draw_rect_outline`, `draw_rounded_chip`, `draw_text_px`, `draw_text_transparent`, `draw_line`, `gradient_h_rect`, and `draw_banner_bg`.

## Embedded 8x16 Bitmap Font Engine

Text is rasterized into the graphical framebuffer via `rust/src/font.rs`:
- **Font Dimensions**: 8 pixels wide by 16 pixels high (`FONT_W = 8`, `FONT_H = 16`).
- **Glyph Bitmap**: 16 bytes per ASCII character (`FONT_GLYPHS` entries).
- **Grid Resolution**: `100x37` character cells at `800x600`, or `128x48` at `1024x768`.

## Mouse Pointer Sprite Compositor

To display a live graphical mouse cursor across both the shell canvas and `paint` without visual artifacts:
1. **Background Preservation**: Before drawing the `12x18` arrow sprite (`MOUSE_CURSOR_SPRITE`), underlying pixels are saved into `MOUSE_SAVED_BG`.
2. **Mouse-Safe Primitives**: Every framebuffer write primitive (`putchar`, `putchar_at`, `fill_rect`, `draw_line`, `gradient_h_rect`, `clear_screen_color`, `show_cursor`) calls `hide_mouse_cursor()` first so saved background buffers never overwrite freshly rendered content.
3. **Idle Redraw**: `render_mouse_cursor(x, y)` skips work if the cursor is already visible at `(x, y)` and otherwise restores the previous background and composites the sprite at the new coordinates.

## Interactive Drawing Application (`paint`)

The `paint` command provides real-time mouse sketching in the Linear Framebuffer:

- **Launch Command**: `paint`
- **Controls**:
  - **Left Mouse Click + Drag**: Draws a 3x3 colored brush stroke on the canvas, or clicks any of the 7 palette swatches in the top toolbar.
  - **Right Mouse Click**: Cycles forward through the 7 palette colors (`Red`, `Green`, `Yellow`, `Blue`, `Mauve`, `Text`, `Base`).
  - **Keys `1`–`7`**: Selects the corresponding palette color directly.
  - **`C` Key**: Clears the drawing canvas below the toolbar.
  - **`ESC` or `Q`**: Exits `paint`, clears the screen, and returns to the shell.
