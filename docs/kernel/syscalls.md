# Unix System Calls (`int 0x80`)

Nyxara implements a Unix-like syscall dispatcher on software interrupt vector 128 (`0x80`) in `rust/src/syscall.rs`. The trap gate is callable from Ring 3 and bridges userland processes to VFS file descriptors, shell pipes/redirections, and process management.

## ABI & Register Calling Convention

Nyxara adheres to the standard Linux i386 ABI calling convention:

| Register | Purpose | Description |
|---|---|---|
| **`EAX`** | Syscall Number / Return Value | Input: System call ID. Output: Return code or negative errno. |
| **`EBX`** | Argument 1 | First parameter (e.g. file descriptor, pointer, or exit code) |
| **`ECX`** | Argument 2 | Second parameter (e.g. buffer pointer or flags) |
| **`EDX`** | Argument 3 | Third parameter (e.g. buffer length) |
| **`ESI`** | Argument 4 | Fourth parameter |
| **`EDI`** | Argument 5 | Fifth parameter |

## System Call Table

```rust
pub const SYS_EXIT:    u32 = 1;
pub const SYS_FORK:    u32 = 2;
pub const SYS_READ:    u32 = 3;
pub const SYS_WRITE:   u32 = 4;
pub const SYS_OPEN:    u32 = 5;
pub const SYS_CLOSE:   u32 = 6;
pub const SYS_WAITPID: u32 = 7;
pub const SYS_EXECVE:  u32 = 11;
pub const SYS_GETPID:  u32 = 20;
```

All 9 declared syscalls are implemented (`SYS_EXIT`, `SYS_FORK`, `SYS_READ`, `SYS_WRITE`, `SYS_OPEN`, `SYS_CLOSE`, `SYS_WAITPID`, `SYS_EXECVE`, `SYS_GETPID`); unknown IDs return `-ENOSYS` (`-38`).

`fork`, `waitpid`, and `exit` are gated to Ring 3 (`regs.cs & 3 == 3`); calling them from kernel context returns `-EPERM` (`-1`). See [Userland](userland.md) for full process semantics.

## User Pointer Validation

For syscalls invoked from Ring 3 (`is_user = (regs.cs & 3) == 3`), pointers are strictly validated before kernel access:

- **Buffer syscalls (`sys_read`, `sys_write`)**: call `vmm::validate_user_buffer(ptr, count, writable)` upfront (returning `-EFAULT` / `-14` on any invalid, unmapped, kernel-space, or read-only-for-write address) and translate each byte via `vmm::translate_user_byte`.
- **Path strings (`sys_open`, `sys_execve`)**: `read_user_cstr` checks address arithmetic overflow and translates every byte through `vmm::translate_user_byte` when `is_user` is true.
- **Ring 0 internal calls** (such as the boot-time `int 0x80` smoke test) continue to resolve kernel pointers via `vmm::get_phys_addr`.
- **`waitpid` status pointer**: `write_user_i32` validates the destination using `vmm::translate_user_byte_in(pd, addr, true)`.

### System Call Descriptions

#### `sys_exit` (`EAX = 1`)
- **Arguments**: `EBX`: Exit status code (`int status`).
- **Behavior**: Terminates the calling Ring 3 task, releases its address space, wakes any parent blocked in `waitpid`, and transitions the task to `Zombie` until reaped.

#### `sys_fork` (`EAX = 2`)
- **Returns**: Child PID in the parent, `0` in the child.
- **Behavior**: Eagerly clones the caller's user pages into a new page directory and resumes the child with an identical register frame except `EAX = 0`. Returns `-EAGAIN` when the task table is full or `-ENOMEM` on frame allocation failure.

#### `sys_read` (`EAX = 3`)
- **Arguments**: `EBX`: File descriptor (`int fd`), `ECX`: Destination buffer (`void* buf`), `EDX`: Byte count (`size_t count`).
- **Behavior**:
  - `fd == 0` (stdin): Reads from the shell pipe/redirect buffer (`commands::read_pipe_stdin`) if active; otherwise reads PS/2 keyboard input, yielding while waiting and translating validated user pointers.
  - `fd >= 3`: Reads up to `count` bytes from the open VFS file descriptor at its current offset (`vfs::read_file_offset`), advancing the descriptor offset. Returns `-EBADF` (`-9`) for invalid descriptors and `-EFAULT` (`-14`) for invalid/unmapped/non-writable user buffers.

#### `sys_write` (`EAX = 4`)
- **Arguments**: `EBX`: File descriptor (`int fd`), `ECX`: Source buffer (`const void* buf`), `EDX`: Byte count (`size_t count`).
- **Behavior**:
  - `fd == 1` (stdout) or `fd == 2` (stderr): Validates the buffer for Ring 3 callers (returning `-EFAULT` if invalid). If shell pipeline/redirection capture is active (`vga::write_capture_bytes`), appends output to the capture buffer; otherwise writes to the console and `[Syscall stdout]` serial log.
  - `fd >= 3`: Writes into the VFS file backing the open descriptor at its current offset and advances the offset. Returns `-EBADF` (`-9`) for invalid descriptors and `-EFAULT` (`-14`) for invalid user buffers.

#### `sys_open` (`EAX = 5`)
- **Arguments**: `EBX`: NUL-terminated VFS path (`const char* path`), `ECX`: Open flags (`O_RDONLY`, `O_WRONLY`, `O_RDWR`, `O_CREAT`).
- **Behavior**: Safely reads the path string via page translation, creates an empty file if `O_CREAT` is set and missing (returning `-ENOENT` otherwise), and allocates a descriptor in the task's `FdTable`.

#### `sys_close` (`EAX = 6`)
- **Arguments**: `EBX`: File descriptor (`int fd`).
- **Behavior**: Closes an open descriptor in the current task's `FdTable`.

#### `sys_waitpid` (`EAX = 7`)
- **Arguments**: `EBX`: Child PID or `-1` for any child, `ECX`: Status pointer (`int* status`).
- **Behavior**: Reaps an exited child and returns its PID, or blocks until a matching child exits. Returns `-ECHILD` (`-10`) when no matching child exists.

#### `sys_execve` (`EAX = 11`)
- **Arguments**: `EBX`: NUL-terminated path (`const char* path`); `ECX`/`EDX`: `argv`/`envp` (accepted, unused).
- **Behavior**: Reads the path safely across active page tables, loads an ELF32 binary from VFS, replaces the caller's address space and register frame, and jumps to the new entry point. Returns `-EFAULT` (`-14`), `-ENOENT` (`-2`), or `-ENOEXEC` (`-8`) on error.

#### `sys_getpid` (`EAX = 20`)
- **Returns**: PID of the scheduler's current task.

## Trap Gate Setup (`syscall::init`)

```rust
pub fn init() {
    unsafe {
        isr_register_handler(128, syscall_dispatcher);
    }
}
```

The IDT sets vector 128 with privilege level DPL=3 (`0xEE`), allowing Ring 3 user tasks to invoke `int 0x80` without raising a General Protection Fault (`#GP`).
