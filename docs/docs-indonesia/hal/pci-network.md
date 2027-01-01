# Bus PCI & Antarmuka Jaringan Realtek RTL8139

Nyxara OS menyertakan enumerasi bus PCI penuh serta driver khusus untuk kontroler Realtek RTL8139 Fast Ethernet (10/100 Mbps), memungkinkan jaringan bare-metal maupun tervirtualisasi.

## Mekanisme Konfigurasi PCI (`hal/pci.c`)

Perangkat PCI diakses melalui Configuration Mechanism #1 x86 menggunakan dua port I/O 32-bit:
- **`0x0CF8` (`PCI_CONFIG_ADDRESS`)**: Menentukan Bus, Device (Slot), Function, dan Offset Register.
- **`0x0CFC` (`PCI_CONFIG_DATA`)**: Membaca atau menulis register 32-bit yang dipilih.

### Pengodean Alamat
```
Bit 31:     Enable Configuration Space Access (must be 1)
Bits 30-24: Reserved (0)
Bits 23-16: PCI Bus Number (0..255)
Bits 15-11: Device / Slot Number (0..31)
Bits 10-8:  Function Number (0..7)
Bits 7-2:   Register Offset (aligned to 4 bytes)
Bits 1-0:   Always 00
```

### Enumerasi Bus & Mastering
- `pci_scan_bus()`: Melakukan iterasi pada 256 bus, 32 slot perangkat, dan 8 fungsi. Perangkat yang valid mengembalikan Vendor ID selain `0xFFFF` dan `0x0000`.
- `pci_enable_bus_master()`: Mengaktifkan bit 0 (I/O Space Access) dan bit 2 (Bus Mastering / DMA) pada PCI Command Register (`Offset 0x04`). Hal ini diperlukan agar RTL8139 dapat menulis paket Ethernet yang masuk secara langsung ke DRAM host.

## Driver NIC Realtek RTL8139 (`hal/rtl8139.c`)

RTL8139 dikenali saat pemindaian PCI melalui Vendor ID `0x10EC` dan Device ID `0x8139`.

### Offset Register
Diakses relatif terhadap alamat dasar I/O yang diekstraksi dari PCI Base Address Register 0 (BAR0):

| Offset | Nama | Fungsi |
|---|---|---|
| `0x00 - 0x05` | `MAC0 - MAC5` | Alamat MAC Fisik Stasiun (6 byte) |
| `0x10 - 0x1C` | `TSD0 - TSD3` | Transmit Status / Size Descriptors (4 kanal) |
| `0x20 - 0x2C` | `TSAD0 - TSAD3`| Transmit Start Address Descriptors (4 kanal) |
| `0x30` | `RBSTART` | Alamat Fisik Awal Receive Buffer |
| `0x37` | `CR / COMMAND` | Command Register (Reset, Receiver Enable, Transmitter Enable) |
| `0x38` | `CAPR` | Current Address of Packet Read (pointer baca ring buffer) |
| `0x3A` | `CBR` | Current Buffer Address (pointer tulis perangkat keras) |
| `0x3C` | `IMR` | Interrupt Mask Register (`0x0005`: ROK + TOK) |
| `0x3E` | `ISR` | Interrupt Status Register (baca untuk deteksi, tulis 1 untuk membersihkan) |
| `0x40` | `TCR` | Transmit Configuration Register |
| `0x44` | `RCR` | Receive Configuration Register |
| `0x52` | `CONFIG1` | Power Management (menulis `0x00` membangunkan chip) |

### Urutan Inisialisasi
1. **Menghidupkan Daya (Power Up)**: Tulis `0x00` ke `CONFIG1` untuk menonaktifkan mode hemat daya dan membangunkan PHY dari mode tidur.
2. **Reset Perangkat Lunak**: Tulis `RTL_CMD_RESET` (`0x10`) ke `COMMAND` dan tunggu hingga bit 4 kembali bernilai 0.
3. **Alokasi Buffer**:
   - Ring buffer penerimaan: 8 KB + 16 byte + 2048 byte wrap padding (`8192 + 16 + 2048`), selaras 4-byte.
   - Tetapkan alamatnya ke `RBSTART` (`0x30`).
   - Tetapkan empat buffer statis 2 KB ke `TSAD0` hingga `TSAD3`.
4. **Mask Interupsi**: Atur `IMR` ke `RTL_INT_ROK | RTL_INT_TOK` (Receive OK dan Transmit OK).
5. **Filter Penerimaan (`RCR`)**: Terima paket Broadcast (`0x08`), Multicast (`0x04`), dan Physical Destination Match (`0x02`), dengan mode wrap diaktifkan (`0x80`).
6. **Mengaktifkan Mesin**: Tulis `RTL_CMD_TE | RTL_CMD_RE` (`0x0C`) ke `COMMAND`.
7. **Pembacaan MAC**: Baca 6 byte dari port `MAC0` hingga `MAC5`.

### Alur Transmisi
1. Salin byte paket ke buffer transmisi saat ini `tx_buffers[tx_cur]`.
2. Tulis panjang paket ke `TSD0 + (tx_cur * 4)`.
3. Perangkat keras langsung memulai transmisi DMA.
4. Majukan indeks deskriptor secara round-robin: `tx_cur = (tx_cur + 1) % 4`.

### Alur Penerimaan
1. Perangkat keras memicu interupsi jalur IRQ (`RTL_INT_ROK`).
2. Driver membaca header paket 4 byte:
   - Bit 0..15: Status Paket (ROK, error CRC, dll.).
   - Bit 16..31: Panjang Paket (termasuk CRC 4 byte).
3. Menyalin data paket dari `rx_buffer` ke buffer stack jaringan tingkat atas.
4. Memperbarui pointer baca `CAPR = (rx_offset - 16) & 0xFFFF`.
