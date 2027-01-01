# Bootloader Master Boot Record (MBR)

Bootloader MBR Nyxara berada di `boot/boot.asm`. File ini dirakit oleh NASM menjadi biner mentah berukuran 512 byte yang menempati sektor paling pertama (LBA 0) pada media bootable, dan diakhiri dengan boot signature standar `0xAA55`.

## Tanggung Jawab Utama

1. Menginisialisasi register segmen Real Mode 16-bit (`DS=ES=SS=0`, `SP=0x7C00`) dan mempertahankan drive boot BIOS (`DL`).
2. Mengaktifkan jalur alamat Fast A20 (`0x92`).
3. Memuat image kernel multi-sektor dari disk ke alamat fisik `0x00200000` (2 MB) melalui buffer staging low-memory (`0x20000`) dan `rep movsd` **Unreal Mode** sementara.
4. Melakukan query VESA BIOS Extensions (VBE) dan mengonfigurasi mode grafis Linear Framebuffer (LFB) 32-bit.
5. Memuat flat Global Descriptor Table (GDT) 32-bit, mengaktifkan Protected Mode (`CR0.PE = 1`), dan melompat langsung ke `0x00200000`.

## Pemuatan Disk 16-bit: Loader Chunk LBA Unreal-Mode

Membaca kernel yang lebih besar dari ~550 KB langsung ke low memory (`0x10000`) akan bertabrakan dengan EBDA, memori VGA (`0xA0000`), dan BIOS ROM (`0xF0000`). Nyxara mengatasi hal ini dengan memuat kernel di atas celah 1 MB pada `KERNEL_LOAD_ADDR = 0x00200000`:

1. **BIOS Extended Read (`int 0x13, AH=0x42`)**: Membaca potongan (chunk) sebanyak `64` sektor (`32 KB`) ke segmen staging real-mode yang aman di `0x2000:0x0000` (fisik `0x20000`).
2. **Penyalinan Unreal Mode Sementara**: Mengaktifkan `CR0.PE` secara singkat untuk memuat batas flat 4 GB `DATA_SEG` (`0x10`) ke dalam `DS` dan `ES`, kembali ke real mode, lalu menyalin chunk 32 KB dari `0x20000` ke `[copy_dest]` (`0x200000+`) menggunakan `a32 rep movsd`.
3. **Kapasitas**: Memuat `TOTAL_SECTORS = 2800` sektor (~1400 KB), yang muat dengan rapi di dalam disk/floppy image 1.44 MB (`nyxara.img`).

```assembly
KERNEL_LOAD_ADDR equ 0x200000    ; Fisik 2 MB (menghindari celah 640K/EBDA/VGA/BIOS)
STAGING_SEG      equ 0x2000      ; 0x2000:0x0000 -> Fisik 0x20000 (128 KB)
STAGING_ADDR     equ 0x20000
TOTAL_SECTORS    equ 2800        ; Hingga 1400 KB (muat dalam image 1.44 MB)
CHUNK_SECTORS    equ 64          ; 64 sektor = 32 KB per panggilan BIOS int 0x13
```

## Inisialisasi Video VESA BIOS Extensions (VBE)

Sebelum memasuki protected mode, `init_vbe` mengonfigurasi mode linear framebuffer:

1. **Deteksi Mode**:
   - Mencoba mode `0x143` (800x600, truecolor 32-bit).
   - Fallback ke mode `0x144` (1024x768, truecolor 32-bit).
   - Fallback ke mode `0x118` (1024x768, 24/32-bit).
2. **Query Mode**: Menggunakan `int 0x10, AX=0x4F01` ke buffer scratch 256-byte di `0x7E00` dan memverifikasi dukungan linear framebuffer (bit 7 dari `ModeAttributes`).
3. **Aktivasi LFB**: Mengatur bit 14 (`BX = mode | 0x4000`) dan memanggil `int 0x10, AX=0x4F02`.
4. **Blok Informasi Boot (`0x9000`)**: Menyimpan metadata framebuffer untuk kernel 32-bit:
   - `0x9000`: Magic number `0x414B5259` ("AKRY").
   - `0x9004`: `PhysBasePtr` (alamat fisik 32-bit dari RAM video).
   - `0x9008`: `XResolution` (`uint16_t`).
   - `0x900A`: `YResolution` (`uint16_t`).
   - `0x900C`: `BytesPerScanLine` (`uint16_t`).
   - `0x900E`: `BitsPerPixel` (`uint8_t`).
   - `0x900F`: Flag `is_active` (`1` = aktif, `0` = fallback ke mode teks VGA).

## Aktivasi Fast A20 Gate

```assembly
enable_a20:
    in al, 0x92
    test al, 2
    jnz .done
    or al, 2
    and al, 0xFE
    out 0x92, al
.done:
    ret
```

## Perpindahan ke Protected Mode

1. Nonaktifkan interrupt: `cli`.
2. Muat deskriptor GDT MBR: `lgdt [gdt_descriptor]`.
3. Atur `CR0.PE = 1` dan lakukan far-jump ke `CODE_SEG:protected_mode_entry` (`0x08`).
4. Inisialisasi segmen data/stack 32-bit (`DS=ES=FS=GS=SS=0x10`, `ESP=0x90000`) lalu lompat langsung ke `KERNEL_LOAD_ADDR` (`0x00200000`).
