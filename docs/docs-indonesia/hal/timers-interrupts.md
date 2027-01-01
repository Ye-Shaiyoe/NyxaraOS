# Timer, Tick Penjadwalan, dan Real-Time Clock

Penghitungan waktu yang akurat di Nyxara OS bergantung pada dua subsistem perangkat keras terpisah: Programmable Interval Timer (PIT 8254) untuk tick CPU berpresisi tinggi dan jeda sleep, serta Real-Time Clock (RTC/CMOS) untuk tanggal kalender dan waktu jam dinding (wall-clock) yang persisten.

## Programmable Interval Timer (PIT 8254)

Driver PIT (`hal/timer.c`) menggerakkan IRQ 0 (Vektor 32) pada frekuensi 100 Hz (1 tick per 10 milidetik).

### Arsitektur Perangkat Keras
- **Frekuensi Osilator Dasar**: `1,193,182 Hz`.
- **Kanal Operasi**: Kanal 0 (terhubung ke PIC IRQ 0).
- **Port Kontrol Mode**: `0x43`.
- **Port Data Kanal 0**: `0x40`.

### Konfigurasi (`timer_init`)
```c
void timer_init(uint32_t freq) {
    if (freq == 0) freq = 100;
    isr_register_handler(32, timer_callback);

    uint32_t divisor = 1193182 / freq;

    // Command 0x36: Channel 0, Access Mode Lobeyte/Hibyte, Mode 3 (Square Wave)
    outb(0x43, 0x36);
    outb(0x40, (uint8_t)(divisor & 0xFF));
    outb(0x40, (uint8_t)((divisor >> 8) & 0xFF));
}
```

### API Pelacakan Waktu
- `timer_get_ticks()`: Mengembalikan penghitung tick 32-bit mentah yang dinaikkan setiap IRQ 0.
- `timer_get_uptime_seconds()`: Mengembalikan uptime dalam satuan detik bulat (`ticks / 100`).
- `timer_get_uptime_ms()`: Mengembalikan uptime dalam milidetik (`(ticks * 1000) / 100`).
- `timer_sleep_ms(uint32_t ms)`: Menghentikan CPU sementara menggunakan instruksi `hlt` di dalam loop evaluasi tick hingga durasi yang ditentukan tercapai, sehingga mencegah tingginya penggunaan CPU selama sleep.

## Real-Time Clock (RTC / CMOS)

Driver RTC (`hal/rtc.c`) membaca register CMOS berdaya baterai untuk menyediakan tanggal dan waktu jam dinding (perintah shell `date` dan `time`).

### Tata Letak Register Perangkat Keras
Diakses melalui Index Address Port `0x70` dan Data Port `0x71`:

| Indeks Register | Fungsi | Deskripsi |
|---|---|---|
| `0x00` | Detik | Rentang 00–59 |
| `0x02` | Menit | Rentang 00–59 |
| `0x04` | Jam | Rentang 00–23 (atau 01–12 dengan flag AM/PM) |
| `0x07` | Tanggal (Hari dalam Bulan) | Rentang 01–31 |
| `0x08` | Bulan | Rentang 01–12 |
| `0x09` | Tahun | Dua digit terakhir (00–99) |
| `0x32` | Abad | Digit abad (misalnya 20) |
| `0x0A` | Status Register A | Bit 7 adalah Update-In-Progress (UIP) |
| `0x0B` | Status Register B | Bit 1 (mode 24 jam), Bit 2 (format Binary vs BCD) |

### Proteksi Non-Maskable Interrupt (NMI)
Bit 7 pada port `0x70` mengendalikan penonaktifan NMI:
```c
static uint8_t cmos_read(uint8_t reg) {
    outb(CMOS_ADDRESS_PORT, (uint8_t)(0x80 | reg)); // Set bit 7 to disable NMI
    return inb(CMOS_DATA_PORT);
}
```

### Dekode BCD dan Sinkronisasi
1. **Menunggu Siap**: Membaca Status Register A untuk memastikan Bit 7 (`UIP`) bernilai nol sebelum mengambil nilai, guna menghindari pembacaan kondisi register saat sedang diperbarui.
2. **Konversi Binary Coded Decimal (BCD)**: Jika Bit 2 pada Status Register B menandakan pengodean BCD, nilai didekode:
   ```c
   uint8_t bcd_to_bin(uint8_t bcd) {
       return (uint8_t)(((bcd >> 4) * 10) + (bcd & 0x0F));
   }
   ```
3. **Perhitungan Abad**: Menggabungkan register abad (`0x32`) dengan tahun (`0x09`). Jika register abad tidak tersedia atau bernilai 0, default yang digunakan adalah `2000 + year`.
