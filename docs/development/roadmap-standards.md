# Standards, Workspace Roles & Roadmap

This document defines the engineering standards, directory responsibilities, and future architectural milestones for Nyxara OS.

## Strict Code Style Standards

Nyxara enforces a clean, minimalistic, and maintainable codebase as specified in `CLAUDE.md`:

1. **No AI Slop / Over-commenting**
   - Redundant or obvious comments are prohibited (e.g. repeating function names in docstrings or commenting lines like `// initialize x`).
   - Comments must be reserved exclusively for non-obvious hardware behaviors, register bitmasks, or complex low-level algorithms.

2. **No Heavy ASCII Separators**
   - Decorative dividers such as `// ==========================`, `/* ----------------- */`, or `##########` are strictly forbidden in new code.
   - Clean, standard spacing and concise markdown headers must be used instead.

3. **Code Conciseness & Language Policy**
   - **Rust**: `#![no_std]`, `#![no_main]`. Encapsulate hardware access in safe abstractions with explicit, minimal `unsafe` blocks.
   - **C**: Freestanding compilation (`-ffreestanding -nostdlib`). Use explicit fixed-width integers (`uint32_t`, `size_t`) from `hal/types.h`.
   - **Assembly**: NASM syntax with minimal boilerplate.

---

## Directory Roles & Workspace Architecture

The repository is divided into focused directories to separate responsibilities:

| Directory | Purpose & Status |
|---|---|
| **`boot/`** | Active. 16-bit MBR loader (`boot.asm`) and 32-bit protected mode entry (`kernel_entry.asm`). |
| **`hal/`** | Active. Hardware Abstraction Layer in C (GDT, IDT, PIC, PIT, UART, PCI, RTL8139, VGA/LFB, PS/2). |
| **`kernel/`** | Active. Kernel initialization (`kmain.c`) and C-to-Rust calling trampolines. |
| **`rust/`** | Active. Core Rust kernel (PMM, Heap, VMM Paging, Syscalls, VFS, Config, UAPI, Network Stack, Shell, Editor). |
| **`drivers/`** | Planned. Future standalone driver plugins (currently active drivers live in `hal/`). |
| **`libc/`** | Active. Freestanding C runtime, crt0, string/stdio helpers, and syscall wrappers for Ring 3 C programs. |
| **`userland/`** | Active. ELF32 Ring 3 programs in Assembly (`forktest.asm`), C (`demo`, `hello`, `echo`, `pwd`, `cat`, `wc`, `env`), and modern `#![no_std]` Rust (`userland/rust/nyxrt.rs`, `rhello`, `rstat`, `rhead`). |
| **`fs/`** | Active. Persistent NyxFS filesystem (`fs/nyxfs/`) backed by ATA PIO disk I/O. |
| **`include/`** | Active. Shared C UAPI headers (`include/uapi/{syscall,stat,errno}.h`) synchronized with `rust/src/uapi.rs`. |
| **`tests/`** | Active. Four host-run Rust unit test suites (`line-editor`, `vfs`, `shell`, `canvas` — 19 tests total). |
| **`tools/`** | Active. Initrd generation (`generate_initrd.py`), image packaging, and development utilities. |
| **`config/`** | Active. Centralized build options (`build.mk`) and C configuration constants/feature flags (`nyxara.h`). |

---

## Architectural Roadmap

### Phase 1: Preemptive Multitasking & Scheduler
**Status: Implemented prototype.** `rust/src/process.rs` has a fixed-size task table, Ready/Running/Blocked/Zombie states, a five-tick round-robin quantum, sleep/wakeup, per-task kernel stacks, IRQ-frame switching, resource cleanup, and reaping. Signals, priorities, and production worker threads remain future work. See [Processes, Scheduling, and Ring 3](../kernel/processes.md).

### Phase 2: Ring 3 Userland Process Isolation
**Status: Core isolation implemented.** Tasks have private page directories with COW fork, per-task `esp0` kernel stacks, per-process FDs/cwd, validated syscall pointers, `fork`/`execve`/`waitpid`/`exit`, pipes/dup2, stat/lseek/getcwd/chdir, and a shared open-file description table. A complete POSIX surface (signals, mmap/brk, threads, terminal layer) remains future work. See [Userland](../kernel/userland.md).

### Phase 3: ELF Binary Executable Loader
**Status: Implemented.** `rust/src/elf.rs` parses ELF32 i386 `PT_LOAD` segments, maps them into per-process address spaces, builds argv/envp stack blocks, and enters Ring 3 via `iret` through `fork`/`execve`.

### Phase 4: Persistent Block Storage & Filesystems
- Implement ATA/IDE PIO and AHCI disk controllers.
- Develop an ext2 and FAT32 filesystem driver in Rust, mounting onto the existing VFS node tree.
- Persist shell user files across reboots and QEMU sessions.
