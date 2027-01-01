# Driver Video: Konsol Teks VGA dan Framebuffer VBE

Nyxara OS memiliki dukungan tampilan mode ganda: mode teks VGA sel-karakter standar 80×25 (`0xB8000`) dan mode grafis VBE 32-bit Linear Framebuffer (LFB) beresolusi tinggi.

## Konsol Mode Teks VGA (`hal/vga.c`)

Saat grafis VBE dinonaktifkan atau tidak tersedia, sistem secara default menggunakan mode teks VGA lawas (80 kolom × 25 baris).

### Buffer Memori Perangkat Keras
- **Alamat Fisik Dasar**: `0x000B8000`.
- **Dimensi**: 80 kolom × 25 baris = 2.000 sel karakter (4.000 byte).
- **Struktur Sel**: Word 16-bit yang berisi kode karakter ASCII 8-bit dan byte atribut warna 8-bit:
  ```
  Bit 15..12: Background Color (0..15)
  Bit 11..8:  Foreground Color (0..15)
  Bit 7..0:   ASCII Character Code
  ```

### Palet Warna (16 Warna Standar CGA/VGA)
```c
typedef enum {
    VGA_COLOR_BLACK = 0,
    VGA_COLOR_BLUE = 1,
    VGA_COLOR_GREEN = 2,
    VGA_COLOR_CYAN = 3,
    VGA_COLOR_RED = 4,
    VGA_COLOR_MAGENTA = 5,
    VGA_COLOR_BROWN = 6,
    VGA_COLOR_LIGHT_GREY = 7,
    VGA_COLOR_DARK_GREY = 8,
    VGA_COLOR_LIGHT_BLUE = 9,
    VGA_COLOR_LIGHT_GREEN = 10,
    VGA_COLOR_LIGHT_CYAN = 11,
    VGA_COLOR_LIGHT_RED = 12,
    VGA_COLOR_LIGHT_MAGENTA = 13,
    VGA_COLOR_LIGHT_BROWN = 14,
    VGA_COLOR_WHITE = 15,
} vga_color_t;
```

### Kursor Perangkat Keras CRT Controller
Kursor berkedip perangkat keras dikendalikan melalui port CRT Controller `0x3D4` (Index) dan `0x3D5` (Data):
```c
void vga_update_cursor(void) {
    uint16_t pos = (uint16_t)(cursor_row * VGA_WIDTH + cursor_col);
    outb(0x3D4, 0x0F);                  // Cursor Location Low Register
    outb(0x3D5, (uint8_t)(pos & 0xFF));
    outb(0x3D4, 0x0E);                  // Cursor Location High Register
    outb(0x3D5, (uint8_t)((pos >> 8) & 0xFF));
}
```

### Mesin Pengguliran (Scrolling)
Saat `cursor_row` melebihi baris 24, `vga_scroll()` menggeser baris 1..24 ke atas sebanyak 80 sel menggunakan penyalinan memori dan membersihkan baris 24 dengan karakter spasi.

## Antarmuka VBE Linear Framebuffer (LFB) (`hal/fb.c`)

Saat mode VBE `0x143` (800×600) atau `0x144` (1024×768) berhasil dinegosiasikan selama boot:
1. `fb_init(boot_info)` memvalidasi tanda tangan magic `0x414B5259` dan flag `is_graphical`.
2. Alamat fisik framebuffer (`phys_base_ptr`) disimpan.
3. Lapisan yang lebih tinggi di Rust (`rust/src/framebuffer.rs`) memetakan dan merender piksel TrueColor 32-bpp secara langsung (ARGB `0x00RRGGBB`).
4. Jika inisialisasi gagal, `fb_active` tetap bernilai 0, memicu fallback otomatis ke `vga_init()`.
