# Virtual File System (VFS) & RamFS / NyxFS Bridge

The Virtual File System (`rust/src/vfs.rs`) provides a Unix-like hierarchical file and directory abstraction in Nyxara OS. It combines a fast in-memory `RamFs` tree with automatic persistence sync to [NyxFS](../architecture/nyxfs.md) when an ATA data disk is attached.

## Inode Abstraction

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

## Path Normalization & Directory Tree

`RamFs` maintains `current_dir` (default `"/"`) and normalizes absolute and relative paths (resolving `.` and `..`):
- Default directories created during `vfs::init()`: `/bin`, `/etc`, `/dev`, `/tmp`.
- Default files created during `vfs::init()`: `/motd`, `/readme.txt`, and `/dev/tty` (`CharDevice`).
- Embedded userland ELF32 programs are registered under `/bin` by `initrd::init()`.
- When `disk::is_available()` is true, `vfs::sync_from_disk()` loads persisted files from `nyxfs` at startup, and `write_file` / `remove_file` propagate changes to disk.

## Public VFS APIs (`rust/src/vfs.rs`)

- **Navigation & Directories**: `current_dir()`, `change_dir(path)`, `make_dir(path)`, `make_dir_p(path)`, `remove_dir(path)`, `list_dir(path)`.
- **File Operations**: `list_files()`, `read_file(name)`, `read_file_offset(name, offset, buf)`, `write_file(name, data)`, `write_file_ramfs_only(path, data)`, `remove_file(name)`, `copy_file(src, dst)`, `move_file(src, dst)`, `stat(path)`.

## Shell and Syscall Integration

- **Interactive Shell**: `pwd`, `cd`, `mkdir [-p]`, `rmdir`, `ls`, `cp`, `mv`, `rm`, `stat`, `cat`, `touch`, `write`, `mway`, `hex`, and `canvas img`.
- **System Calls**: `SYS_OPEN`, `SYS_CLOSE`, `SYS_READ`, and `SYS_WRITE` operate on per-process `FdTable` entries backed by `vfs::read_file_offset` and `vfs::write_file`.
