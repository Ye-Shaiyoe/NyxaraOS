# Mesin Framebuffer & Aplikasi Grafis

Nyxara OS menyertakan mesin grafis Linear Framebuffer (LFB) 32-bit (`rust/src/framebuffer.rs`), font bitmap Terminus 8x16 tersemat (`rust/src/font.rs`), kompositor sprite kursor mouse perangkat lunak, [Unified Rich-Canvas Terminal](rich-canvas.md), dan aplikasi menggambar grafis interaktif (`paint`).

## Arsitektur Linear Framebuffer (LFB)

Saat di-boot ke mode grafis VBE (`800x600` atau `1024x768` pada 32 bpp), memori video diperlakukan sebagai array linear kontinu dari piksel TrueColor 32-bit:

- **Pengodean Warna**: `0x00RRGGBB` (8 bit per kanal).
- **Rumus Offset Piksel**:
  ```rust
  let offset = y * fb_pitch_words + x;
  ```
- **Palet Catppuccin Mocha**: Indeks VGA 16-warna standar dipetakan ke nilai TrueColor Catppuccin Mocha (`COLOR_TABLE` / `framebuffer::palette`, mis. Lavender `0xB4BEFE`, Sapphire `0x74C7EC`, Mauve `0xCBA6F7`, Text `0xCDD6F4`, Surface0 `0x181825`, Base `0x000000`).
- **Primitif Menggambar**: `put_pixel`, `fill_rect`, `draw_rect_outline`, `draw_rounded_chip`, `draw_text_px`, `draw_text_transparent`, `draw_line`, `gradient_h_rect`, dan `draw_banner_bg`.

## Mesin Font Bitmap 8x16 Tersemat

Teks dirasterisasi ke dalam framebuffer grafis melalui `rust/src/font.rs`:
- **Dimensi Font**: Lebar 8 piksel dan tinggi 16 piksel (`FONT_W = 8`, `FONT_H = 16`).
- **Bitmap Glyph**: 16 byte per karakter ASCII (entri `FONT_GLYPHS`).
- **Resolusi Grid**: `100x37` sel karakter pada `800x600`, atau `128x48` pada `1024x768`.

## Kompositor Sprite Penunjuk Mouse

Untuk menampilkan kursor mouse grafis secara langsung baik di kanvas shell maupun `paint` tanpa artefak visual:
1. **Penyimpanan Latar Belakang**: Sebelum menggambar sprite panah `12x18` (`MOUSE_CURSOR_SPRITE`), piksel di bawahnya disimpan ke dalam `MOUSE_SAVED_BG`.
2. **Primitif Aman-Mouse**: Setiap primitif penulisan framebuffer (`putchar`, `putchar_at`, `fill_rect`, `draw_line`, `gradient_h_rect`, `clear_screen_color`, `show_cursor`) memanggil `hide_mouse_cursor()` terlebih dahulu sehingga buffer latar belakang yang tersimpan tidak pernah menimpa konten yang baru dirender.
3. **Redraw Saat Idle**: `render_mouse_cursor(x, y)` melewati proses jika kursor sudah terlihat di `(x, y)` dan jika tidak, memulihkan latar belakang sebelumnya lalu menggabungkan (composite) sprite pada koordinat baru.

## Aplikasi Menggambar Interaktif (`paint`)

Perintah `paint` menyediakan fitur menggambar sketsa dengan mouse secara real-time di dalam Linear Framebuffer:

- **Perintah Peluncuran**: `paint`
- **Kontrol**:
  - **Klik Kiri Mouse + Seret**: Menggambar goresan kuas berwarna 3x3 di kanvas, atau mengklik salah satu dari 7 contoh warna (swatch) palet di bilah alat atas.
  - **Klik Kanan Mouse**: Beralih ke warna berikutnya dari 7 warna palet (`Red`, `Green`, `Yellow`, `Blue`, `Mauve`, `Text`, `Base`).
  - **Tombol `1`–`7`**: Memilih warna palet yang sesuai secara langsung.
  - **Tombol `C`**: Membersihkan kanvas gambar di bawah bilah alat.
  - **`ESC` atau `Q`**: Keluar dari `paint`, membersihkan layar, dan kembali ke shell.
