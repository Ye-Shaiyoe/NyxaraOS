# Build System & Linker Configuration

Nyxara OS utilizes a multi-language build system orchestrated by GNU Make (`Makefile`), centralized options in `config/build.mk`, and custom GNU linker scripts (`linker.ld` for the kernel, `userland/user.ld` for Ring 3 ELF binaries). It compiles NASM Assembly, freestanding C, and freestanding Rust static libraries into a unified flat 32-bit floppy disk image.

## Centralized Configuration (`config/`)

- `config/build.mk` — shared toggles (`BUILD_USERLAND ?= 1`, `ENABLE_OPTIMIZE ?= 2`), C userland list (`USER_C_PROGS`), and Rust userland list (`USER_RUST_PROGS`).
- `config/nyxara.h` — C memory layout, PIT/serial/VGA defaults, and feature flags (`NYX_ENABLE_ACPI`, `NYX_ENABLE_NET`, `NYX_ENABLE_FB`, `NYX_ENABLE_MOUSE`).
- `rust/src/config.rs` — Rust mirror consumed by `rust/src/lib.rs` (`nyxara_rust_main`).

## Build Pipeline Overview

```
[boot/boot.asm] ---------- (nasm -f bin) -------------> [build/boot.bin] (512 B)
                                                                 |
[boot/kernel_entry.asm] -- (nasm -f elf32) ---------> [kernel_entry.o]
[hal/*.c, kernel/*.c] ---- (gcc -m32 freestanding) --> [*.o]      |
[rust/src/*.rs, drivers/*.rs] - (rustc i686 staticlib) ---> [libnyxara_rust.a]
                                                                 |
                                                          (ld -T linker.ld)
                                                                 |
                                                                 v
                                                        [build/kernel.elf]
                                                                 |
                                                        (objcopy -O binary)
                                                                 |
                                                                 v
                                                        [build/kernel.bin]
                                                                 |
                                                      (cat & truncate 1.44MB)
                                                                 |
                                                                 v
                                                            [nyxara.img]
```

## Compiler Flags & Toolchain Setup

### 1. NASM Flags
- MBR: `-f bin` generates flat 16-bit machine code.
- Kernel Entry: `-f elf32` outputs 32-bit ELF relocatable object files.

### 2. Freestanding GCC Flags
```makefile
C_FLAGS := -m32 -mno-sse -mno-mmx -mno-sse2 -ffreestanding -fno-pie \
           -fno-stack-protector -fno-builtin -nostdlib -nostdinc \
           -Wall -Wextra -O$(ENABLE_OPTIMIZE) -I$(HAL_DIR) -I$(CFG_DIR) -I$(INC_DIR) -c
```
- `-ffreestanding -nostdinc -nostdlib`: Disables host headers and runtime libraries.
- `-fno-pie -fno-stack-protector`: Prevents generation of position-independent tables and canary guards.
- `-mno-sse -mno-mmx -mno-sse2`: Ensures C compiler generates pure x87/integer instructions during low-level setup.

### 3. Rustc Static Library Flags
```makefile
RUST_TARGET := i686-unknown-linux-gnu
RUST_FLAGS  := --target $(RUST_TARGET) --crate-type staticlib -C panic=abort \
               -C relocation-model=static -C opt-level=$(ENABLE_OPTIMIZE) \
               -C llvm-args=-stackrealign

USER_RUST_FLAGS := --target $(RUST_TARGET) --crate-type staticlib -C panic=abort \
                   -C relocation-model=static -C opt-level=s -C debuginfo=0 \
                   -C codegen-units=1 -C llvm-args=-stackrealign
```
- `--crate-type staticlib`: Generates a standard `.a` archive containing all symbols.
- `-C panic=abort`: Disables unwinding tables, drastically reducing binary footprint.
- `-C llvm-args=-stackrealign`: Forces LLVM to realign stack frames to 16 bytes for ABI compliance.
- Rust userland binaries use `USER_RUST_FLAGS` and link with `--gc-sections -s -u _start`, stripping `libcore` debug info so each ELF stays around 15–23 KB instead of ~550 KB.

## Linker Script Architecture (`linker.ld`)

```ld
OUTPUT_FORMAT(elf32-i386)
OUTPUT_ARCH(i386)
ENTRY(_start)

SECTIONS
{
    . = 0x200000;
    kernel_start = .;

    .text : ALIGN(4K)
    {
        *(.text._start)
        *(.text)
        *(.text.*)
    }

    .user_text : ALIGN(4K)
    {
        *(.user_text)
    }

    .rodata : ALIGN(4K)
    {
        *(.rodata)
        *(.rodata.*)
    }

    .data : ALIGN(4K)
    {
        *(.data)
        *(.data.*)
    }

    .bss : ALIGN(4K)
    {
        bss_start = .;
        *(COMMON)
        *(.bss)
        *(.bss.*)
        bss_end = .;
    }

    . = ALIGN(4K);
    kernel_end = .;

    /DISCARD/ :
    {
        *(.comment)
        *(.eh_frame)
        *(.note.*)
    }
}
```

- **Load Base `0x200000` (2 MB)**: Matches the MBR unreal-mode LBA chunk loader target address.
- **Section Alignment**: All sections (`.text`, `.rodata`, `.data`, `.bss`) are aligned to 4 KB page boundaries, ensuring clean page table protection boundaries.
- **Linker Boundary Symbols**: `kernel_start`, `kernel_end`, `bss_start`, and `bss_end` allow the PMM and kernel entry routines to identify kernel boundaries dynamically.

## Floppy Image Generation (`nyxara.img`)

The final OS media image is constructed by concatenating the bootloader binary and the kernel binary, checking that the raw image fits within the 1,474,560-byte (1.44 MB) floppy limit (failing loudly instead of silently truncating), and padding to exact size:

```makefile
$(OS_IMAGE): $(BOOT_BIN) $(KERNEL_BIN)
	cat $(BOOT_BIN) $(KERNEL_BIN) > $(OS_IMAGE)
	@SIZE=$$(stat -c%s $(OS_IMAGE)); \
	if [ $$SIZE -gt 1474560 ]; then \
		echo "ERROR: $(OS_IMAGE) raw size ($$SIZE bytes) exceeds 1.44 MB floppy limit (1474560 bytes)!"; \
		exit 1; \
	fi; \
	echo ">>> Raw image size: $$SIZE / 1474560 bytes ($$((1474560 - $$SIZE)) bytes free)"
	truncate -s 1474560 $(OS_IMAGE)
```

## Makefile Targets

| Target | Command | Description |
|---|---|---|
| **Build OS** | `make` or `make all` | Compiles and links `nyxara.img` (incl. `/bin/nsh` when `BUILD_USERLAND=1`) and creates `nyxara_disk.img` (if missing) |
| **Generate Initrd** | `make generate-initrd` | Builds userland ELFs (`forktest`, C utils, Rust utils, `nsh.elf`) and runs `python3 tools/generate_initrd.py` |
| **Run GUI** | `make run` | Rebuilds `nyxara.img` and starts QEMU with standard VGA window and RTL8139 NIC |
| **Run Drivers (GUI)** | `make run-drivers` | Starts QEMU with Intel E1000, SATA AHCI (`snapshot=on` on `sata0`), and Sound Blaster 16 enabled |
| **Run Drivers (Serial)** | `make run-drivers-serial` | Same as `run-drivers`, with COM1 output redirected to terminal stdio |
| **Run Serial** | `make run-serial` | Starts QEMU with COM1 output redirected to terminal stdio |
| **Run Curses** | `make run-curses` | Starts QEMU directly inside terminal curses mode |
| **Debug Mode** | `make debug` | Starts QEMU suspended (`-s -S`) waiting for GDB on port 1234 |
| **Clean** | `make clean` | Removes `build/`, `nyxara.img`, and intermediate binaries (keeps `nyxara_disk.img`) |
| **Clean Disk** | `make clean-disk` | Removes the persistent `nyxara_disk.img` virtual hard disk |

## Test Targets

The Makefile exposes four host-run Rust test targets:

| Target | Test file | Coverage |
|---|---|---|
| `make test-line-editor` | `tests/line_editor_test.rs` | Line editor behavior |
| `make test-vfs` | `tests/vfs_test.rs` | In-memory VFS behavior |
| `make test-shell` | `tests/shell_test.rs` | Shell parsing, expansion, pipelines, and redirection |
| `make test-canvas` | `tests/canvas_test.rs` | Rich-Canvas layout, rendering, and hit-testing |

Run all host unit tests together with `make test`. The kernel also runs a VMM self-test during boot; QEMU smoke-test expectations are documented in [Testing Nyxara](testing.md).
