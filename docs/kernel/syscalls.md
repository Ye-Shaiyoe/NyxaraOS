# Unix System Calls (`int 0x80`)

Nyxara implements a Unix-like syscall dispatcher on software interrupt vector 128 (`0x80`) in `rust/src/syscall.rs`. The trap gate is callable from Ring 3 and bridges userland processes to VFS file descriptors, pipes, process management, and per-task working directories.

ABI constants (`SYSCALL_VECTOR`, `SYS_*`, `ST_TYPE_*`, `struct Stat`, and `errno`) are defined centrally in:
- `rust/src/uapi.rs` — used by the kernel (`rust/src/syscall.rs`) and Rust userland SDK (`userland/rust/nyxrt.rs`).
- `include/uapi/{syscall,stat,errno}.h` — used by `libc/` and C userland programs.

## ABI & Register Calling Convention

Nyxara follows the Linux i386 syscall convention:

| Register | Purpose |
|---|---|
| **`EAX`** | Syscall number on input; return value (or negative errno) on output |
| **`EBX`** | Argument 1 |
| **`ECX`** | Argument 2 |
| **`EDX`** | Argument 3 |

On error, the dispatcher returns a negative errno value (e.g. `-EFAULT = -14`). The userland libc wrappers convert negative results to `-1` and store the positive errno in `errno`.

## System Call Table

| Number | Name | Arguments |
|---|---|---|
| `1` | `SYS_EXIT` | `exit(code)` (Ring 3 only) |
| `2` | `SYS_FORK` | `fork()` (Ring 3 only) |
| `3` | `SYS_READ` | `read(fd, buf, count)` |
| `4` | `SYS_WRITE` | `write(fd, buf, count)` |
| `5` | `SYS_OPEN` | `open(path, flags)` |
| `6` | `SYS_CLOSE` | `close(fd)` |
| `7` | `SYS_WAITPID` | `waitpid(pid, status_ptr, options)` (Ring 3 only) |
| `11` | `SYS_EXECVE` | `execve(path, argv, envp)` |
| `12` | `SYS_CHDIR` | `chdir(path)` |
| `19` | `SYS_LSEEK` | `lseek(fd, offset, whence)` |
| `20` | `SYS_GETPID` | `getpid()` |
| `42` | `SYS_PIPE` | `pipe(fds_ptr[2])` |
| `63` | `SYS_DUP2` | `dup2(oldfd, newfd)` |
| `106` | `SYS_STAT` | `stat(path, stat_ptr)` |
| `108` | `SYS_FSTAT` | `fstat(fd, stat_ptr)` |
| `141` | `SYS_GETDENTS` | `getdents(path, dirent_buf, max_entries)` |
| `183` | `SYS_GETCWD` | `getcwd(buf, size)` |
| `240` | `SYS_POLL_EVENT` | `poll_event(event_ptr)` |
| `241` | `SYS_CONSOLE_CTL` | `console_ctl(op, arg1, arg2)` |
| `242` | `SYS_KERNEL_EXEC` | `kernel_exec(argc, packed_argv_ptr, packed_len)` |

Unknown syscall numbers return `-ENOSYS` (`-38`).

## User Pointer Validation

For Ring 3 callers (`is_user = (regs.cs & 3) == 3`), all user pointers are validated and translated through the active page directory:

- **Buffer syscalls** (`read`, `write`, `pipe`, `stat`/`fstat` outputs, `getcwd`): reject null or out-of-range pointers and validate that every covered page maps inside `USER_SPACE_START..USER_SPACE_END` with `PAGE_USER`; write buffers are translated with `writable = true`, which also breaks copy-on-write mappings before kernel writes.
- **Strings and string arrays** (`open`, `stat`, `chdir`, `execve`): `read_user_cstr` and `read_user_u32` translate byte-by-byte, so strings and pointer arrays may cross page boundaries safely.
- **Ring 0 internal calls** (such as the boot-time `int 0x80` smoke test) use kernel physical translation via `vmm::get_phys_addr`.
- **`waitpid` status pointers** are written through the waiting parent's page directory with `translate_user_byte_in(pd, addr, true)`.

## System Call Descriptions

### `SYS_EXIT` (`1`)
Terminates the calling Ring 3 task, closes its file descriptors, releases its address space, wakes a parent blocked in `waitpid`, reparents or reaps its children, and schedules the next ready task. Non-Ring-3 callers get `-EPERM`.

### `SYS_FORK` (`2`)
Creates a child from an 8-task pool limit (`-EAGAIN` if full). The address space is cloned with copy-on-write (`vmm::clone_directory_cow`), open file descriptions are shared by reference (`FdTable::fork_clone`), and the task working directory is copied. The child resumes with `EAX = 0`; the parent receives the child pid. Returns `-ENOMEM` on frame allocation failure.

### `SYS_READ` (`3`)
- `ConsoleIn` (stdin): reads from the shell pipe/redirect input buffer when active, otherwise reads PS/2 keyboard input, yielding while waiting. Reads break after a newline or once at least one byte is available.
- `VfsFile`: rejects write-only descriptors with `-EBADF`; reads at the shared open-file offset (up to 512 bytes per call) and advances it.
- `PipeRead`: blocks/yields until pipe data arrives or all writers close (`0` = EOF); returns the bytes read.
- `ConsoleOut`, `PipeWrite`: `-EBADF`.

### `SYS_WRITE` (`4`)
- `ConsoleOut` (stdout/stderr): writes to the active shell capture buffer when piped/redirected, otherwise to the VGA console and serial log.
- `VfsFile`: rejects read-only descriptors; writes at the current offset (`O_APPEND` uses end-of-file) and updates the shared offset.
- `PipeWrite`: writes into the pipe ring buffer, yielding when full; returns `-EPIPE` if all readers closed.
- `ConsoleIn`, `PipeRead`: `-EBADF`.

### `SYS_OPEN` (`5`)
Resolves `path` against the calling task's working directory. Supports `O_RDONLY`, `O_WRONLY`, `O_RDWR`, `O_CREAT`, `O_TRUNC`, and `O_APPEND`. Opening a directory fails with `-EISDIR`; missing files fail with `-ENOENT` unless `O_CREAT` is set. Allocates the lowest free descriptor slot and a refcounted open-file description positioned at offset 0.

### `SYS_CLOSE` (`6`)
Closes a descriptor in the current task's table. The shared open-file description and any pipe end are released only when the last reference is closed.

### `SYS_WAITPID` (`7`)
With `pid == -1`, matches any child; otherwise matches the given child pid. Reaps an already-exited (`Zombie`) child, writes its exit code into the user status pointer, and returns the child pid. If matching children exist but none has exited, the caller blocks until one exits. If no matching child exists, returns `-ECHILD`.

### `SYS_EXECVE` (`11`)
Reads the path, `argv`, and `envp` from user memory (argv/envp may be null/empty), loads the ELF32 image from VFS, builds a fresh address space and user stack containing `[argc][argv ptrs...][NULL][envp ptrs...][NULL]` plus NUL-terminated strings, switches page directories, and rewrites the in-flight register frame to enter the new image at Ring 3 with `EAX = 0`. File descriptors and the working directory are preserved. Returns `-ENOENT`, `-ENOEXEC`, `-EFAULT`, `-E2BIG`, or `-ENOMEM` on failure.

### `SYS_CHDIR` (`12`)
Resolves the path against the task working directory, verifies the target directory exists, and updates the per-task `cwd` buffer (`PATH_MAX = 128` bytes). Does not change the VFS global shell cwd for other tasks.

### `SYS_LSEEK` (`19`)
For `VfsFile` descriptors, sets the shared open-file offset to `SEEK_SET` (0), `SEEK_CUR` (current offset + offset), or `SEEK_END` (file size + offset). Rejects negative or overflowing offsets with `-EINVAL`, invalid `whence` with `-EINVAL`, non-file descriptors with `-ESPIPE`, and invalid descriptors with `-EBADF`.

### `SYS_GETPID` (`20`)
Returns the current task pid.

### `SYS_PIPE` (`42`)
Allocates a 1024-byte pipe and two descriptors (read end and write end), writes both `i32` descriptors into the user array, and returns `0`. Pipe reads see EOF when all write ends close; writes fail with `-EPIPE` when all read ends close. Pipes are refcounted through the open-file table, so they survive `fork`, `dup2`, and descriptor inheritance.

### `SYS_DUP2` (`63`)
Duplicates `oldfd` onto `newfd`, returning `newfd`. Both descriptors share the same open-file description (including offset and flags). If `newfd` was open it is closed first; `oldfd == newfd` is a no-op if valid. Returns `-EBADF` for invalid descriptors.

### `SYS_STAT` (`106`) / `SYS_FSTAT` (`108`)
Fill a 24-byte `Stat` structure:

```rust
#[repr(C)]
pub struct Stat {
    pub st_type: u32,     // ST_TYPE_FILE=1, DIR=2, CHAR=3, FIFO=4
    pub st_size: u32,     // file size or pipe buffered byte count
    pub st_mode: u32,     // 0o644 file, 0o755 dir, 0o600 char/fifo
    pub st_fd: u32,       // descriptor for fstat, 0 for stat
    pub st_offset: u32,   // open-file offset for fstat, 0 for stat
    pub st_reserved: u32,
}
```

`stat` resolves relative paths against the calling task's cwd. `fstat` reports console descriptors as `ST_TYPE_CHAR`, pipes as `ST_TYPE_FIFO` with current buffered length, and VFS files with `st_size` and shared `st_offset`.

### `SYS_GETDENTS` (`141`)
Reads directory entries for `path` (resolved against the calling task's cwd) into an array of `Dirent` structures (`d_type`, `d_size`, `d_name_len`, `d_name[64]`), up to `max_entries`, and returns the number of entries written. Used by `/bin/nsh` tab completion for `/bin` and the current directory.

### `SYS_GETCWD` (`183`)
Writes the NUL-terminated task cwd into `buf` and returns the number of bytes written including the NUL terminator. If `size` is too small, returns `-ERANGE` without writing.

### `SYS_POLL_EVENT` (`240`)
Blocks (yielding while polling `net::poll()` and framebuffer mouse hover/cursor rendering) until a keyboard event or mouse click arrives, then writes a `ShellEvent` (`kind`, `code`, `data_len`, `data[256]`) into user memory and returns `kind`:
- `EVT_KEY` (`1`): extended keycode matching `hal/keyboard.h`.
- `EVT_RUN_CMD` (`2`): Rich-Canvas chip action to execute a command string.
- `EVT_FILL_CMD` (`3`): Rich-Canvas chip action to fill the line editor buffer.
- `EVT_CLICK_CELL` (`4`): left-click console cell coordinates packed as `cx | (cy << 16)`.

### `SYS_CONSOLE_CTL` (`241`)
Console control operations for 1:1 visual parity between Ring 3 `/bin/nsh` and the Ring 0 console (works in both VGA text mode and VBE framebuffer mode):
- `CON_CLEAR` (`1`), `CON_GET_DIMS` (`2`), `CON_GET_CURSOR` (`3`), `CON_SET_CURSOR` (`4`), `CON_SET_COLOR` (`5`), `CON_PUTCHAR_AT` (`6`), `CON_PUTCHAR` (`7`), `CON_IS_RICH` (`8`).

### `SYS_KERNEL_EXEC` (`242`)
Executes a single pre-parsed kernel-hosted command (`argc`, NUL-separated `packed_argv`, `packed_len`; max 64 args / 4096 bytes) via `commands::execute_direct_argv`. Syncs `cwd` between the calling task and VFS before/after execution, drains redirected/piped FD 0 into `PIPE_STDIN`, and captures stdout into FD 1 when FD 1 is redirected or piped (`PipeWrite`/`VfsFile`).

## Trap Gate Setup

`syscall::init()` registers `syscall_dispatcher` on vector 128. The IDT entry uses a DPL=3 interrupt gate so Ring 3 can execute `int 0x80` without a `#GP`; ISR/IRQ stubs align the kernel stack to 16 bytes before calling into Rust to satisfy the compiler ABI.
