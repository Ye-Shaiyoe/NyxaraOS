# Master Boot Record (MBR) Bootloader

The Nyxara MBR bootloader resides in `boot/boot.asm`. It is assembled by NASM into a 512-byte raw binary that occupies the very first sector (LBA 0) of the bootable media, ending with the standard boot signature `0xAA55`.

## Key Responsibilities

1. Initialize 16-bit Real Mode segment registers (`DS=ES=SS=0`, `SP=0x7C00`) and preserve the BIOS boot drive (`DL`).
2. Enable the Fast A20 address line (`0x92`).
3. Load the multi-sector kernel image from disk to physical `0x00200000` (2 MB) via a low-memory staging buffer (`0x20000`) and temporary **Unreal Mode** `rep movsd`.
4. Query VESA BIOS Extensions (VBE) and configure a 32-bit Linear Framebuffer (LFB) graphics mode.
5. Load the flat 32-bit Global Descriptor Table (GDT), enable Protected Mode (`CR0.PE = 1`), and jump directly to `0x00200000`.

## 16-bit Disk Loading: Unreal-Mode LBA Chunk Loader

Reading kernels larger than ~550 KB directly into low memory (`0x10000`) collides with the EBDA, VGA memory (`0xA0000`), and BIOS ROM (`0xF0000`). Nyxara solves this by loading the kernel above the 1 MB hole at `KERNEL_LOAD_ADDR = 0x00200000`:

1. **BIOS Extended Read (`int 0x13, AH=0x42`)**: Reads chunks of `64` sectors (`32 KB`) into a safe real-mode staging segment `0x2000:0x0000` (physical `0x20000`).
2. **Temporary Unreal Mode Copy**: Briefly toggles `CR0.PE` to load flat 4 GB `DATA_SEG` (`0x10`) limits into `DS` and `ES`, returns to real mode, and copies the 32 KB chunk from `0x20000` to `[copy_dest]` (`0x200000+`) using `a32 rep movsd`.
3. **Capacity**: Loads `TOTAL_SECTORS = 2800` sectors (~1400 KB), fitting cleanly inside the 1.44 MB floppy/disk image (`nyxara.img`).

```assembly
KERNEL_LOAD_ADDR equ 0x200000    ; Physical 2 MB (avoids 640K/EBDA/VGA/BIOS hole)
STAGING_SEG      equ 0x2000      ; 0x2000:0x0000 -> Physical 0x20000 (128 KB)
STAGING_ADDR     equ 0x20000
TOTAL_SECTORS    equ 2800        ; Up to 1400 KB (fits inside 1.44 MB image)
CHUNK_SECTORS    equ 64          ; 64 sectors = 32 KB per BIOS int 0x13 call
```

## VESA BIOS Extensions (VBE) Video Initialization

Before entering protected mode, `init_vbe` configures a linear framebuffer mode:

1. **Mode Detection**:
   - Tries mode `0x143` (800x600, 32-bit truecolor).
   - Fallback to mode `0x144` (1024x768, 32-bit truecolor).
   - Fallback to mode `0x118` (1024x768, 24/32-bit).
2. **Mode Query**: Uses `int 0x10, AX=0x4F01` into a 256-byte scratch buffer at `0x7E00` and verifies linear framebuffer support (bit 7 of `ModeAttributes`).
3. **LFB Activation**: Sets bit 14 (`BX = mode | 0x4000`) and calls `int 0x10, AX=0x4F02`.
4. **Boot Information Block (`0x9000`)**: Saves framebuffer metadata for the 32-bit kernel:
   - `0x9000`: Magic number `0x414B5259` ("AKRY").
   - `0x9004`: `PhysBasePtr` (32-bit physical address of video RAM).
   - `0x9008`: `XResolution` (`uint16_t`).
   - `0x900A`: `YResolution` (`uint16_t`).
   - `0x900C`: `BytesPerScanLine` (`uint16_t`).
   - `0x900E`: `BitsPerPixel` (`uint8_t`).
   - `0x900F`: `is_active` flag (`1` = active, `0` = fallback to VGA text mode).

## Fast A20 Gate Activation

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

## Protected Mode Switch

1. Disable interrupts: `cli`.
2. Load the MBR GDT descriptor: `lgdt [gdt_descriptor]`.
3. Set `CR0.PE = 1` and far-jump to `CODE_SEG:protected_mode_entry` (`0x08`).
4. Initialize 32-bit data/stack segments (`DS=ES=FS=GS=SS=0x10`, `ESP=0x90000`) and jump directly to `KERNEL_LOAD_ADDR` (`0x00200000`).
