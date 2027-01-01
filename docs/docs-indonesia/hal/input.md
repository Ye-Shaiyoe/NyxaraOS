# Driver Keyboard dan Mouse PS/2

Nyxara OS berinteraksi dengan perangkat keras input pengguna melalui kontroler PS/2 standar Intel 8042 menggunakan Port `0x60` (Data) dan Port `0x64` (Status/Command).

## Driver Keyboard PS/2 (`hal/keyboard.c`)

Driver keyboard menangani IRQ 1 (Vektor 33), mendekode kode make dan break dari Scancode Set 1, lalu memasukkannya ke dalam ring buffer melingkar.

### Arsitektur Ring Buffer
```c
#define KEYBOARD_BUFFER_SIZE 256
static volatile uint16_t key_buffer[KEYBOARD_BUFFER_SIZE];
static volatile uint32_t buf_head = 0;
static volatile uint32_t buf_tail = 0;
```
- Operasi push dan pop yang non-blocking mencegah hilangnya penekanan tombol saat beban kerja CPU tinggi.
- Ekstraksi karakter: `keyboard_getchar()` memblokir atau melakukan polling hingga `buf_head != buf_tail`.

### Dekode Scancode & Modifier
- **Kode Make** (`< 0x80`): Memicu aksi penekanan tombol.
- **Kode Break** (`>= 0x80`): Tombol dilepaskan (kode make + `0x80`).
- **Pelacakan Modifier**:
  - `Shift` (Kiri `0x2A`, Kanan `0x36`) beralih antara tabel `kbd_us_lower` dan `kbd_us_upper`.
  - `Caps Lock` (`0x3A`) mengaktifkan/menonaktifkan huruf kapital untuk karakter alfabet.
  - `Ctrl` (Kiri `0x1D`) dan `Alt` (Kiri `0x38`) menghasilkan kode kontrol (misalnya Ctrl+S = `0x13`, Ctrl+Q = `0x11`).
- **Scancode Ekstensi (Prefiks `0xE0`)**:
  - Panah kursor: Atas (`0xE048`), Bawah (`0xE050`), Kiri (`0xE04B`), Kanan (`0xE04D`).
  - Navigasi: Home (`0xE047`), End (`0xE04F`), Page Up (`0xE049`), Page Down (`0xE051`), Delete (`0xE053`).

## Driver Mouse PS/2 (`hal/mouse.c`)

Driver mouse menangani IRQ 12 (Vektor 44) dan berkomunikasi dengan perangkat PS/2 tambahan (auxiliary).

### Inisialisasi Perangkat Keras
1. Aktifkan port mouse auxiliary: tulis `0xA8` ke port `0x64`.
2. Aktifkan IRQ 12 mouse pada byte konfigurasi kontroler 8042 (baca byte melalui `0x20`, lakukan bitwise OR dengan `0x02`, tulis kembali melalui `0x60`).
3. Reset ke pengaturan default: kirim perintah `0xF6` ke mouse melalui port `0xD4`.
4. Aktifkan streaming paket: kirim perintah `0xF4` ke mouse.

### Parsing Paket (Protokol Streaming 3-Byte)
Setiap pergerakan atau penekanan tombol menghasilkan aliran data 3 byte:

```
Byte 0: [ Y_Ovf | X_Ovf | Y_Sign | X_Sign | 1 | MidBtn | RightBtn | LeftBtn ]
Byte 1: [                 X Movement Delta (8-bit)                           ]
Byte 2: [                 Y Movement Delta (8-bit)                           ]
```

- **Pemeriksaan Sinkronisasi**: Byte 0 wajib memiliki Bit 3 bernilai 1 (`!(b & 0x08)`). Jika tidak sesuai, indeks paket direset ke 0 untuk menyinkronkan ulang aliran data.
- **Ekstensi Tanda (Sign Extension)**:
  ```c
  int32_t dx = (int32_t)packet[1];
  int32_t dy = (int32_t)packet[2];

  if (packet[0] & 0x10) dx |= 0xFFFFFF00; // Sign-extend X
  if (packet[0] & 0x20) dy |= 0xFFFFFF00; // Sign-extend Y
  ```
- **Pelacakan & Pembatasan Koordinat**:
  - Posisi diperbarui dengan `mouse_x += dx` dan `mouse_y -= dy` (membalik delta Y agar sesuai dengan koordinat ruang layar).
  - Dibatasi (clamp) dalam rentang `[0, mouse_max_x]` dan `[0, mouse_max_y]`.

### API C yang Diekspor
- `mouse_init()`: Mengonfigurasi kontroler PS/2 dan mengaktifkan IRQ 12.
- `mouse_get_x()` & `mouse_get_y()`: Mengembalikan koordinat kursor saat ini.
- `mouse_get_buttons()`: Mengembalikan bitmask tombol (`0x01` Kiri, `0x02` Kanan, `0x04` Tengah).
- `mouse_set_bounds(int32_t max_x, int32_t max_y)`: Menetapkan batas resolusi layar.
