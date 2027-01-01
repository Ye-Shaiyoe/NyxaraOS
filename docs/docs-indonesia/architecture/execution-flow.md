# Alur Eksekusi dan Boot Sistem

Dokumen ini menjelaskan siklus hidup Nyxara OS mulai dari komputer dinyalakan (power-on), serah terima firmware, bootstrap HAL, inisialisasi subsistem Rust, hingga tampilnya prompt shell interaktif.

## Diagram Siklus Hidup Tingkat Tinggi

```
+-------------------------------------------------------------------+
| 1. Fase BIOS                                                      |
|    Power-On Self-Test (POST) -> Baca Sektor 0 (MBR) ke 0x7C00     |
+-------------------------------------------------------------------+
                                  |
+-------------------------------------------------------------------+
| 2. Bootloader Real Mode (boot/boot.asm, 16-bit)                   |
|    - Reset Register Segmen & Atur SP = 0x7C00                     |
|    - Baca Sektor Kernel via LBA Extended Read (int 0x13, AH=0x42) |
|    - Inisialisasi Mode Grafis VBE (800x600 / 1024x768 LFB)        |
|    - Aktifkan Fast A20 Gate via Port 0x92                         |
|    - Muat GDT Sementara & Alihkan CPU ke Protected Mode (CR0.PE)  |
|    - Far Jump ke entry 32-bit (0x200000)                          |
+-------------------------------------------------------------------+
                                  |
+-------------------------------------------------------------------+
| 3. Assembly Glue (boot/kernel_entry.asm, 32-bit)                  |
|    - Atur Segmen Data (0x10) & Puncak Kernel Stack (0x140000)     |
|    - Nolkan bagian .bss (rep stosb)                               |
|    - Aktifkan Instruksi FPU & SSE (CR0.MP, CR4.OSFXSR)            |
|    - Push pointer ke BootInfo (0x9000) & panggil C kmain          |
+-------------------------------------------------------------------+
                                  |
+-------------------------------------------------------------------+
| 4. Hardware Abstraction Layer C (kernel/kmain.c, hal/)            |
|    - gdt_init()       : Flat GDT + deskriptor TSS                 |
|    - idt_init()       : 256 gate, remap PIC 8259 (32..47)         |
|    - fb_init()        : Deteksi LFB atau fallback ke VGA 80x25    |
|    - serial_init()    : UART 16550 COM1 @ 38400 baud              |
|    - timer_init(100)  : PIT 8254 Channel 0 (100 Hz, tick 10ms)    |
|    - keyboard_init()  : Keyboard PS/2 IRQ 1 dengan ring buffer    |
|    - mouse_init()     : Parser paket streaming Mouse PS/2 IRQ 12  |
|    - pci_init()       : Enumerasi perangkat bus PCI               |
|    - rtl8139_init()   : Inisialisasi NIC RTL8139 Fast Ethernet    |
|    - rtc_init()       : Baca Real-Time Clock dari register CMOS   |
|    - sti()            : Aktifkan interrupt perangkat keras        |
|    - Ratakan stack ke 16 byte dan panggil nyxara_rust_main        |
+-------------------------------------------------------------------+
                                  |
+-------------------------------------------------------------------+
| 5. Inti Kernel Rust (rust/src/lib.rs)                             |
|    - pmm::init()      : Bitmap Physical Frame Allocator (32 MB)   |
|    - heap::init()     : Kernel Heap Dinamis 6 MB untuk `alloc`    |
|    - vmm::init()      : Paging 2 Tingkat, Page Dir (CR3), CR0.PG  |
|    - syscall::init()  : Daftarkan ISR 128 untuk trap `int 0x80`   |
|    - vfs::init()      : Inisialisasi integrasi RamFS + NyxFS      |
|    - initrd::init()   : Daftarkan ELF /bin/* tersemat (incl. nsh) |
|    - net::init()      : Inisialisasi konfigurasi jaringan & ARP   |
|    - vmm::test_vmm()  : Self-test identity dan demand paging      |
|    - process::init()  : Mulai scheduler round-robin (PID 1)       |
+-------------------------------------------------------------------+
                                  |
+-------------------------------------------------------------------+
| 6. Shell Userland Ring 3 (userland/sh/ -> /bin/nsh)               |
|    - Tampilkan Banner ASCII Art & Chip Cepat Rich-Canvas          |
|    - PID 1 menjalankan /bin/nsh (PID 2) di Ring 3 & mengawasinya  |
|    - /bin/nsh menjalankan REPL via SYS_POLL_EVENT/SYS_CONSOLE_CTL |
|    - ELF eksternal via fork/pipe/dup2/execve/waitpid              |
|    - Fallback ke rust/src/shell.rs hanya jika /bin/nsh tidak ada  |
+-------------------------------------------------------------------+
```

## Detail Transisi Langkah demi Langkah

### 1. Serah Terima BIOS ke MBR
- BIOS sistem menyelesaikan pengujian perangkat keras dan membaca sektor fisik pertama (512 byte) dari drive bootable ke alamat fisik `0x0000:0x7C00`.
- BIOS meneruskan indeks drive boot di register CPU `DL` (biasanya `0x80` untuk hard drive/disk image).
- Eksekusi dimulai di `boot/boot.asm` dengan instruction pointer `0x7C00`.

### 2. Memuat Kernel melalui BIOS LBA
- Sektor floppy/disk tidak dapat dibaca dalam satu panggilan BIOS jika ukuran image melampaui batas track. MBR Nyxara menggunakan loop chunk LBA:
  - Memanggil fungsi BIOS Extended Read `int 0x13, AH=0x42` menggunakan Disk Address Packet (DAP).
  - Membaca dalam potongan (chunk) 64 sektor (32 KB per chunk) untuk menghindari overflow batas segmen 64 KB.
  - Menaikkan pointer segmen memori secara bertahap (`dap_segment += num_sectors * 32`) hingga seluruh sektor kernel termuat ke memori mulai dari alamat fisik `0x00010000`.

### 3. Transisi ke Protected Mode 32-bit
- A20 gate diaktifkan melalui port `0x92` untuk mencegah wrap-around memori 1 MB.
- Flat Global Descriptor Table dimuat menggunakan `lgdt`.
- Bit 0 (`PE` - Protection Enable) pada `CR0` diatur ke 1.
- Far jump (`jmp 0x08:protected_mode_entry`) membersihkan antrean prefetch 16-bit dan menserialisasi eksekusi pipeline dalam mode 32-bit.

### 4. Inisialisasi Stack dan Lingkungan
- Register segmen (`DS`, `ES`, `FS`, `GS`, `SS`) diberi selector `0x10` (Kernel Data).
- Assembly glue menginisialisasi segmen BSS menjadi nol untuk memenuhi ekspektasi standar bahasa C dan Rust.
- Register kontrol FPU dan dukungan SSE dikonfigurasi pada `CR0` dan `CR4`.

### 5. Transisi ke Inti Rust
- Fungsi C `kmain` menjalankan seluruh inisialisasi perangkat keras yang diperlukan selagi interrupt dikelola dengan rapi.
- Setelah seluruh driver terverifikasi melalui logging serial COM1, `kmain` meratakan stack pointer ke batas 16-byte sesuai ABI System V i386 sebelum memanggil `nyxara_rust_main`.
- Rust mengambil kendali penuh atas alokasi memori sistem, tabel paging, state VFS, dan interaksi konsol.
- Setelah self-test VMM, `process::init()` memulai scheduler round-robin (PID 1), menjalankan smoke test boot `int 0x80`, menginisialisasi state shell kernel, dan menjalankan `/bin/nsh` di Ring 3 (`spawn_elf_args`). PID 1 menunggu dalam loop pengawasan dan menjalankan ulang `/bin/nsh` jika proses tersebut keluar atau mengalami fault. Lihat [Proses, Scheduler & Ring 3](../kernel/processes.md) dan [Userland](../kernel/userland.md).
