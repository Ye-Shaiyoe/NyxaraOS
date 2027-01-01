# Port I/O dan Logger Debug Serial

Komunikasi langsung dengan register chipset motherboard dan perangkat keras lawas pada arsitektur x86 dilakukan melalui port I/O khusus. Nyxara membungkus interaksi ini di dalam `hal/io.c` dan membangun konsol serial diagnostik yang tangguh di dalam `hal/serial.c`.

## Operasi Port I/O (`hal/io.c`)

Karena port I/O membutuhkan instruksi CPU berprivilese (`in`, `out`), HAL menyediakan wrapper inline assembly:

```c
// 8-bit Byte Transfer
void outb(uint16_t port, uint8_t val) {
    __asm__ volatile ("outb %0, %1" : : "a"(val), "Nd"(port));
}
uint8_t inb(uint16_t port) {
    uint8_t ret;
    __asm__ volatile ("inb %1, %0" : "=a"(ret) : "Nd"(port));
    return ret;
}

// 16-bit Word Transfer
void outw(uint16_t port, uint16_t val) {
    __asm__ volatile ("outw %0, %1" : : "a"(val), "Nd"(port));
}
uint16_t inw(uint16_t port) {
    uint16_t ret;
    __asm__ volatile ("inw %1, %0" : "=a"(ret) : "Nd"(port));
    return ret;
}

// 32-bit Dword Transfer
void outl(uint16_t port, uint32_t val) {
    __asm__ volatile ("outl %0, %1" : : "a"(val), "Nd"(port));
}
uint32_t inl(uint16_t port) {
    uint32_t ret;
    __asm__ volatile ("inl %1, %0" : "=a"(ret) : "Nd"(port));
    return ret;
}
```

### Primitif Kontrol CPU
- `cli()`: Menjalankan instruksi `cli` untuk menonaktifkan interupsi perangkat keras yang dapat di-mask (maskable).
- `sti()`: Menjalankan instruksi `sti` untuk mengaktifkan interupsi perangkat keras yang dapat di-mask.
- `hlt()`: Menjalankan instruksi `hlt` untuk menghentikan eksekusi CPU sementara hingga interupsi berikutnya tiba.
- `io_wait()`: Melakukan penulisan sembarang ke port `0x80` yang tidak digunakan untuk menambahkan jeda siklus singkat (~1–4 mikrodetik) guna sinkronisasi bus lawas yang lambat (misalnya selama pemetaan ulang PIC).

## Driver Serial UART 16550 (`hal/serial.c`)

Nyxara OS menggunakan COM1 (`0x3F8`) sebagai kanal utama debugging dan pencatatan log di luar jalur utama (out-of-band). Output serial dialirkan ke stdio QEMU atau disimpan ke `serial.log`.

### Offset Port untuk COM1 (`0x3F8`)
- `COM1 + 0` (`0x3F8`): Data Register (Transmit/Receive) atau Baud Divisor Low Byte (saat DLAB=1).
- `COM1 + 1` (`0x3F9`): Interrupt Enable Register atau Baud Divisor High Byte.
- `COM1 + 2` (`0x3FA`): FIFO Control Register (FCR).
- `COM1 + 3` (`0x3FB`): Line Control Register (LCR). Bit 7 adalah DLAB (Divisor Latch Access Bit).
- `COM1 + 4` (`0x3FC`): Modem Control Register (MCR).
- `COM1 + 5` (`0x3FD`): Line Status Register (LSR). Bit 5 menandakan Transmit Empty.

### Urutan Inisialisasi (`serial_init`)
```c
int serial_init(void) {
    outb(COM1_PORT + 1, 0x00);    // Disable interrupts
    outb(COM1_PORT + 3, 0x80);    // Enable DLAB
    outb(COM1_PORT + 0, 0x03);    // Set divisor to 3 (115200 / 3 = 38400 baud)
    outb(COM1_PORT + 1, 0x00);
    outb(COM1_PORT + 3, 0x03);    // 8 bits, no parity, 1 stop bit (8N1)
    outb(COM1_PORT + 2, 0xC7);    // Enable FIFO, clear RX/TX, 14-byte threshold
    outb(COM1_PORT + 4, 0x0B);    // Enable IRQs, set RTS/DSR
    return 0;
}
```

### Fungsi Output
- `serial_putchar(char c)`: Menunggu `LSR & 0x20` (Transmitter Holding Register Empty) sebelum menulis byte.
- `serial_puts(const char* str)`: Menampilkan string berakhiran null (null-terminated) dan secara otomatis mengonversi `\n` menjadi `\r\n`.
- `serial_puthex(uint32_t val)`: Mencetak nilai heksadesimal 32-bit dengan prefiks `0x`.
- `serial_puthex16(uint16_t val)` & `serial_puthex8(uint8_t val)`.
- `serial_putdec(uint32_t val)`: Mengonversi dan mencetak bilangan bulat desimal tak bertanda (unsigned).
