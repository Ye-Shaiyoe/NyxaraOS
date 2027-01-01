# Ikhtisar Arsitektur Sistem

Nyxara adalah sistem operasi hibrida x86 32-bit mirip Unix (Unix-like) yang dirancang dengan pemisahan tanggung jawab yang rapi: abstraksi perangkat keras tingkat rendah diimplementasikan dalam C *freestanding* dan Assembly NASM, dipadukan dengan primitif kernel yang aman dan sistem shell yang ditulis dalam Rust *freestanding* (`#![no_std]`).

```
+-------------------------------------------------------------+
|                        Shell Nyxara                         |
|   (Konsol Interaktif Rust, Editor Baris, Alat Bawaan)       |
+-------------------------------------------------------------+
                               |
+-------------------------------------------------------------+
|                      Inti Kernel Rust                       |
|   (PMM, VMM Paging, Heap Allocator, VFS, Network Stack,     |
|              System Call & Dispatcher Perintah)             |
+-------------------------------------------------------------+
                               |  Jembatan FFI (konvensi panggilan C)
+-------------------------------------------------------------+
|              Hardware Abstraction Layer (HAL)               |
|      (GDT, IDT, PIC 8259, Timer PIT, Serial COM1, PCI,      |
|              NIC RTL8139, Input PS/2, VGA/LFB)              |
+-------------------------------------------------------------+
                               |
+-------------------------------------------------------------+
|                 Assembly Glue & Bootloader                  |
|          (boot/boot.asm MBR, boot/kernel_entry.asm)         |
+-------------------------------------------------------------+
                               |
+-------------------------------------------------------------+
|                     x86 Bare Metal / QEMU                   |
+-------------------------------------------------------------+
```

## Filosofi Desain Hibrida

1. **Hardware Abstraction Layer dalam C (`hal/`)**
   - Manipulasi perangkat keras secara langsung (Port I/O, mask register bitwise, struktur deskriptor).
   - Runtime C minimal tanpa pustaka standar (`-ffreestanding -nostdlib`).
   - Manipulasi string mandiri (`memcpy`, `memset`, `strlen`) yang sesuai dengan ABI C standar.

2. **Logika & Subsistem Kernel dalam Rust (`rust/src/`)**
   - Jaminan keamanan tinggi: abstraksi zero-cost, pattern matching, opsi bounds-checking, dan ownership ketat untuk state internal.
   - Abstraksi modern standar melalui `alloc` (vektor dinamis, string, dan struktur boxed).
   - Implementasi jaringan yang kaya (Ethernet, ARP, IPv4, ICMP, UDP, TCP, DHCP, DNS, HTTP) tanpa bergantung pada libc.

3. **Jembatan FFI (`extern "C"`)**
   - Driver perangkat keras mengekspos fungsi ABI C (`timer_get_ticks`, `serial_puts`, `keyboard_getchar`, `rtl8139_send_packet`).
   - Inti kernel Rust mengonsumsi fungsi-fungsi ini secara langsung melalui deklarasi `extern "C"`.
   - Entry point assembly terhubung langsung ke C (`kmain`), yang kemudian meratakan stack dan masuk ke Rust (`nyxara_rust_main`).

## Privilege Ring dan Mode CPU

| Mode CPU / Ring | Komponen | Peran |
|---|---|---|
| **Ring 0 (Supervisor)** | Assembly Glue | Inisialisasi CPU, pemuatan GDT/IDT, kontrol CR0/CR4, vektorisasi interrupt |
| **Ring 0 (Supervisor)** | Driver HAL (C) | Pemrograman perangkat langsung (port I/O, PIC, PIT, UART, PCI, NIC) |
| **Ring 0 (Supervisor)** | Inti Kernel (Rust) | Tabel paging (CR3), alokasi frame, VFS, jaringan, editor baris |
| **Ring 3 (Prototipe)** | Task demo pengguna | Masuk melalui `iret` dan memanggil kernel melalui `int 0x80`; isolasi per-proses tetap menjadi pekerjaan mendatang |

## Spesifikasi Teknis Utama

- **Arsitektur Target**: x86 Protected Mode 32-bit (target `i686-unknown-linux-gnu`).
- **Dukungan Memori Fisik**: Hingga 128 MB DRAM fisik yang dikelola melalui frame halaman bitmap 4 KB.
- **Memori Virtual**: Paging x86 2 tingkat (Page Directory dan Page Tables), dengan identity mapping kernel 64 MB dan rentang demand-paging khusus (`0xC0000000..0xC1000000`).
- **Interrupt**: Remap PIC 8259 (IRQ 0-15 ke vektor 32-47), 32 vektor exception CPU, ditambah trap gate `int 0x80` untuk syscall POSIX.
- **Mode Tampilan**: Mode teks VGA 80x25 (`0xB8000`) dan mode VBE Linear Framebuffer (800x600x32 atau 1024x768x32).
- **Perangkat Keras Jaringan**: Realtek RTL8139 PCI Fast Ethernet (10/100 Mbps).
