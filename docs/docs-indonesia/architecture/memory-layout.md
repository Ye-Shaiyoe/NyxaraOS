# Tata Letak Memori dan Pengalamatan

Nyxara OS beroperasi dalam x86 Protected Mode 32-bit menggunakan segmentasi flat dan translasi halaman dua tingkat (paging). Dokumen ini menjelaskan organisasi memori fisik, pemetaan ruang alamat virtual, dan alokasi stack.

## Peta Memori Fisik

Berikut adalah tata letak RAM fisik mulai dari `0x00000000` ke atas:

```text
+-----------------------------------+ 0x00000000
| IVT Real Mode & BIOS Data Area    | (1 KB IVT + 256 B BDA)
+-----------------------------------+ 0x00000500
| Ruang Scratch Low Memory Bebas    |
+-----------------------------------+ 0x00007C00
| Bootloader MBR (512 Byte)         | Dimuat oleh BIOS
+-----------------------------------+ 0x00007E00
| Buffer Scratch Info Mode VBE      | Buffer 256 B untuk int 0x10, ax=0x4F01
+-----------------------------------+ 0x00009000
| Blok Info Boot (boot_info)        | Resolusi, alamat LFB, BPP, Magic
+-----------------------------------+ 0x00020000
| Buffer Staging LBA Bootloader     | Buffer baca sementara 32 KB (unreal mode)
+-----------------------------------+ 0x00100000 (Batas 1 MB)
| Struktur Kontrol VMM & Kernel     | (Dipesan dari PMM: 0x100000..0x140000)
|   0x00100000: Page Directory (4KB)|
|   0x00101000: LFB Page Table (4KB)|
|   0x00110000: Identity Tables     | (16 Page Table = 64 KB, memetakan 64 MB)
|   0x00130000..0x00140000: Stack   | Kernel Call Stack 64 KB (Top: 0x140000)
+-----------------------------------+ 0x00200000 (Batas 2 MB)
| Image Biner Kernel (linker.ld)    |
|   .text / .user_text              |
|   .rodata / .data / .bss          |
|   simbol kernel_end               |
+-----------------------------------+ kernel_end (rata-halaman)
| Kernel Heap Dinamis (6 MB)        | Dikelola oleh `heap::KernelAllocator`
+-----------------------------------+ heap_end
| Pool Halaman Memori Fisik         | Dikelola oleh Bitmap PMM (default 32 MB)
+-----------------------------------+ Puncak RAM Fisik
```

## Wilayah Memori Perangkat Keras

- **`0x000A0000 - 0x000BFFFF`**: Memori Video Legacy (buffer teks VGA di `0x000B8000`).
- **`0x000E0000 - 0x000FFFFF`**: BIOS Sistem dan Extended BIOS Data Area (EBDA).
- **Ruang Framebuffer PCI (BAR)**: Pointer basis Linear Framebuffer diambil secara dinamis melalui VBE (`PhysBasePtr`, biasanya di sekitar `0xFD000000` atau `0xE0000000`).

## Organisasi Memori Virtual

Ketika paging diaktifkan (`CR0.PG = 1` dan `CR3 = 0x00100000`), ruang alamat virtual 4 GB dibagi sebagai berikut:

| Rentang Alamat Virtual | Ukuran | Deskripsi | Atribut |
|---|---|---|---|
| `0x00000000 - 0x03FFFFFF` | 64 MB | Memori fisik identity-mapped (kode kernel, data, heap, perangkat keras rendah) | Supervisor, Read/Write, Present |
| `0x04000000 - 0x04001FFF` | 8 KB | Kode dan stack demo proof-of-life Ring 3 | User; stack dapat ditulis |
| `0x04002000 - 0xBFFFFFFF` | User Space | Segmen ELF per-proses dan user stack (terisolasi per `CR3`) | User, Read/Write/Exec |
| `0xC0000000 - 0xC1000000` | 16 MB | Wilayah Demand Paging Khusus (Dialokasikan pada akses pertama via Page Fault) | Supervisor, Read/Write, Dynamic |
| `PhysBasePtr - PhysBasePtr+N` | Dinamis | Memori video VBE Linear Framebuffer dipetakan 1:1 | Supervisor, Read/Write, Write-through |

## Segmentasi Global Descriptor Table (GDT)

GDT menyediakan pengalamatan flat 4 GB di seluruh segmen, memastikan batas segmen tidak membatasi paging virtual. Proses pengguna dieksekusi dengan selector Ring 3 dan page directory yang terisolasi. Lihat [Proses, Scheduler & Ring 3](../kernel/processes.md).

| Selector | Nama | Base | Limit | Priv | Tipe / Flag |
|---|---|---|---|---|---|
| `0x00` | Null Descriptor | `0x00000000` | `0x00000` | - | - |
| `0x08` | Kernel Code Segment | `0x00000000` | `0xFFFFF` | Ring 0 | Executable, Readable, 32-bit, granularitas 4KB |
| `0x10` | Kernel Data Segment | `0x00000000` | `0xFFFFF` | Ring 0 | Read/Write, 32-bit, granularitas 4KB |
| `0x18` | User Code Segment | `0x00000000` | `0xFFFFF` | Ring 3 | Executable, Readable, 32-bit, granularitas 4KB |
| `0x20` | User Data Segment | `0x00000000` | `0xFFFFF` | Ring 3 | Read/Write, 32-bit, granularitas 4KB |
| `0x28` | Task State Segment (TSS) | Dinamis | `sizeof(TSS) - 1` | Ring 0 | Present, deskriptor TSS 32-bit tersedia |

## Proteksi Memori dan Flag Halaman

Setiap entri page table 4 KB berisi bit izin standar x86:

```text
31                                    12 11   9  8 7 6 5 4 3 2 1 0
+---------------------------------------+------+--+-+-+-+-+-+-+-+-+
|       Physical Frame Address          | Avail|G |S|D|A|C|W|U|W|P|
+---------------------------------------+------+--+-+-+-+-+-+-+-+-+
```

- **Bit 0 (`P`)**: Page Present (`1` = ada di memori fisik, `0` = memicu Page Fault ISR 14).
- **Bit 1 (`W`)**: Read/Write (`1` = dapat ditulis, `0` = hanya-baca).
- **Bit 2 (`U`)**: User/Supervisor (`1` = dapat diakses dari Ring 3, `0` = hanya Ring 0).
- **Bit 3 (`W`)**: Kebijakan caching Write-through.
- **Bit 4 (`C`)**: Flag Cache disable (berguna untuk memory-mapped I/O).
- **Bit 5 (`A`)**: Bit Accessed yang diatur oleh perangkat keras CPU saat halaman dibaca/ditulis.
- **Bit 6 (`D`)**: Bit Dirty yang diatur oleh CPU saat halaman ditulis.
