# Driver Perangkat Rust (`drivers/`)

NyxaraOS menyertakan subsistem driver perangkat murni berbasis Rust (`#![no_std]`) yang terletak di `drivers/`. Subsistem ini di-mount langsung ke dalam crate kernel dari `rust/src/lib.rs` melalui `#[path = "../../drivers/mod.rs"] pub mod drivers;` dan dikompilasi bersama `rust/src/` oleh `Makefile`.

Berbeda dengan driver C di `hal/` (yang menyediakan konfigurasi platform tingkat rendah seperti GDT, IDT, PIT, PS/2, VGA, ATA PIO, dan RTL8139), direktori `drivers/` mengimplementasikan driver bus dan periferal tingkat lebih tinggi menggunakan pemetaan MMIO, ring DMA, deskriptor FIS/PRDT, dan kanal ISA DMA.

## Struktur Direktori

| File | Tanggung Jawab |
|---|---|
| `drivers/mod.rs` | I/O port x86 bersama (`inb`/`outb`/`inw`/`outw`/`inl`/`outl`), `map_mmio()`, helper baca/tulis MMIO, dan `drivers::init()` |
| `drivers/pci.rs` | Akses ruang konfigurasi PCI (`0xCF8`/`0xCFC`), enumerasi bus penuh, helper BAR, dan pengaktifan Bus Master/MMIO |
| `drivers/e1000.rs` | Kontroler Intel 8254x Gigabit Ethernet (`8086:100E`, `100F`, `1004`, `10D3`) |
| `drivers/ahci.rs` | Kontroler penyimpanan SATA AHCI 1.0 (kelas PCI `01:06:01`) |
| `drivers/sb16.rs` | Kartu suara ISA Sound Blaster 16 (`0x220`, fallback `0x240`) |

## Urutan Inisialisasi

Selama boot (`nyxara_rust_main` di `rust/src/lib.rs`), `drivers::init()` berjalan **setelah** `pmm::init()`, `heap::init()`, `vmm::init()`, `framebuffer::init()`, dan `syscall::init()`, serta **sebelum** `net::init()` dan `process::init()`:

1. `pci::init()` — memindai bus PCI `0..255` dan mencatat seluruh fungsi yang ditemukan (vendor/device ID, class/subclass/prog-if, jalur IRQ, dan BAR0–BAR5).
2. `e1000::init()` — mendeteksi kontroler Intel Ethernet yang didukung dan menyiapkan ring deskriptor DMA.
3. `ahci::init()` — mendeteksi kontroler SATA AHCI, melakukan rebase pada port SATA yang aktif, dan membaca metadata drive dengan `IDENTIFY DEVICE`.
4. `sb16::init()` — mendeteksi DSP SB16, mengonfigurasi Mixer, mengalokasikan buffer ISA DMA `< 16 MiB`, dan mendaftarkan IRQ 5.

Karena BAR MMIO (misalnya `0xFEBC0000`, `0xFEBF1000`) dipetakan di atas `0xC1000000` sebelum proses Ring 3 mana pun dibuat, entri direktori halaman tersebut secara otomatis dibagikan ke seluruh ruang alamat proses hasil kloning.

## Helper Inti (`drivers/mod.rs`)

- **Port I/O**: `inb`/`outb`, `inw`/`outw`, `inl`/`outl`, dan `io_wait`.
- **Pemetaan MMIO**: `map_mmio(phys_addr, size)` memetakan secara identitas setiap halaman 4 KiB dari BAR perangkat melalui `vmm::map_page()` dengan flag `PAGE_PRESENT | PAGE_WRITABLE | PAGE_NOCACHE` (`PCD`) agar operasi baca/tulis register tidak pernah di-cache.
- **Akses Volatile**: `mmio_read32(base, offset)` dan `mmio_write32(base, offset, val)`.

## Daftar Driver

### 1. Enumerator Bus PCI (`drivers/pci.rs`)

- Memindai bus `0..255`, slot `0..31`, dan fungsi `0..7` (memeriksa bit 7 header type untuk perangkat multi-fungsi).
- Menyimpan entri `PciDevice` yang ditemukan di memori untuk kebutuhan driver (`find_by_id`, `find_by_class`) maupun perintah shell `lspci`.
- Menyediakan `mem_bar(idx)` untuk mendekode alamat dasar memory BAR dan `enable_bus_master_mmio()` / `enable_bus_master_all()` untuk mengaktifkan bit perintah PCI.

### 2. Intel E1000 Gigabit Ethernet (`drivers/e1000.rs`)

- **Kecocokan**: Vendor `0x8086`, Device `0x100E` (82540EM, default QEMU `-device e1000`), `0x100F` (82545EM), `0x1004` (82543GC), `0x10D3` (82574L).
- **MMIO**: Memetakan 128 KiB (`0x20000`) dari BAR0 sebagai memori uncacheable serta mengaktifkan PCI Bus Master + Memory Space.
- **Alamat MAC**: Membaca word `0..2` dari EEPROM (`EERD`), dengan fallback ke `RAL0`/`RAH0` jika tidak tersedia.
- **Ring DMA**: Mengalokasikan deskriptor yang selaras 4 KiB dan buffer paket 2048 byte dari PMM:
  - **RX**: 32 deskriptor (`RCTL = EN | BAM | SECRC`, menghapus CRC Ethernet).
  - **TX**: 16 deskriptor (`TCTL = EN | PSP | CT=15 | COLD=64`, `TIPG = 0x0060200A`).
- **Integrasi Stack Jaringan**: `rust/src/net/mod.rs` secara otomatis memprioritaskan `e1000` saat aktif dan beralih ke `hal/rtl8139.c` jika tidak tersedia. Polling TX/RX terintegrasi langsung dengan `net::poll()`.

### 3. SATA AHCI 1.0 (`drivers/ahci.rs`)

- **Kecocokan**: Kelas PCI `0x01` (Mass Storage), subkelas `0x06` (SATA), prog-if `0x01` (AHCI 1.0).
- **MMIO**: Memetakan 8 KiB (`0x2000`) dari BAR5 (`ABAR`) yang mencakup register HBA dan seluruh 32 blok register port (`0x100 + port * 0x80`).
- **Inisialisasi**: Mengaktifkan `GHC.AE`, memindai port yang terimplementasi (`PI`), memfilter drive SATA yang aktif (`SSTS.DET == 3`, `SSTS.IPM == 1`, `SIG == 0x00000101`), dan melakukan rebase setiap port ke frame yang dialokasikan PMM:
  - Command List (`CLB`), Received FIS (`FB`), Command Table (`CTBA`), dan bounce buffer DMA berukuran 4 KiB.
- **Perintah**: Membangun frame Register H2D FIS (`0x27`) dengan satu entri PRDT pada slot 0 untuk:
  - `IDENTIFY DEVICE` (`0xEC`) — membaca string model (word `27..47` dengan byte-swap) dan jumlah sektor LBA48/LBA28.
  - `READ DMA EXT` (`0x25`) — dipecah hingga maksimal 8 sektor (4 KiB) per transfer.
  - `WRITE DMA EXT` (`0x35`) — dipecah hingga maksimal 8 sektor (4 KiB) per transfer.

### 4. Sound Blaster 16 (`drivers/sb16.rs`)

- **Deteksi**: Memindai port dasar ISA `0x220` (fallback `0x240`), melakukan handshake reset DSP yang mengharapkan respons `0xAA`, lalu membaca versi DSP (`0xE1`, mensyaratkan versi mayor `>= 4`).
- **Mixer & IRQ**: Mengatur volume Master dan Voice (`0x30`–`0x33`), membaca IRQ yang terkonfigurasi dari register mixer `0x80` (umumnya IRQ 5 di QEMU), dan mendaftarkan vektor `32 + irq`.
- **Buffer ISA DMA**: Mengalokasikan 32 KiB (8 frame berurutan) yang selaras 64 KiB dan berada tepat di bawah 16 MiB menggunakan `pmm::alloc_frames_aligned_below()`, sehingga memenuhi batas 24-bit ISA DMA serta menghindari persilangan batas halaman 64 KiB.
- **API Pemutaran**:
  - `play_pcm8(sample_rate, samples)` — PCM mono unsigned 8-bit melalui kanal 1 DMA 8237.
  - `play_pcm16(sample_rate, samples)` — PCM mono signed 16-bit melalui kanal 5 DMA 8237 (pengalamatan word).
  - `play_tone(freq_hz, duration_ms)` — generator gelombang segitiga perangkat lunak dengan fade-out.
  - `play_demo()` — memutar lonceng startup 4 nada (`C5-E5-G5-C6`).
- **Keamanan Interrupt Gate**: Saat dipanggil melalui `int 0x80` (`SYS_KERNEL_EXEC`), interupsi CPU dinonaktifkan (`IF=0`). `wait_for_irq_or_ms()` mendeteksi `EFLAGS.IF` dan melakukan polling langsung pada latch status IRQ mixer SB16 (`0x82`) dengan timeout terbatas, alih-alih menunggu interupsi timer/IRQ5.

## Menjalankan dengan QEMU

Gunakan target Makefile khusus untuk mem-boot NyxaraOS dengan ketiga perangkat tersebut terpasang:

```bash
# Mode GUI (dengan backend audio host untuk SB16)
make run-drivers

# Output serial dialihkan ke stdio
make run-drivers-serial
```

`QEMU_EXTRA_DRIVERS` memasang:
- `-netdev user,id=net1 -device e1000,netdev=net1`
- `-device ich9-ahci,id=ahci -drive id=sata0,file=nyxara_disk.img,if=none,format=raw,snapshot=on -device ide-hd,drive=sata0,bus=ahci.0` (`snapshot=on` mencegah konflik file-lock dengan drive IDE yang juga menggunakan `nyxara_disk.img`)
- `-device sb16`

## Perintah Shell

Semua perintah di bawah ini berfungsi baik di shell fallback Ring 0 maupun `/bin/nsh` di Ring 3 (dijembatani melalui `SYS_KERNEL_EXEC`):

```text
lspci                    # Daftar perangkat PCI, IRQ, dan BAR yang terdeteksi
drivers                  # Ringkasan E1000, AHCI, SB16, dan backend jaringan aktif
e1000                    # Status tautan Intel E1000, MAC, BAR0 MMIO, dan statistik RX/TX
ahci                     # Informasi kontroler AHCI dan drive SATA yang terpasang
ahci read 0 0            # Membaca LBA 0 dari drive SATA 0 via DMA (pratinjau heksadesimal)
sb16                     # Versi DSP SB16, kanal IRQ/DMA, dan informasi buffer
sb16 beep 440 120        # Memutar nada 440 Hz selama 120 ms
sb16 demo                # Memutar lonceng 4 nada
```
