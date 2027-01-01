# Driver Penyimpanan ATA PIO & Abstraksi Disk

Nyxara mengakses penyimpanan blok persisten melalui driver C freestanding ATA PIO LBA28 (`hal/ata.h`, `hal/ata.c`) yang dipasangkan dengan wrapper Rust yang aman (`rust/src/disk.rs`). Lapisan ini menopang [filesystem NyxFS](../architecture/nyxfs.md) yang persisten.

> Catatan: `hal/ata.h` dikompilasi sebagai bagian dari objek HAL (`build/ata.o`) dan dipanggil langsung melalui FFI dari `rust/src/disk.rs`. Saat ini header ini tidak diekspor ulang melalui `hal/hal.h`.

---

## Antarmuka Perangkat Keras (Bus IDE Primer)

| Register / Port | Alamat | Fungsi |
|---|---|---|
| `ATA_PRIMARY_IO` / `ATA_REG_DATA` | `0x1F0` | Register transfer data PIO 16-bit |
| `ATA_REG_ERROR` | `0x1F1` | Flag error (baca) |
| `ATA_REG_SECCOUNT` | `0x1F2` | Jumlah sektor untuk baca/tulis |
| `ATA_REG_LBA_LO` | `0x1F3` | Bit LBA `0..7` |
| `ATA_REG_LBA_MID` | `0x1F4` | Bit LBA `8..15` |
| `ATA_REG_LBA_HI` | `0x1F5` | Bit LBA `16..23` |
| `ATA_REG_DRIVE` | `0x1F6` | Pemilihan drive (`0xA0`/`0xE0` Master, `0xB0`/`0xF0` Slave) + bit LBA `24..27` |
| `ATA_REG_COMMAND` / `ATA_REG_STATUS` | `0x1F7` | Tulis perintah / baca status |
| `ATA_PRIMARY_CTRL` | `0x3F6` | Status alternatif / pembacaan jeda 400 ns |

### Perintah & Flag Status

- **Perintah**: `ATA_CMD_READ_PIO` (`0x20`), `ATA_CMD_WRITE_PIO` (`0x30`), `ATA_CMD_IDENTIFY` (`0xEC`), `ATA_CMD_FLUSH` (`0xE7`).
- **Bit status**: `ATA_SR_BSY` (`0x80`), `ATA_SR_DRDY` (`0x40`), `ATA_SR_DRQ` (`0x08`), `ATA_SR_ERR` (`0x01`).

---

## Driver C (`hal/ata.c`)

- **`int ata_identify(void)`**
  - Memeriksa **IDE Slave (`0xB0`)** terlebih dahulu agar disk persisten khusus (`nyxara_disk.img`, QEMU `index=1`) diprioritaskan dibandingkan image boot floppy.
  - Beralih ke **IDE Master (`0xA0`)** jika tidak ada drive slave yang merespons.
  - Membaca respons `IDENTIFY` 256 word dan mengekstraksi total jumlah sektor LBA28 dari word `60..61`. Mengembalikan `-1` jika tidak ada disk ATA atau jika perangkat bukan ATA (`LBA_MID != 0` atau `LBA_HI != 0`).
- **`int ata_read_sectors(uint32_t lba, uint8_t count, uint8_t *buf)`**
  - Menunggu bit `BSY` bersih, memprogram register LBA28 dan `ATA_CMD_READ_PIO`, lalu membaca `count` sektor berisi 256 word 16-bit (masing-masing `512` byte) setelah melakukan polling `DRQ`.
  - Mengembalikan `count` jika berhasil atau `-1` jika jumlah tidak valid / error / timeout.
- **`int ata_write_sectors(uint32_t lba, uint8_t count, const uint8_t *buf)`**
  - Memprogram register LBA28 dan `ATA_CMD_WRITE_PIO`, menulis 256 word 16-bit per sektor, lalu mengirimkan `ATA_CMD_FLUSH` diikuti `ata_wait_bsy()` setelah setiap sektor.
  - Mengembalikan `count` jika berhasil atau `-1` jika terjadi error.

---

## Wrapper Blok Rust (`rust/src/disk.rs`)

`rust/src/disk.rs` membungkus driver C dengan helper yang memeriksa batas array (bounds-checked) menggunakan `SECTOR_SIZE = 512`:

| Fungsi | Signature | Deskripsi |
|---|---|---|
| `init` | `() -> bool` | Memanggil `ata_identify()`, mengatur `DISK_AVAILABLE`, serta mencatat jumlah sektor dan ukuran dalam KB |
| `is_available` | `() -> bool` | Mengembalikan apakah disk ATA yang dapat digunakan telah terdeteksi |
| `read_sector` | `(lba: u32, buf: &mut [u8; 512]) -> bool` | Membaca satu sektor berukuran 512 byte |
| `write_sector` | `(lba: u32, buf: &[u8; 512]) -> bool` | Menulis satu sektor berukuran 512 byte |
| `read_sectors` | `(lba: u32, count: u8, buf: &mut [u8]) -> bool` | Membaca `count` sektor; memvalidasi `buf.len() >= count * 512` |
| `write_sectors` | `(lba: u32, count: u8, buf: &[u8]) -> bool` | Menulis `count` sektor; memvalidasi `buf.len() >= count * 512` |

---

## Konfigurasi QEMU

Di dalam `Makefile`, kedua image disk dipasang secara otomatis:

```makefile
QEMU_DRIVES := -drive file=nyxara.img,format=raw,index=0,media=disk \
               -drive file=nyxara_disk.img,format=raw,index=1,media=disk
```

Gunakan `make clean-disk` hanya saat Anda ingin menghapus isi `nyxara_disk.img`; `make clean` mempertahankannya di antara proses build ulang.
