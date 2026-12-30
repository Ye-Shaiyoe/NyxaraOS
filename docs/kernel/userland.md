# Userland: ELF Programs, libc, Rust SDK, `/bin/nsh`, `fork`, `execve` & `waitpid`

Nyxara runs ELF32 i386 executables as Ring 3 processes, each with a private page directory, 16 KB kernel stack, descriptor table, and working directory. The `int 0x80` syscall layer provides process, file, pipe, directory, stat, and shell console operations. User programs can be written in freestanding C (`libc/`), modern `#![no_std]` Rust (`userland/rust/nyxrt.rs`), Assembly, or NyxC.

## Address Space Layout

| Range | Purpose |
|---|---|
| `0x00000000 - 0x04000000` | Kernel identity map (shared, supervisor-only; null page guarded) |
| `0x04000000 - 0x08000000` | User address space: ELF `PT_LOAD` segments, user stack, guard page |
| `0x07FF8000 - 0x08000000` | User stack (8 zeroed writable pages = 32 KB) |
| `0x07FF7000` | Unmapped stack guard page |
| `0xC0000000 - 0xC1000000` | Kernel demand-paging zone (shared) |

User stack layout created at spawn/exec: strings are pushed near `0x08000000`, followed by `[argc][argv ptrs...][NULL][envp ptrs...][NULL]`; `ESP` points at `argc`. `libc/crt0.asm` parses this block, aligns the stack, calls `__libc_start`, stores `environ`, and invokes `main(argc, argv, envp)`.

## ELF32 Loader (`rust/src/elf.rs`)

`elf::load(pd_phys, image) -> Result<entry, errno>` validates ELF32 little-endian `ET_EXEC` / `EM_386` headers and maps each `PT_LOAD` segment into the target page directory:

- Frames are zeroed and mapped `PAGE_USER`, plus `PAGE_WRITABLE` for writable segments.
- File bytes are copied through the identity map (physical memory below 64 MB is directly accessible), so the target directory does not need to be active.
- `p_memsz > p_filesz` BSS is zero-initialized; overlapping segments or out-of-range virtual addresses return `-ENOEXEC` (`-8`).

## Initrd Programs (`rust/src/initrd.rs`)

At boot, `initrd::init()` copies embedded ELF images into RamFS under `/bin/<name>` via `vfs::write_file_ramfs_only`, so shell execution and `execve` resolve through normal VFS paths without consuming persistent NyxFS slots. `tools/generate_initrd.py` includes:

- **Assembly**: `forktest` — forks, child exits 42, parent reaps and exits 0.
- **C (`userland/*.c` + `libc/`)**: `demo` (self-test covering argv/envp, cwd, files, stat/lseek, pipes/dup2, COW fork, shared offsets, `execve`), plus `hello`, `echo`, `pwd`, `cat`, `wc`, and `env`.
- **Rust (`userland/rust/*.rs` + `nyxrt.rs`)**: `rhello`, `rstat`, and `rhead`.
- **Rust Shell (`userland/sh/`)**: `nsh` — primary Ring 3 interactive shell (`/bin/nsh`, ~46 KB stripped), launched and supervised by kernel PID 1. Supports `-c <command>` for non-interactive subshells.
- **NyxC**: Any programs compiled from the optional sibling repository `../NyxC` (deduplicated against names already registered above).

## Shared ABI (`include/uapi/` & `rust/src/uapi.rs`)

Syscall numbers, `struct stat`, `ST_TYPE_*`, and `errno` codes are centralized so kernel and userland stay synchronized:

- `rust/src/uapi.rs` — single Rust source of truth used by `rust/src/syscall.rs` and directly re-included by `userland/rust/nyxrt.rs`.
- `include/uapi/{syscall,stat,errno}.h` — C UAPI headers included by `libc/syscall.c`, `libc/include/sys/stat.h`, and `libc/include/errno.h`.

## libc & Rust Userland SDK

- **`libc/`** provides freestanding C headers and wrappers for the syscall table (see [System Calls](syscalls.md)), plus `crt0`, basic string/memory routines, and `putchar`/`puts`. C programs are linked with `userland/user.ld` using `-mno-sse -mno-mmx -mno-sse2 -Iinclude`.
- **`userland/rust/nyxrt.rs`** provides a zero-C `#![no_std]` Rust runtime and safe syscall SDK:
  - Pure-Rust `_start` via `global_asm!`, `#[panic_handler]`, and minimal compiler intrinsics (`memcpy`, `memmove`, `memset`, `memcmp`, `bcmp`, `strlen`).
  - `Result<T>` error handling, RAII `OwnedFd` (closes automatically on drop), `Args` / `Env` zero-allocation iterators (`env.get("USER")`), `core::fmt::Write` macros (`print!`, `println!`, `eprint!`, `eprintln!`), and `entry!(main)`.
  - Compiled with `USER_RUST_FLAGS` (`-C opt-level=s -C debuginfo=0 -C codegen-units=1`) and linked with `--gc-sections -s -u _start` so each Rust ELF stays compact (~15–23 KB).

## Process Life Cycle

- **Spawn (`spawn_elf_args`)**: allocates a task slot, clones a clean kernel page directory, loads ELF segments, maps eight stack pages (32 KB), builds argv/envp stack layout, initializes stdio FDs, copies the parent cwd, and registers a Ring 3 frame.
- **fork (`EAX=2`, Ring 3 only)**: clones the address space with copy-on-write (`vmm::clone_directory_cow`), retains shared open file descriptions (`FdTable::fork_clone`), copies cwd, and resumes the child with `EAX = 0`. Writes to shared pages trigger page-fault COW breaking; kernel writes to user COW pages break them through writable translation.
- **execve (`EAX=11`)**: reads path, argv, and envp safely from user memory, loads a fresh ELF image and stack layout into a new address space, switches CR3, releases the old address space, and rewrites the syscall frame to enter Ring 3 at the ELF entry point. Descriptors and cwd are preserved.
- **exit (`EAX=1`, Ring 3 only)**: closes descriptors, frees the address space, wakes/records status for the parent, reparents or reaps children, and resumes the next ready task without returning through `iret`.
- **waitpid (`EAX=7`, Ring 3 only)**: reaps a matching zombie child, writes its exit code through the parent page directory, blocks until a child exits, or returns `-ECHILD`.
- **chdir/getcwd**: each task stores a `[u8; 128]` cwd; syscalls resolve relative paths against it. Shell `cd` updates both the shell VFS cwd and its task cwd.

## Shell Integration

At boot, kernel PID 1 launches `/bin/nsh` in Ring 3 and respawns it if it exits or crashes. Inside `/bin/nsh`:
- Standalone `/bin/*` ELFs (e.g. `hello`, `rhello`, `rstat`, `rhead`, `demo`, `forktest`, NyxC binaries, nested `nsh`), or any command containing `/`, run via real `fork()` + `execve()` + `waitpid()`.
- Kernel-hosted hardware, network, and Rich-Canvas commands run via `SYS_KERNEL_EXEC` for 1:1 parity with Ring 0; piped/redirected commands still `fork()` and wire FD 0/1 across Ring 0 ↔ Ring 3.
- Unhandled Ring 3 page faults print `[SEGFAULT] PID ...` and terminate only the offending process (`exit 139`), leaving `/bin/nsh` and the kernel alive.

## Verification

Headless QEMU test using the monitor (the shell reads simulated keyboard input):

```text
run demo alpha beta         # C libc self-test: demo: ALL PASSED, exit 0
run forktest                # ASM fork/exit/waitpid test, exit 0
run hello arg1 arg2         # C greeting + PID + args
run echo -n halo            # C echo without trailing newline
run pwd                     # C getcwd
run cat /motd               # C read file or stdin
run wc /motd                # C line/word/byte count
run env                     # C print envp
run rhello satu dua         # Rust greeting + user@host + cwd + args
run rstat /motd /bin/rhello # Rust stat metadata inspector
run rhead -n 5 /motd        # Rust first N lines
```

Serial logs confirm spawns, COW page breaks, task exits, and shell reaping (`Shell reaped child <pid> (exit code 0).`).

## Current Limits

- No heap syscalls (`brk`/`mmap`), signals, threads, dynamic loader, or shebang/interpreter support.
- No `FD_CLOEXEC`; all open descriptors survive `execve`.
- User programs access VFS through syscalls only; no POSIX shared memory or terminal line discipline/TTY layer.
- The identity map covers 64 MB and physical memory is configured as 32 MB; frame copies rely on that bound.
