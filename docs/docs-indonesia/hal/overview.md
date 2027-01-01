# Gambaran Umum Hardware Abstraction Layer (HAL)

Hardware Abstraction Layer (HAL) menyediakan antarmuka yang bersih dan portabel antara perangkat keras x86 mentah dengan subsistem sistem operasi tingkat tinggi. Lapisan ini diimplementasikan dalam bahasa C freestanding (`hal/*.c`) dengan deklarasi header di `hal/*.h`, yang disatukan di bawah `hal/hal.h`.

## Prinsip Desain

1. **Lingkungan Freestanding**
   - Dikompilasi dengan `-ffreestanding -nostdlib -nostdinc -m32 -fno-pie -fno-stack-protector`.
   - Tidak bergantung pada pustaka runtime eksternal, glibc, atau header sistem host.
   - Semua tipe primitif standar (`uint8_t`, `uint16_t`, `uint32_t`, `uint64_t`, `size_t`, `ssize_t`) didefinisikan secara eksplisit di `hal/types.h`.

2. **Header Utama Terpadu (`hal/hal.h`)**
   Menyertakan seluruh definisi subsistem perangkat keras:
   ```c
   #include "io.h"
   #include "vga.h"
   #include "gdt.h"
   #include "idt.h"
   #include "isr.h"
   #include "timer.h"
   #include "keyboard.h"
   #include "serial.h"
   #include "pci.h"
   #include "rtl8139.h"
   #include "rtc.h"
   #include "fb.h"
   #include "mouse.h"
   ```

3. **Primitif Memori dan String Freestanding (`hal/string.c`)**
   Menyediakan implementasi tanpa dependensi untuk fungsi memori esensial dengan optimasi penyelarasan word 32-bit:
   - `void* memset(void* dest, int val, size_t count)`: Dioptimalkan dengan penulisan word 4-byte saat alamat selaras.
   - `void* memcpy(void* dest, const void* src, size_t count)`: Penyalinan blok ganda selaras 32-bit.
   - `void* memmove(void* dest, const void* src, size_t count)`: Pemindahan memori yang aman terhadap tumpang tindih (overlap-safe).
   - `int memcmp(const void* s1, const void* s2, size_t count)` & `int bcmp(...)`.
   - `size_t strlen(const char* str)`.
   - `int strcmp(const char* s1, const char* s2)` & `int strncmp(...)`.

## Kontrak Informasi Boot (`boot_info_t`)

Bootloader meneruskan properti tampilan yang terdeteksi ke HAL melalui struktur packed yang dialokasikan pada alamat fisik `0x9000`:

```c
typedef struct {
    uint32_t magic;               // Must equal 0x414B5259 ("AKRY")
    uint32_t phys_base_ptr;       // 32-bit physical address of Linear Framebuffer
    uint16_t x_resolution;        // Horizontal resolution (e.g., 800 or 1024)
    uint16_t y_resolution;        // Vertical resolution (e.g., 600 or 768)
    uint16_t bytes_per_scanline;  // Stride (e.g., 800 * 4 = 3200 bytes)
    uint8_t  bits_per_pixel;      // Color depth (e.g., 32 bpp TrueColor)
    uint8_t  is_active;           // 1 if VBE mode was successfully initialized
} __attribute__((packed)) boot_info_t;
```

## Urutan Inisialisasi (`hal_init`)

Urutan inisialisasi di `kernel/kmain.c` dijalankan secara berurutan ketat untuk menjamin penanganan interupsi yang stabil:

1. `gdt_init()`: Menyiapkan tabel deskriptor dan Task State Segment.
2. `idt_init()`: Mengisi 256 interrupt gate dan memetakan ulang PIC 8259.
3. `fb_init(boot_info)`: Menginisialisasi framebuffer grafis, atau beralih ke `vga_init()` sebagai fallback.
4. `serial_init()`: Menginisialisasi UART COM1 untuk pencatatan log diagnostik.
5. `timer_init(100)`: Mengatur timer PIT ke 100 Hz (10 ms per tick).
6. `keyboard_init()`: Mengaktifkan IRQ 1 keyboard PS/2 dengan ring buffer.
7. `mouse_init()`: Mengaktifkan mode streaming IRQ 12 mouse PS/2.
8. `pci_init()` & `rtl8139_init()`: Menemukan kartu jaringan di bus PCI dan mengonfigurasi buffer.
9. `rtc_init()`: Menginisialisasi real-time clock CMOS.
10. `sti()`: Mengaktifkan interupsi perangkat keras.
