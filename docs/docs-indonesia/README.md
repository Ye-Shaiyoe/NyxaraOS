# Dokumentasi Nyxara OS

Selamat datang di dokumentasi resmi **Nyxara OS**, sistem operasi hibrida mirip Unix (Unix-like) yang dibangun dari nol untuk arsitektur x86 (Protected Mode 32-bit). Nyxara memadukan kontrol perangkat keras tingkat rendah menggunakan C dan Assembly dengan keamanan, abstraksi modern, serta desain ekspresif dari Rust *freestanding* (`#![no_std]`).

> Dokumentasi Bahasa Inggris tersedia di [`docs/`](../README.md).

## Indeks Dokumentasi

### 1. [Arsitektur Sistem](architecture/overview.md)
Prinsip desain fundamental, batas privilege, peta memori, arsitektur penyimpanan, dan siklus hidup sistem.
- [Ikhtisar Arsitektur](architecture/overview.md) - Model hibrida, rincian komponen, dan filosofi desain.
- [Tata Letak Memori](architecture/memory-layout.md) - Ruang alamat fisik dan virtual, deskriptor segmen, dan struktur paging.
- [Alur Eksekusi](architecture/execution-flow.md) - Urutan boot end-to-end dari reset vector MBR hingga PID 1 menjalankan `/bin/nsh` di Ring 3.
- [Filesystem Persisten NyxFS](architecture/nyxfs.md) - Tata letak superblock/bitmap pada disk, lapisan blok ATA PIO, dan integrasi file descriptor.

### 2. [Subsistem Bootloader](bootloader/mbr.md)
Serah terima firmware tingkat rendah, pembacaan disk, perpindahan mode, dan inisialisasi state CPU.
- [Master Boot Record (MBR)](bootloader/mbr.md) - Real mode 16-bit, loader chunk LBA unreal-mode (`0x200000`), A20 gate, mode VBE, dan perpindahan ke protected mode.
- [Kernel Entry & Stub](bootloader/kernel-entry.md) - Entry protected mode 32-bit, alokasi stack, inisialisasi SSE/FPU, serta trampoline assembly ISR/IRQ.

### 3. [Hardware Abstraction Layer (HAL)](hal/overview.md)
Ekosistem driver berbasis C yang berinteraksi langsung dengan logika motherboard x86 dan periferal.
- [Ikhtisar HAL & Freestanding C](hal/overview.md) - Tipe data, primitif memori (`memcpy`, `memset`), dan kontrak antarmuka perangkat keras.
- [GDT, IDT & Interrupt Dispatcher](hal/gdt-idt.md) - Deskriptor segmen, remap PIC 8259, dan interrupt descriptor table dengan 256 entri.
- [Port I/O & Serial COM1](hal/io-serial.md) - Instruksi port I/O (`inb`, `outb`) dan output debugging serial UART 16550.
- [Timer & Real-Time Clock](hal/timers-interrupts.md) - Tick sistem PIT 8254 100Hz dan driver jam kalender CMOS/RTC.
- [Driver Input](hal/input.md) - Pemroses scancode Keyboard PS/2 dan dekoder paket streaming Mouse PS/2.
- [Driver Video](hal/video.md) - Buffer konsol teks VGA 80x25 dan mode linear framebuffer (LFB) VBE.
- [Bus PCI & Antarmuka Jaringan](hal/pci-network.md) - Pemindai ruang konfigurasi PCI dan driver Realtek RTL8139 Fast Ethernet.
- [Penyimpanan ATA PIO & Wrapper Disk](hal/storage-ata.md) - Driver Primary IDE LBA28 PIO (`hal/ata.c`) dan wrapper blok Rust (`rust/src/disk.rs`).

### 4. [Driver Perangkat Rust](drivers/README.md)
Driver perangkat murni Rust (`#![no_std]`) yang dibangun di atas PMM, VMM, serta primitif port/MMIO x86.
- [Driver Perangkat Rust (`drivers/`)](drivers/README.md) - Enumerator bus PCI, NIC Intel E1000, pengontrol SATA AHCI 1.0, audio ISA Sound Blaster 16, target QEMU, dan diagnostik shell.

### 5. [Subsistem Kernel](kernel/overview.md)
Logika inti sistem operasi yang diimplementasikan dalam Rust yang aman dan idiomatis dengan jembatan FFI eksplisit.
- [Ikhtisar Inti Kernel](kernel/overview.md) - Serah terima C `kmain`, entry point Rust, dan panic handler kustom.
- [Identifikasi CPU (`CPUID`)](kernel/cpu.md) - Deteksi kapabilitas prosesor, ekstraksi string vendor dan brand string.
- [Physical Memory Manager (PMM)](kernel/pmm.md) - Frame allocator menggunakan bitmap untuk melacak halaman memori fisik (4KB).
- [Virtual Memory Manager (VMM)](kernel/vmm.md) - Paging x86 dua tingkat, identity mapping, demand paging, COW fork, dan isolasi page-fault Ring 3 (ISR 14).
- [Kernel Heap Allocator](kernel/heap.md) - Implementasi global allocator yang memungkinkan alokasi dinamis (`alloc::vec`, `alloc::string`).
- [System Call Mirip Unix](kernel/syscalls.md) - Software interrupt `int 0x80`, `uapi` terpusat (`rust/src/uapi.rs` & `include/uapi/`), syscall file/pipe/dir/konsol, dan manajemen proses.
- [Tabel File Descriptor](kernel/file-descriptors.md) - `FdTable` per-task, flag open, batas descriptor, dan kode error (`rust/src/fd.rs`).
- [Proses, Scheduler & Ring 3](kernel/processes.md) - Scheduler round-robin, kernel stack per-task dan pembaruan TSS, transisi Ring 3, dan siklus hidup task.
- [Userland: ELF, libc, Rust SDK, `/bin/nsh`, `fork` & `execve`](kernel/userland.md) - Loader ELF32, utilitas C (`libc/`), userland Rust `#![no_std]` (`userland/rust/nyxrt.rs`), shell Ring 3 (`userland/sh/`), program `/bin` initrd, dan siklus hidup proses.
- [Initial Ramdisk (`initrd`)](kernel/initrd.md) - Generator waktu build (`tools/generate_initrd.py`) dan registrasi `/bin` saat boot (`rust/src/initrd.rs`).
- [Virtual File System (VFS)](kernel/vfs.md) - Abstraksi inode, integrasi RamFS/NyxFS, dan node perangkat (`/dev/tty`).
- [Subsistem ACPI & Topologi Perangkat Keras](kernel/acpi.md) - Penemuan RSDP/RSDT, topologi APIC MADT, penghitungan CPU, dan reboot/poweroff ACPI.

### 6. [Network Stack](networking/stack-overview.md)
Implementasi jaringan TCP/IP modular dari link layer hingga layanan aplikasi.
- [Ikhtisar Arsitektur Stack](networking/stack-overview.md) - Model pemrosesan paket berlapis, backend NIC ganda (`e1000` / `rtl8139`), dan ring buffer RX/TX perangkat keras.
- [Protokol (L2–L4)](networking/protocols.md) - Frame Ethernet, cache ARP, routing IPv4, ICMP Ping, UDP, dan state machine TCP.
- [Layanan Jaringan (L7)](networking/services.md) - Klien DHCP (DORA), resolver DNS, klien HTTP (`curl`), server web HTTP tersemat (`httpd`), dan Netcat (`nc`).

### 7. [Antarmuka Pengguna & Alat Interaktif](user-interface/shell.md)
Konsol perintah interaktif, Unified Rich-Canvas Terminal, editor teks, dan mesin grafis.
- [Shell Interaktif (`/bin/nsh`)](user-interface/shell.md) - Shell Rust Ring 3 (`userland/sh/`), editor baris, riwayat persisten (`/.nyxara_history`), pipeline/redireksi, variabel/alias, dan dispatch kernel-bridge.
- [Unified Rich-Canvas Terminal](user-interface/rich-canvas.md) - Widget TrueColor inline, chip file/aksi yang dapat diklik, gauge, grafik, inspektor hex, penampil gambar PPM, dan interaktivitas mouse shell secara langsung.
- [Referensi Perintah Shell](user-interface/commands-reference.md) - Referensi baris perintah komprehensif untuk semua perintah bawaan.
- [Panduan Perintah (`command/`)](command/README.md) - Panduan perintah shell bawaan NyxaraOS.
- [Editor Teks (`mway`)](user-interface/editor-mway.md) - Editor teks layar penuh dengan keybinding, scrolling, dan persistensi file VFS.
- [Grafis & Kanvas (`paint`)](user-interface/graphics-paint.md) - Mesin framebuffer, kompositor kursor ramah-mouse, rendering font 8x16, dan aplikasi menggambar interaktif.

### 8. [Pengembangan & Pemeliharaan](development/build-system.md)
Alur kerja rekayasa, target kompilasi, pengaturan debugging, dan standar pengembangan.
- [Sistem Build & Linker](development/build-system.md) - Opsi build `config/`, target Makefile multi-bahasa, pemeriksaan ukuran biner, dan `linker.ld` (`0x200000`).
- [Prasyarat & Toolchain](development/prerequisites.md) - Alat cross-compilation (NASM, GCC, target Rust `i686-unknown-linux-gnu`, QEMU).
- [Konfigurasi NixOS & Toolchain](development/nixos.md) - Shell pengembangan `shell.nix`, `rust-toolchain.toml`, dan `rustfmt.toml`.
- [Panduan Debugging](development/debugging.md) - Target remote GDB, perekaman monitor serial, dan diagnosis kernel panic.
- [Panduan Pengujian](development/testing.md) - Unit test host (`line-editor`, `vfs`, `shell`, `canvas`), self-test kernel, dan smoke test QEMU.
- [Standar & Roadmap](development/roadmap-standards.md) - Aturan kualitas kode, tanggung jawab direktori, dan milestone mendatang.
