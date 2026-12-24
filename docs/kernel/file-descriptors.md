# File Descriptors, Open Files, and Pipes

Nyxara's descriptor layer in `rust/src/fd.rs` backs `open`, `close`, `read`, `write`, `lseek`, `dup2`, `pipe`, and `fstat`, and is integrated with `fork`/`execve` in `rust/src/process.rs`.

## Constants

| Constant | Value | Meaning |
|---|---|---|
| `MAX_FDS` | `16` | Descriptor slots per task (`0..15`) |
| `PATH_MAX` | `128` | Maximum stored absolute path length including NUL |
| `MAX_OPEN_FILES` | `64` | Global open-file descriptions |
| `MAX_PIPES` | `8` | Global pipe objects |
| `PIPE_BUF_SIZE` | `1024` | Ring-buffer capacity per pipe |
| `O_RDONLY` / `O_WRONLY` / `O_RDWR` | `0` / `1` / `2` | Access mode in `flags & O_ACCMODE` |
| `O_CREAT` | `0x40` | Create missing file on open |
| `O_TRUNC` | `0x200` | Truncate existing file when writable |
| `O_APPEND` | `0x400` | Writes go to end of file |
| `SEEK_SET` / `SEEK_CUR` / `SEEK_END` | `0` / `1` / `2` | `lseek` origins |

## Data Structures

- **`FdKind`** — `ConsoleIn`, `ConsoleOut`, `VfsFile`, `PipeRead(id)`, or `PipeWrite(id)`.
- **`FileDesc`** (`Path` MAX 128, `kind`, `flags`, `offset`) — snapshot of an open description. `get_path()`/`set_path()` manage the NUL-terminated absolute path. The offset belongs to the shared description, not to an individual descriptor slot.
- **`OpenFile`** — global pool entry with `used`, `refs: u16`, and `FileDesc desc`. `refs` counts descriptor references across all tasks.
- **`Pipe`** — global ring buffer entry with `used`, `buf`, `read_pos`, `write_pos`, `len`, plus `readers` and `writers` counts of open pipe-end descriptions.
- **`FdTable`** — per-task `slots: [i16; 16]`; `-1` is free, otherwise an index into `OPEN_FILES`.

## Semantics

- **Stdio**: `FdTable::init_stdio()` allocates explicit `ConsoleIn`, `ConsoleOut`, and second `ConsoleOut` descriptions for slots `0`, `1`, and `2`. Thus stdio descriptors are normal referenced entries and can be redirected with `dup2` or inherited by `fork`.
- **Open**: `open_file()` selects the lowest free slot, allocates a refcounted global `OpenFile` at offset 0, and returns the descriptor. `sys_open` handles `O_CREAT`/`O_TRUNC` VFS effects before allocating the description.
- **Close / exit**: `close()` clears the slot and drops one reference; `close_all()` releases every slot when a task exits. The last reference returns the `OpenFile` to the pool and decrements the pipe reader/writer count.
- **fork**: `fork_clone()` retains every open description in the parent's table, so parent and child share offsets, flags, and pipe lifetimes. `execve` retains the caller's descriptor table.
- **dup2**: `dup2()` retains the target description and assigns it to `newfd`, releasing any previous description in `newfd`. Both descriptors share offset and flags.
- **pipe**: `pipe()` allocates a pipe plus read/write descriptions and stores them in the two lowest free descriptors. The kernel `SYS_PIPE` returns `0` and writes the fd pair into the user array. Data is a 1024-byte ring buffer; reads block/yield while empty and writers remain, reads return `0` at EOF, and writes return `-EPIPE` with no readers.
- **read/write/lseek**: VFS reads/writes operate at the shared `offset` (512-byte chunks for `read`; `write` updates the offset or uses end-of-file for `O_APPEND`). `lseek` updates only `VfsFile` offsets and returns `-ESPIPE` for consoles/pipes. `read_file`/`write` access the absolute path stored in the description, so task cwd changes do not affect already-open files.
- **Interrupt safety**: Global pool and pipe mutations run inside IRQ-disabled critical sections; `FdTable` operations invoked by syscalls are also wrapped in `process::with_irq_disabled`.

## API Summary

| Function | Description |
|---|---|
| `FdTable::init_stdio` | Install console stdin/stdout/stderr in slots 0-2 |
| `FdTable::open_file(path, flags)` | Allocate a free descriptor and open description |
| `FdTable::close(fd)` | Close one descriptor reference |
| `FdTable::fork_clone()` | Clone table and retain all open descriptions |
| `FdTable::dup2(oldfd, newfd)` | Duplicate descriptor sharing description |
| `FdTable::pipe()` | Create pipe and return `(read_fd, write_fd)` |
| `FdTable::info(fd)` | Snapshot description for syscall handling |
| `FdTable::advance_offset` / `set_offset` | Update shared VFS offset |
| `FdTable::close_all()` | Release all descriptors on exit |
| `fd::pipe_read_attempt` / `pipe_write_attempt` | Non-blocking pipe ring-buffer operations |
| `fd::pipe_has_readers` / `pipe_has_writers` | Pipe endpoint status checks |

## Current Limits

- No `poll`/`select`, non-blocking flags, `FD_CLOEXEC`, or file locking.
- Descriptor table is fixed at 16 slots; paths are limited to 127 bytes.
- Pipes are fixed-size ring buffers (1 KB each); reads consume at most 512 bytes per syscall attempt, and large writes loop with yields.
