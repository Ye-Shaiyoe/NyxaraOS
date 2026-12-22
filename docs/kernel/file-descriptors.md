# File Descriptor Table (`FdTable`)

Nyxara tracks per-process open files in `rust/src/fd.rs`. Each task owns an `FdTable` that backs the `SYS_OPEN`, `SYS_CLOSE`, `SYS_READ`, and `SYS_WRITE` system calls (see [System Calls](syscalls.md)).

---

## Constants & Open Flags

| Constant | Value | Meaning |
|---|---|---|
| `MAX_FDS` | `8` | Total descriptor slots per task (`0..7`) |
| `O_RDONLY` | `0` | Open for reading |
| `O_WRONLY` | `1` | Open for writing |
| `O_RDWR` | `2` | Open for reading and writing |
| `O_CREAT` | `0x40` | Create file if it does not exist |
| `O_TRUNC` | `0x200` | Truncate existing file on open |
| `O_APPEND` | `0x400` | Append writes to end of file |

Error codes returned by `FdTable`:
- `EBADF` (`-9`): Invalid or unopened file descriptor (including attempts to close `0`, `1`, or `2`).
- `EMFILE` (`-24`): All user descriptor slots (`3..7`) are already in use.

---

## Data Structures

### `FileDesc`

```rust
#[derive(Copy, Clone)]
pub struct FileDesc {
    pub path: [u8; 32],
    pub offset: usize,
    pub flags: u32,
}
```

- Stores a fixed-size NUL-terminated path buffer (up to 31 UTF-8 bytes via `set_path()` / `get_path()`).
- Tracks the current byte `offset` for sequential `read`/`write` operations.
- Keeps the original open `flags`.

### `FdTable`

```rust
#[derive(Copy, Clone)]
pub struct FdTable {
    fds: [Option<FileDesc>; MAX_FDS],
}
```

Slots `0`, `1`, and `2` are reserved for `stdin`, `stdout`, and `stderr`, which are handled directly by the syscall dispatcher. Regular file descriptors are allocated in slots `3..MAX_FDS` (up to 5 concurrently open files per task).

---

## API Reference

| Method | Signature | Description |
|---|---|---|
| `new` | `const fn new() -> Self` | Creates an empty descriptor table |
| `open` | `(&mut self, path: &str, flags: u32) -> Result<i32, i32>` | Allocates the lowest free slot in `3..8`, or returns `-EMFILE` |
| `close` | `(&mut self, fd: i32) -> Result<(), i32>` | Frees an open descriptor in `3..8`, or returns `-EBADF` |
| `get` | `(&self, fd: i32) -> Option<&FileDesc>` | Returns an immutable reference to a descriptor |
| `get_mut` | `(&mut self, fd: i32) -> Option<&mut FileDesc>` | Returns a mutable reference (e.g., to advance `offset`) |
| `close_all` | `(&mut self)` | Clears all slots in `3..8` (e.g., on task exit) |

---

## Current Limits

- Maximum of 5 simultaneously open files per process (`fd` `3..7`).
- VFS paths stored in a descriptor are truncated to 31 bytes.
- No `dup`/`dup2` or descriptor inheritance flags (`FD_CLOEXEC`) yet.
