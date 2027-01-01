# Virtual File System (VFS) & Jembatan RamFS / NyxFS

Virtual File System (`rust/src/vfs.rs`) menyediakan abstraksi file dan direktori hierarkis bergaya Unix di Nyxara OS. Sistem ini menggabungkan pohon `RamFs` dalam memori yang cepat dengan sinkronisasi persistensi otomatis ke [NyxFS](../architecture/nyxfs.md) saat disk data ATA terpasang.

## Abstraksi Inode

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InodeType {
    File,
    Directory,
    CharDevice,
}

pub trait InodeOperations {
    fn read(&self, offset: usize, buf: &mut [u8]) -> Result<usize, i32>;
    fn write(&mut self, offset: usize, buf: &[u8]) -> Result<usize, i32>;
    fn get_size(&self) -> usize;
}
```

## Normalisasi Path & Pohon Direktori

`RamFs` memelihara `current_dir` (default `"/"`) dan menormalisasi path absolut maupun relatif (menyelesaikan `.` dan `..`):
- Direktori default yang dibuat saat `vfs::init()`: `/bin`, `/etc`, `/dev`, `/tmp`.
- File default yang dibuat saat `vfs::init()`: `/motd`, `/readme.txt`, dan `/dev/tty` (`CharDevice`).
- Program ELF32 userland yang disematkan didaftarkan di bawah `/bin` oleh `initrd::init()`.
- Saat `disk::is_available()` bernilai true, `vfs::sync_from_disk()` memuat file persisten dari `nyxfs` saat startup, dan `write_file` / `remove_file` meneruskan perubahan ke disk.

## API VFS Publik (`rust/src/vfs.rs`)

- **Navigasi & Direktori**: `current_dir()`, `change_dir(path)`, `make_dir(path)`, `make_dir_p(path)`, `remove_dir(path)`, `list_dir(path)`.
- **Operasi File**: `list_files()`, `read_file(name)`, `read_file_offset(name, offset, buf)`, `write_file(name, data)`, `write_file_ramfs_only(path, data)`, `remove_file(name)`, `copy_file(src, dst)`, `move_file(src, dst)`, `stat(path)`.

## Integrasi Shell dan Syscall

- **Shell Interaktif**: `pwd`, `cd`, `mkdir [-p]`, `rmdir`, `ls`, `cp`, `mv`, `rm`, `stat`, `cat`, `touch`, `write`, `mway`, `hex`, dan `canvas img`.
- **System Call**: `SYS_OPEN`, `SYS_CLOSE`, `SYS_READ`, dan `SYS_WRITE` bekerja pada entri `FdTable` per proses yang didukung oleh `vfs::read_file_offset` dan `vfs::write_file`.
