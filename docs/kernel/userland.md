# Userland: ELF Programs, libc, `fork`, `execve` & `waitpid`

Nyxara runs ELF32 i386 executables as Ring 3 processes, each with a private page directory, 16 KB kernel stack, descriptor table, and working directory. The int `0x80` syscall layer provides process, file, pipe, directory, and stat operations, and a minimal freestanding C library in `libc/` supports C user programs.

## Address Space Layout

| Range | Purpose |
|---|---|
| `0x00000000 - 0x04000000` | Kernel identity map (shared, supervisor-only; null page guarded) |
| `0x04000000 - 0x08000000` | User address space: ELF `PT_LOAD` segments, user stack, guard page |
| `0x07FFE000 - 0x08000000` | User stack (two zeroed writable pages) |
| `0x07FFD000` | Unmapped stack guard page |
| `0xC0000000 - 0xC1000000` | Kernel demand-paging zone (shared) |

User stack layout created at spawn/exec: strings are pushed near `0x08000000`, followed by `[argc][argv ptrs...][NULL][envp ptrs...][NULL]`; `ESP` points at `argc`. `libc/crt0.asm` parses this block, aligns the stack, calls `__libc_start`, stores `environ`, and invokes `main(argc, argv, envp)`.

## ELF32 Loader (`rust/src/elf.rs`)

`elf::load(pd_phys, image) -> Result<entry, errno>` validates ELF32 little-endian `ET_EXEC` / `EM_386` headers and maps each `PT_LOAD` segment into the target page directory:

- Frames are zeroed and mapped `PAGE_USER`, plus `PAGE_WRITABLE` for writable segments.
- File bytes are copied through the identity map (physical memory below 64 MB is directly accessible), so the target directory does not need to be active.
- `p_memsz > p_filesz` BSS is zero-initialized; overlapping segments or out-of-range virtual addresses return `-ENOEXEC` (`-8`).

## Initrd Programs (`rust/src/initrd.rs`)

At boot, `initrd::init()` copies embedded ELF images into RamFS under `/bin/<name>`, so shell execution and `execve` resolve through normal VFS paths. `tools/generate_initrd.py` includes:

- `forktest` — assembly test that forks, child exits 42, parent reaps and exits 0.
- `demo` — libc self-test linked against `libc/`, verifying argv/envp, cwd, files, stat/lseek, pipes/dup2, COW fork, inherited shared offsets, and `execve`.
- Any NyxC-generated programs present from the external `../NyxC` examples (`hello`, `01_hello`..`09_struct`).

## libc

`libc/` provides freestanding headers and wrappers for the syscall table (see [System Calls](syscalls.md)), plus `crt0`, basic string/memory routines, and `putchar`/`puts`. `build/demo.elf` is linked with `userland/user.ld` and uses `-mno-sse -mno-mmx -mno-sse2`.

## Process Life Cycle

- **Spawn (`spawn_elf_args`)**: allocates a task slot, clones a clean kernel page directory, loads ELF segments, maps two stack pages, builds argv/envp stack layout, initializes stdio FDs, copies the parent cwd, and registers a Ring 3 frame.
- **fork (`EAX=2`, Ring 3 only)**: clones the address space with copy-on-write (`vmm::clone_directory_cow`), retains shared open file descriptions (`FdTable::fork_clone`), copies cwd, and resumes the child with `EAX = 0`. Writes to shared pages trigger page-fault COW breaking; kernel writes to user COW pages break them through writable translation.
- **execve (`EAX=11`)**: reads path, argv, and envp safely from user memory, loads a fresh ELF image and stack layout into a new address space, switches CR3, releases the old address space, and rewrites the syscall frame to enter Ring 3 at the ELF entry point. Descriptors and cwd are preserved.
- **exit (`EAX=1`, Ring 3 only)**: closes descriptors, frees the address space, wakes/records status for the parent, reparents or reaps children, and resumes the next ready task without returning through `iret`.
- **waitpid (`EAX=7`, Ring 3 only)**: reaps a matching zombie child, writes its exit code through the parent page directory, blocks until a child exits, or returns `-ECHILD`.
- **chdir/getcwd**: each task stores a `[u8; 128]` cwd; syscalls resolve relative paths against it. Shell `cd` updates both the shell VFS cwd and its task cwd.

## Shell Integration

Typing a program name (with arguments) or `run <program> [args...]` resolves the binary through `$PATH` or an explicit path, spawns it with the shell arguments as `argv` and current shell variables as `envp`, and blocks in `wait_kernel(pid)` until it exits. Foreground output is captured by the shell pipeline/redirection layer when active.

## Verification

Headless QEMU test using the monitor (the shell reads simulated keyboard input):

```text
run demo alpha beta      # prints demo: ALL PASSED, exit 0
run forktest             # fork/exit/waitpid test, exit 0
```

Serial logs confirm spawns, COW page breaks, task exits, and shell reaping (`Shell reaped child <pid> (exit code 0).`).

## Current Limits

- No heap syscalls (`brk`/`mmap`), signals, threads, dynamic loader, or shebang/interpreter support.
- No `FD_CLOEXEC`; all open descriptors survive `execve`.
- User programs access VFS through syscalls only; no POSIX shared memory or terminal line discipline/TTY layer.
- The identity map covers 64 MB and physical memory is configured as 32 MB; frame copies rely on that bound.
