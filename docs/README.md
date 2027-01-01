# Nyxara OS Documentation

Welcome to the official documentation for **Nyxara OS**, a hybrid Unix-like operating system built from scratch for x86 (32-bit Protected Mode). Nyxara combines low-level hardware control using C and Assembly with the safety, modern abstractions, and expressive design of freestanding Rust (`#![no_std]`).

> Indonesian documentation is available in [`docs-indonesia/`](docs-indonesia/README.md).

## Documentation Index

### 1. [System Architecture](architecture/overview.md)
Foundational design principles, privilege boundaries, memory maps, storage architecture, and system life-cycle.
- [Architecture Overview](architecture/overview.md) - Hybrid model, component breakdown, and design philosophy.
- [Memory Layout](architecture/memory-layout.md) - Physical and virtual address spaces, segment descriptors, and paging structures.
- [Execution Flow](architecture/execution-flow.md) - End-to-end boot sequence from MBR reset vector to PID 1 launching Ring 3 `/bin/nsh`.
- [NyxFS Persistent Filesystem](architecture/nyxfs.md) - On-disk superblock/bitmap layout, ATA PIO block layer, and file descriptor integration.

### 2. [Bootloader Subsystem](bootloader/mbr.md)
Low-level firmware hand-off, disk reading, mode switching, and CPU state initialization.
- [Master Boot Record (MBR)](bootloader/mbr.md) - 16-bit real mode, unreal-mode LBA chunk loader (`0x200000`), A20 gate, VBE modes, and protected mode switch.
- [Kernel Entry & Stubs](bootloader/kernel-entry.md) - 32-bit protected mode entry, stack allocation, SSE/FPU initialization, and ISR/IRQ assembly trampolines.

### 3. [Hardware Abstraction Layer (HAL)](hal/overview.md)
C-based driver ecosystem interfacing directly with x86 motherboard logic and peripherals.
- [HAL Overview & Freestanding C](hal/overview.md) - Types, memory primitives (`memcpy`, `memset`), and hardware interface contracts.
- [GDT, IDT & Interrupt Dispatcher](hal/gdt-idt.md) - Segment descriptors, PIC 8259 remap, and the 256-entry interrupt descriptor table.
- [Port I/O & Serial COM1](hal/io-serial.md) - Port I/O instructions (`inb`, `outb`) and UART 16550 serial debugging output.
- [Timers & Real-Time Clock](hal/timers-interrupts.md) - PIT 8254 100Hz system tick and CMOS/RTC calendar clock driver.
- [Input Drivers](hal/input.md) - PS/2 Keyboard scancode processor and PS/2 Mouse streaming packet decoder.
- [Video Drivers](hal/video.md) - VGA 80x25 text console buffer and VBE linear framebuffer (LFB) mode.
- [PCI Bus & Network Interface](hal/pci-network.md) - PCI configuration space scanner and Realtek RTL8139 Fast Ethernet driver.
- [ATA PIO Storage & Disk Wrapper](hal/storage-ata.md) - Primary IDE LBA28 PIO driver (`hal/ata.c`) and Rust block wrapper (`rust/src/disk.rs`).

### 4. [Rust Device Drivers](drivers/README.md)
Pure-Rust (`#![no_std]`) device drivers built on top of PMM, VMM, and x86 port/MMIO primitives.
- [Rust Device Drivers (`drivers/`)](drivers/README.md) - PCI bus enumerator, Intel E1000 NIC, SATA AHCI 1.0 controller, Sound Blaster 16 ISA audio, QEMU targets, and shell diagnostics.

### 5. [Kernel Subsystems](kernel/overview.md)
Core operating system logic implemented in safe, idiomatic Rust with explicit FFI bridges.
- [Kernel Core Overview](kernel/overview.md) - C `kmain` handoff, Rust entry point, and custom panic handler.
- [CPU Identification (`CPUID`)](kernel/cpu.md) - Processor capability detection, vendor string, and brand string extraction.
- [Physical Memory Manager (PMM)](kernel/pmm.md) - Frame allocator using a bitmap, tracking physical memory pages (4KB).
- [Virtual Memory Manager (VMM)](kernel/vmm.md) - Two-level x86 paging, identity mapping, demand paging, COW fork, and Ring 3 page-fault isolation (ISR 14).
- [Kernel Heap Allocator](kernel/heap.md) - Global allocator implementation enabling dynamic allocations (`alloc::vec`, `alloc::string`).
- [Unix-like System Calls](kernel/syscalls.md) - Software interrupt `int 0x80`, centralized `uapi` (`rust/src/uapi.rs` & `include/uapi/`), file/pipe/dir/console syscalls, and process management.
- [File Descriptor Table](kernel/file-descriptors.md) - Per-task `FdTable`, open flags, descriptor limits, and error codes (`rust/src/fd.rs`).
- [Processes, Scheduler & Ring 3](kernel/processes.md) - Round-robin scheduler, per-task kernel stacks and TSS updates, Ring 3 transitions, and the task life cycle.
- [Userland: ELF, libc, Rust SDK, `/bin/nsh`, `fork` & `execve`](kernel/userland.md) - ELF32 loader, C utilities (`libc/`), `#![no_std]` Rust userland (`userland/rust/nyxrt.rs`), Ring 3 shell (`userland/sh/`), initrd `/bin` programs, and process life cycle.
- [Initial Ramdisk (`initrd`)](kernel/initrd.md) - Build-time generator (`tools/generate_initrd.py`) and boot-time `/bin` registration (`rust/src/initrd.rs`).
- [Virtual File System (VFS)](kernel/vfs.md) - Inode abstraction, RamFS/NyxFS integration, and device nodes (`/dev/tty`).
- [ACPI Subsystem & Hardware Topology](kernel/acpi.md) - RSDP/RSDT discovery, MADT APIC topology, CPU counting, and ACPI reboot/poweroff.

### 6. [Network Stack](networking/stack-overview.md)
Modular TCP/IP networking implementation from link layer to application services.
- [Stack Architecture Overview](networking/stack-overview.md) - Layered packet processing model, dual NIC backend (`e1000` / `rtl8139`), and hardware RX/TX ring buffers.
- [Protocols (L2–L4)](networking/protocols.md) - Ethernet frames, ARP cache, IPv4 routing, ICMP Ping, UDP, and TCP state machine.
- [Network Services (L7)](networking/services.md) - DHCP client (DORA), DNS resolver, HTTP client (`curl`), embedded HTTP web server (`httpd`), and Netcat (`nc`).

### 7. [User Interface & Interactive Tools](user-interface/shell.md)
Interactive command console, Unified Rich-Canvas Terminal, text editor, and graphics engine.
- [Interactive Shell (`/bin/nsh`)](user-interface/shell.md) - Ring 3 Rust shell (`userland/sh/`), line editor, persistent history (`/.nyxara_history`), pipelines/redirections, variables/aliases, and kernel-bridge dispatch.
- [Unified Rich-Canvas Terminal](user-interface/rich-canvas.md) - Inline TrueColor widgets, clickable file/action chips, gauges, charts, hex inspector, PPM image viewer, and live shell mouse interactivity.
- [Shell Commands Reference](user-interface/commands-reference.md) - Comprehensive command-line reference for all built-in commands.
- [Command Guide (`command/`)](command/README.md) - Built-in NyxaraOS shell commands guide.
- [Text Editor (`mway`)](user-interface/editor-mway.md) - Full-screen text editor with keybindings, scrolling, and VFS file persistence.
- [Graphics & Canvas (`paint`)](user-interface/graphics-paint.md) - Framebuffer engine, mouse-safe cursor compositor, 8x16 font rendering, and interactive painting app.

### 8. [Development & Maintenance](development/build-system.md)
Engineering workflow, compilation targets, debugging setups, and development standards.
- [Build System & Linker](development/build-system.md) - `config/` build options, multi-language Makefile targets, binary size check, and `linker.ld` (`0x200000`).
- [Prerequisites & Toolchain](development/prerequisites.md) - Cross-compilation tools (NASM, GCC, Rust target `i686-unknown-linux-gnu`, QEMU).
- [NixOS & Toolchain Config](development/nixos.md) - `shell.nix` development shell, `rust-toolchain.toml`, and `rustfmt.toml`.
- [Debugging Guide](development/debugging.md) - GDB remote targets, serial monitor capture, and diagnosing kernel panics.
- [Testing Guide](development/testing.md) - Host unit tests (`line-editor`, `vfs`, `shell`, `canvas`), kernel self-tests, and QEMU smoke tests.
- [Standards & Roadmap](development/roadmap-standards.md) - Code quality rules, directory responsibilities, and future milestones.
