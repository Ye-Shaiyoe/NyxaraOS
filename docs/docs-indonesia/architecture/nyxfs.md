# Arsitektur Filesystem Persisten NyxFS

NyxFS adalah filesystem disk persisten yang ringan dan dirancang untuk NyxaraOS. NyxFS menjembatani Virtual File System (VFS) dengan penyimpanan blok perangkat keras nyata (ATA PIO / disk IDE virtual).

## 1. Tata Letak Disk

Volume NyxFS standar (misalnya 1.44 MB = 2880 sektor masing-masing 512 byte) disusun sebagai berikut:

| Sektor / LBA | Wilayah | Deskripsi |
|---|---|---|
| **LBA 0** | Superblock | Magic `0x4E595846` ("NYXF"), versi, total sektor, offset tata letak |
| **LBA 1** | Block Bitmap | 1 bit per sektor 512-byte untuk melacak status alokasi |
| **LBA 2..17** | Direktori Root | Entri direktori berukuran tetap (64 byte per entri, 16 sektor = 128 entri untuk disk yang baru diformat) |
| **LBA 18..2879** | Blok Data | Isi file mentah dan cluster blok yang dialokasikan |

### Struktur Entri Direktori (64 Byte)
```rust
#[repr(C)]
pub struct DirEntry {
    pub name: [u8; 32],        // Nama file berakhiran null (maks 31 karakter)
    pub entry_type: u8,        // 0 = Kosong, 1 = File, 2 = Direktori
    pub start_block: u16,      // Indeks sektor data pertama
    _pad: u8,
    pub size: u32,             // Ukuran file dalam byte
    pub parent_block: u16,     // Pointer blok direktori induk
    pub reserved: [u8; 22],
}
```

## 2. Lapisan Penyimpanan Tingkat Rendah (`hal/ata.c` & `rust/src/disk.rs`)

NyxaraOS menggunakan driver ATA PIO (Port I/O) pada Primary ATA Bus (`0x1F0`..`0x1F7`):
- **Pemilihan Drive**: Memprioritaskan disk data sekunder (IDE Slave `0xB0`) untuk mencegah modifikasi image kernel (`nyxara.img` pada Master `0xA0`).
- **Operasi Baca**: `ata_read_sectors(lba, count, buf)` membaca 512 byte per sektor melalui `inw(0x1F0)` setelah polling DRQ.
- **Operasi Tulis**: `ata_write_sectors(lba, count, buf)` menulis 512 byte per sektor melalui `outw(0x1F0)` diikuti dengan `ATA_CMD_FLUSH` (`0xE7`).

## 3. Tabel File Descriptor (`rust/src/fd.rs`)

Setiap proses memiliki `FdTable` terisolasi yang melacak file yang sedang dibuka:
- `fd 0`: Standard Input (buffer Keyboard)
- `fd 1`: Standard Output (Konsol VGA & Serial)
- `fd 2`: Standard Error (Konsol VGA & Serial)
- `fd 3..15`: File disk/VFS dan pipe yang terbuka dengan open-file description bersama, offset seek independen, serta flag akses (`O_RDONLY`, `O_WRONLY`, `O_RDWR`, `O_CREAT`, `O_TRUNC`, `O_APPEND`).

Path di bawah `/tmp`, `/dev`, dan `/bin/` disimpan hanya di RamFS (`vfs::is_ramfs_only`), sehingga biner `initrd` tersemat tidak pernah menghabiskan slot NyxFS persisten. Volume `nyxara_disk.img` lama yang dibuat sebelum tata letak 128 entri tetap menggunakan `max_entries` dari superblock-nya hingga di-reset dengan `make clean-disk`.

## 4. System Call (`rust/src/syscall.rs`)

Proses userland berinteraksi dengan filesystem melalui syscall `int 0x80` yang mematuhi POSIX:
- `SYS_OPEN` (5): `sys_open(path, flags) -> fd`
- `SYS_CLOSE` (6): `sys_close(fd) -> 0`
- `SYS_READ` (3): `sys_read(fd, buf, count) -> bytes_read`
- `SYS_WRITE` (4): `sys_write(fd, buf, count) -> bytes_written`
