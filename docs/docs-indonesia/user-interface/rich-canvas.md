# Unified Rich-Canvas Terminal

Nyxara OS memiliki **Unified Rich-Canvas Terminal** (`rust/src/canvas.rs`, `rust/src/canvas_core.rs`) yang menggabungkan aliran baris perintah (command-line) klasik dengan grafis TrueColor inline, diagram, buffer piksel, dan interaktivitas mouse PS/2 secara langsung—tanpa memisahkan CLI dan GUI menjadi dua dunia yang terputus.

## Mengapa Berbeda dari Linux TTY dan Windows Console

- **Aliran Framebuffer Kernel Tunggal**: Berbeda dari aliran TTY/PTY POSIX (yang menserialisasi urutan byte ANSI mentah dan memerlukan trik seperti Sixel) atau pemisahan Windows Console/GDI, shell Nyxara menulis langsung ke VBE Linear Framebuffer 32-bit berdampingan dengan glyph `FONT_8X16`.
- **Hitbox Tersinkronisasi Gulir (Scroll)**: Setiap widget interaktif yang ditampilkan ke dalam aliran terminal mendaftarkan kotak pembatasnya di `HitboxRegistry` (`rust/src/canvas_core.rs`). Saat `framebuffer::scroll_up_one()` menggeser piksel layar ke atas sebesar `FONT_H` (16 px), semua hitbox terdaftar otomatis bergeser ke atas 16 px dan membuang widget yang sudah keluar layar (`y + h <= 0`).
- **Mode Ganda Aman-Pipeline**: Saat output ditangkap oleh pipe shell (`|`), dialihkan (`>`, `>>`), dinonaktifkan (`canvas off`), atau berjalan dalam mode teks VGA 80x25, perintah secara otomatis kembali ke output ASCII biasa.

---

## Kemampuan Utama

### 1. Interaktivitas Mouse Langsung di Shell
Saat menunggu di prompt shell (`rust/src/shell.rs`), paket mouse PS/2 (IRQ 12) memperbarui overlay penunjuk dan hitbox kanvas secara real-time:
- **Sorotan Hover**: `HitboxRegistry::update_hover()` mendeteksi transisi masuk/keluar penunjuk dan hanya menggambar ulang bingkai widget yang terdampak (`border_color` vs `hover_border`).
- **Aksi Klik Kiri**: Mengklik chip atau tombol interaktif langsung menjalankan `WidgetAction::RunCommand(...)` yang terikat dari terminal (ditampilkan sebagai `[canvas] <command>`) atau mengisi editor baris (`WidgetAction::FillCommand(...)`).
- **Inspeksi Klik Kanan**: Chip file mengikat aksi sekunder (misalnya membuka `hex <path>` atau `stat <path>`).
- **Klik untuk Memosisikan Kursor Prompt**: Klik kiri di mana saja sepanjang baris input perintah aktif memindahkan kursor `LineEditor` ke sel karakter yang diklik (`LineEditor::set_cursor()`).

### 2. Output Perintah Inline Kaya
Saat `canvas::is_rich_enabled()` aktif:
- **`ls`**: Merender direktori (`[DIR]`), file eksekusi (`[ELF]`), dan file biasa (`[FILE]`) sebagai chip membulat yang dapat membungkus baris (wrapping) beserta lencana ukuran. Klik kiri membuka direktori (`cd <path> && ls`), menjalankan biner ELF (`run <path>`), atau membuka file di `mway`; klik kanan memeriksa dengan `hex` atau `stat`. Gunakan `ls -p` atau `ls -1` untuk output teks biasa.
- **`free` / `meminfo`**: Merender bilah pengukur penggunaan PMM Physical Memory dan Kernel Heap secara inline (termasuk tanda penanda kuning untuk alokasi puncak) ditambah chip `[Run VMM Self-Test]` yang dapat diklik.
- **`ps`**: Merender kartu membulat per tugas dengan label status berkode warna (`running`, `ready`, `sleep`, `zombie`) dan bilah tick CPU relatif.

### 3. Widget Kanvas Inline (`canvas` & `hex`)

| Perintah | Deskripsi |
|---|---|
| `canvas` / `canvas status` | Menampilkan dimensi framebuffer aktif, status mode rich, jumlah hitbox aktif, dan chip peluncuran cepat. |
| `canvas demo` | Merender demonstrasi lengkap: banner gradasi, pengukur PMM/Heap, diagram batang telemetri, sparkline gelombang, emblem piksel inline 64x64, dan chip aksi interaktif. |
| `canvas on` / `canvas off` | Mengaktifkan atau menonaktifkan rendering widget inline kaya untuk perintah shell. |
| `canvas palette` | Menampilkan 16 chip contoh warna Catppuccin/VGA yang dapat diklik (`color <idx> 0`). |
| `canvas chart <k:v ...>` | Merender diagram batang vertikal TrueColor inline (mis. `canvas chart Boot:12 Heap:45 Net:64`). |
| `canvas hex <file> [off]` / `hex <file> [off]` | Membuka inspektor hex + ASCII berkode warna kelas byte secara inline (`256B` per halaman) dengan tombol `[Prev]`, `[Next]`, dan `[Open in mway]` yang dapat diklik. |
| `canvas img <file.ppm>` | Menguraikan dan merender gambar RGB Netpbm `P3` (ASCII) atau `P6` (biner) secara inline di aliran terminal, diskalakan secara proporsional agar pas. |
| `canvas clear` | Membersihkan seluruh hitbox widget aktif tanpa menghapus teks terminal. |

---

## Arsitektur & Primitif Piksel

### `rust/src/framebuffer.rs`
Untuk menjaga teks, widget, dan sprite mouse perangkat lunak bebas dari artefak:
- Primitif menggambar (`clear_screen_color`, `fill_rect`, `putchar`, `putchar_at`, `gradient_h_rect`, `draw_rect_outline`, `draw_rounded_chip`, `draw_text_px`, `draw_text_transparent`, `draw_line`, `hide_cursor`, `show_cursor`) memanggil `hide_mouse_cursor()` sebelum memodifikasi memori video agar `MOUSE_SAVED_BG` tidak pernah memulihkan piksel lama di atas konten yang baru digambar.
- `scroll_up_one()` memanggil `canvas::on_scroll_up(FONT_H)` dan `clear_screen_color()` memanggil `canvas::on_clear()`.

### `rust/src/canvas_core.rs`
Logika `#![no_std]` murni yang dipisahkan dari pointer perangkat keras dan diuji di host melalui `make test-canvas` (`tests/canvas_test.rs`):
- `HitboxRegistry`: Penyimpanan widget terbatas (`MAX_HITBOX_WIDGETS = 128`) yang menangani pergeseran gulir, pembuangan widget di luar layar, hit-testing urutan terbalik, dan deteksi transisi hover.
- `parse_ppm()`: Memvalidasi header Netpbm `P3`/`P6`, menghapus komentar `#`, memberlakukan batas `MAX_PPM_PIXELS` (`512 * 512`), dan menghasilkan array piksel `0x00RRGGBB`.
- `parse_chart_args()` & `classify_byte()`: Penguraian input dan kategorisasi kelas byte (`Null`, `Whitespace`, `Printable`, `Control`) untuk inspektor hex.
