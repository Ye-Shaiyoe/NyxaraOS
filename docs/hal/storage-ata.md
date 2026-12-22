# ATA PIO Storage Driver & Disk Abstraction

Nyxara accesses persistent block storage through a freestanding C ATA PIO LBA28 driver (`hal/ata.h`, `hal/ata.c`) paired with a safe Rust wrapper (`rust/src/disk.rs`). This layer backs the persistent [NyxFS filesystem](../architecture/nyxfs.md).

> Note: `hal/ata.h` is compiled as part of the HAL objects (`build/ata.o`) and called directly via FFI from `rust/src/disk.rs`. It is not currently re-exported through `hal/hal.h`.

---

## Hardware Interface (Primary IDE Bus)

| Register / Port | Address | Purpose |
|---|---|---|
| `ATA_PRIMARY_IO` / `ATA_REG_DATA` | `0x1F0` | 16-bit PIO data transfer register |
| `ATA_REG_ERROR` | `0x1F1` | Error flags (read) |
| `ATA_REG_SECCOUNT` | `0x1F2` | Sector count for read/write |
| `ATA_REG_LBA_LO` | `0x1F3` | LBA bits `0..7` |
| `ATA_REG_LBA_MID` | `0x1F4` | LBA bits `8..15` |
| `ATA_REG_LBA_HI` | `0x1F5` | LBA bits `16..23` |
| `ATA_REG_DRIVE` | `0x1F6` | Drive select (`0xA0`/`0xE0` Master, `0xB0`/`0xF0` Slave) + LBA bits `24..27` |
| `ATA_REG_COMMAND` / `ATA_REG_STATUS` | `0x1F7` | Command write / status read |
| `ATA_PRIMARY_CTRL` | `0x3F6` | Alternate status / 400 ns delay read |

### Commands & Status Flags

- **Commands**: `ATA_CMD_READ_PIO` (`0x20`), `ATA_CMD_WRITE_PIO` (`0x30`), `ATA_CMD_IDENTIFY` (`0xEC`), `ATA_CMD_FLUSH` (`0xE7`).
- **Status bits**: `ATA_SR_BSY` (`0x80`), `ATA_SR_DRDY` (`0x40`), `ATA_SR_DRQ` (`0x08`), `ATA_SR_ERR` (`0x01`).

---

## C Driver (`hal/ata.c`)

- **`int ata_identify(void)`**
  - Probes **IDE Slave (`0xB0`)** first so the dedicated persistent disk (`nyxara_disk.img`, QEMU `index=1`) is preferred over the boot floppy image.
  - Falls back to **IDE Master (`0xA0`)** if no slave drive responds.
  - Reads the 256-word `IDENTIFY` response and extracts total LBA28 sector count from words `60..61`. Returns `-1` if no ATA disk is present or if the device is not ATA (`LBA_MID != 0` or `LBA_HI != 0`).
- **`int ata_read_sectors(uint32_t lba, uint8_t count, uint8_t *buf)`**
  - Waits for `BSY` clear, programs LBA28 registers and `ATA_CMD_READ_PIO`, then reads `count` sectors of 256 16-bit words (`512` bytes each) after polling `DRQ`.
  - Returns `count` on success or `-1` on invalid count / error / timeout.
- **`int ata_write_sectors(uint32_t lba, uint8_t count, const uint8_t *buf)`**
  - Programs LBA28 registers and `ATA_CMD_WRITE_PIO`, writes 256 16-bit words per sector, and issues `ATA_CMD_FLUSH` followed by `ata_wait_bsy()` after each sector.
  - Returns `count` on success or `-1` on error.

---

## Rust Block Wrapper (`rust/src/disk.rs`)

`rust/src/disk.rs` wraps the C driver with bounds-checked helpers using `SECTOR_SIZE = 512`:

| Function | Signature | Description |
|---|---|---|
| `init` | `() -> bool` | Calls `ata_identify()`, sets `DISK_AVAILABLE`, and logs sector count & size in KB |
| `is_available` | `() -> bool` | Returns whether a usable ATA disk was detected |
| `read_sector` | `(lba: u32, buf: &mut [u8; 512]) -> bool` | Reads a single 512-byte sector |
| `write_sector` | `(lba: u32, buf: &[u8; 512]) -> bool` | Writes a single 512-byte sector |
| `read_sectors` | `(lba: u32, count: u8, buf: &mut [u8]) -> bool` | Reads `count` sectors; validates `buf.len() >= count * 512` |
| `write_sectors` | `(lba: u32, count: u8, buf: &[u8]) -> bool` | Writes `count` sectors; validates `buf.len() >= count * 512` |

---

## QEMU Configuration

In `Makefile`, both images are attached automatically:

```makefile
QEMU_DRIVES := -drive file=nyxara.img,format=raw,index=0,media=disk \
               -drive file=nyxara_disk.img,format=raw,index=1,media=disk
```

Use `make clean-disk` only when you want to wipe `nyxara_disk.img`; `make clean` preserves it across rebuilds.
