# Nyxara OS

Nyxara is a hybrid 32-bit x86 (Protected Mode) operating system developed from scratch. It bridges low-level hardware control using **C and Assembly** at the Hardware Abstraction Layer (HAL) with the memory safety, expressive abstractions, and type system of **Rust (`no_std`)** at the kernel core and interactive shell level.

---

## Preview

<img width="830" height="424" alt="Nyxara OS Preview" src="https://github.com/user-attachments/assets/3d597770-9a72-4257-be91-7878536a452a" />

---

## System Architecture

```text
                              +-----------------------------+
                              |        Nyxara Shell         |
                              |  (Rust Interactive Console) |
                              +-----------------------------+
                                             |
                              +-----------------------------+
                              |      Rust Kernel Core       |
                              | (no_std, VFS, Memory, ACPI) |
                              +-----------------------------+
                                             |  (FFI Bridge)
                              +-----------------------------+
                              |    C HAL & Device Drivers   |
                              | (GDT, IDT, PIC, PIT, Serial)|
                              +-----------------------------+
                                             |
                              +-----------------------------+
                              |    Assembly Glue & MBR      |
                              | (boot.asm, kernel_entry.asm)|
                              +-----------------------------+
                                             |
                              +-----------------------------+
                              |     Bare-Metal Hardware     |
                              +-----------------------------+
```

### 1. Bootloader and Assembly Runtime (`boot/`)
* **`boot/boot.asm`**: 512-byte MBR bootloader. Loads the kernel using BIOS LBA Extended Read (`int 0x13, AH=0x42`) with CHS fallback. Enables the Fast A20 Gate, loads a 32-bit flat Global Descriptor Table, and transitions CPU execution into 32-bit Protected Mode.
* **`boot/kernel_entry.asm`**: 32-bit entry point at `0x10000`. Sets up kernel stack (`0x90000`), configures FPU/SSE units via `CR0`/`CR4`, and provides interrupt service routine (ISR 0–31) and hardware IRQ (0–15) assembly stubs.

### 2. Hardware Abstraction Layer (`hal/`) & Drivers
* **Port I/O (`hal/io.c`, `hal/io.h`)**: Low-level x86 I/O instructions (`inb`, `outb`, `inw`, `outw`, `cli`, `sti`, `hlt`).
* **VGA Display (`hal/vga.c`, `hal/vga.h`)**: Text-mode 80x25 buffer driver (`0xB8000`) with color attribute management, auto-scrolling, and CRT hardware cursor manipulation.
* **Descriptor Tables (`hal/gdt.c`, `hal/idt.c`)**: Flat segmentation GDT (Kernel/User Code and Data descriptors) and 256-entry IDT.
* **Interrupt Routing (`hal/isr.c`)**: Dual 8259 PIC remapping (Master: IRQ 0..7 -> 32..39, Slave: IRQ 8..15 -> 40..47) and unified interrupt dispatching.
* **Timer (`hal/timer.c`)**: PIT 8254 Channel 0 configured at 100 Hz (10 ms tick interval) with monotonic uptime tracking.
* **Input Devices**:
  * Keyboard (`hal/keyboard.c`): Interrupt-driven PS/2 keyboard handler (IRQ 1) with scancode decoding and circular buffering.
  * Mouse (`hal/mouse.c`): PS/2 packet decoding (IRQ 12) with sign extension and relative movement tracking.
* **Storage & Peripheral Bus**:
  * ATA/IDE (`hal/ata.c`): PIO-mode sector read/write driver for virtual hard disks.
  * PCI Bus (`hal/pci.c`): Configuration space scanner for device discovery.
  * Network (`hal/rtl8139.c`): Realtek RTL8139 network interface controller initialization.
  * Serial (`hal/serial.c`): UART 16550 serial interface (`COM1` at `0x3F8`, 38400 baud) for logging and debugging.

### 3. Rust Core and Subsystems (`rust/`)
* **Entry Point (`rust/src/lib.rs`)**: `#![no_std]` runtime entry (`nyxara_rust_main`), banner rendering, and panic handler.
* **Virtual File System & Memory (`rust/src/vfs.rs`, `rust/src/heap.rs`)**: In-memory VFS abstraction, file descriptor table, and kernel dynamic memory allocator.
* **Power & Discovery (`rust/src/acpi.rs`)**: ACPI table parsing (RSDP, RSDT, MADT) for CPU core topology discovery and power control.
* **Graphics & UI (`rust/src/framebuffer.rs`, `rust/src/editor.rs`)**: Linear framebuffer renderer, graphical cursor compositor with backbuffer restoration, and built-in text editor.
* **Interactive Shell (`rust/src/shell.rs`, `rust/src/line_editor.rs`)**: Command loop, history navigation, backspace support, and command dispatch.

---

## Interactive Shell Commands

| Command | Description |
| :--- | :--- |
| `help` | List all available built-in commands |
| `about` | Display system architecture and version information |
| `sysinfo` | Report CPU mode, stack pointer, interrupt state, and timer ticks |
| `uptime` | Print elapsed time since system boot |
| `echo <text>` | Echo provided string back to standard output |
| `color <fg> <bg>` | Change console foreground and background colors (0–15) |
| `calc <a op b>` | Evaluate simple integer arithmetic (e.g., `calc 42 + 58`) |
| `mouse [test]` | Display mouse driver status or launch pointer tracking |
| `paint` | Launch interactive graphical drawing canvas application |
| `clear` | Clear screen and redraw banner |
| `panic [msg]` | Trigger a kernel panic to inspect the crash recovery screen |
| `reboot` | Execute soft CPU reset |

---

## Project Structure & Workspace

NyxaraOS can run standalone or alongside **NyxC** (the companion compiler for userland programs).

```text
Projects/
├── NyxaraOS/             # Operating system source (this repository)
│   ├── boot/             # Assembly MBR bootloader and kernel entry
│   ├── hal/              # C Hardware Abstraction Layer
│   ├── kernel/           # C kernel routines & ACPI
│   ├── rust/             # Rust (#![no_std]) kernel core & shell
│   ├── tools/            # Build automation scripts (initrd generator)
│   ├── userland/         # User-space assembly test binaries
│   ├── Makefile          # Build definition
│   └── linker.ld         # Kernel memory layout linker script
└── NyxC/                 # (Optional) Companion programming language compiler
```

> [!NOTE]
> If `NyxC` is cloned in the parent directory (`../NyxC`), `tools/generate_initrd.py` will automatically compile any `.nyx` sample programs into ELF binaries and bundle them inside the boot initrd `/bin/` directory. If absent, the OS builds with standalone binaries (`forktest.elf`).

---

## Prerequisites and Installation

NyxaraOS requires an x86 cross-compilation toolchain, NASM, the Rust toolchain with the 32-bit x86 target (`i686-unknown-linux-gnu`), and QEMU.

### Arch Linux

```bash
# 1. Install system toolchains and emulator
sudo pacman -S base-devel nasm gcc binutils qemu-system-x86 make python

# 2. Install Rust and the 32-bit target libraries
# Option A: When using system Rust from pacman
sudo pacman -S rust lib32-rust-libs

# Option B: When using rustup
rustup target add i686-unknown-linux-gnu
```

### Ubuntu / Debian / Linux Mint

```bash
# 1. Update package lists and install build dependencies
sudo apt update
sudo apt install -y build-essential nasm gcc-multilib binutils \
                    qemu-system-x86 make python3 curl

# 2. Install Rust via rustup (recommended for cross-target management)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# 3. Add 32-bit target for Rust
rustup target add i686-unknown-linux-gnu
```

### Fedora / RHEL

```bash
# 1. Install build tools and 32-bit glibc development headers
sudo dnf install -y @development-tools nasm gcc glibc-devel.i686 \
                    binutils qemu-system-x86 make python3

# 2. Install Rust toolchain and target
# When using rustup:
rustup target add i686-unknown-linux-gnu

# Or when using Fedora system packages:
sudo dnf install -y rust cargo rust-std-static-i686-unknown-linux-gnu
```

### macOS

> [!IMPORTANT]
> macOS uses Mach-O binaries and Clang by default, whereas Nyxara requires an ELF32 cross-linker and cross-compiler. Using a Linux virtual machine (or Docker/OrbStack) is recommended. Alternatively, install cross-binutils via Homebrew:

```bash
# 1. Install utilities via Homebrew
brew install nasm qemu python3

# 2. Install i686 cross-compiler toolchain
brew install i686-elf-gcc i686-elf-binutils

# 3. Install Rust target
rustup target add i686-unknown-linux-gnu
```

### Windows (WSL 2)

The recommended setup for Windows is **WSL 2** (Windows Subsystem for Linux) running Ubuntu:

1. Open PowerShell as Administrator and ensure WSL 2 is installed:
   ```powershell
   wsl --install -d Ubuntu
   ```
2. Open the Ubuntu terminal and follow the [Ubuntu / Debian instructions](#ubuntu--debian--linux-mint) above.
3. Windows 11 supports WSLg automatically. Running `make run` will open the QEMU window natively on the Windows desktop.

---

## Building and Running

### 1. Build the System Image

To compile all bootloader components, C drivers, the Rust kernel library, and link them into `nyxara.img`:

```bash
make clean
make
```

Output artifacts generated in `build/`:
* `build/boot.bin`: 512-byte raw MBR binary.
* `build/kernel.elf`: Linked kernel executable with debug symbols.
* `build/kernel.bin`: Stripped flat binary placed on disk.
* `nyxara.img`: Bootable 1.44 MB floppy image.
* `nyxara_disk.img`: Secondary virtual ATA hard drive for persistent storage.

### 2. Run with QEMU

Execute the system using one of the following modes:

```bash
# Graphical display mode (standard)
make run

# Headless / Terminal Curses mode (ideal for SSH or non-GUI environments)
make run-curses

# Serial mode (pipes kernel UART COM1 logs directly to host terminal)
make run-serial
```

### 3. (Optional) Companion NyxC Setup

To compile custom userland scripts written in NyxC into the OS initrd:

```bash
# Clone NyxC into the parent directory alongside NyxaraOS
cd ..
git clone https://github.com/Ye-Shaiyoe/NyxC.git
cd NyxaraOS

# Rebuild to compile .nyx programs and bundle into /bin/
make clean
make
```

### 4. Kernel Debugging with GDB

Start QEMU in debug mode (freezes execution at the first instruction, listening on port `1234`):

```bash
make debug
```

In a separate terminal window, attach GDB:

```bash
gdb -ex "target remote localhost:1234" -ex "symbol-file build/kernel.elf"
```

Useful GDB breakpoints:
* `b *0x7c00` (MBR bootloader entry)
* `b *0x10000` (Protected mode kernel entry)
* `b kmain` (C kernel initialization)
* `b nyxara_rust_main` (Rust kernel entry)

---

## Unit Testing

Run standalone host tests for kernel data structures:

```bash
# Test shell line editor and history buffer
make test-line-editor

# Test virtual file system path parsing and node tree
make test-vfs
```

---

## License

Nyxara OS is open-source software provided under the terms of the MIT License. See [LICENSE](file:///home/akrom/Projects/NyxaraOS/LICENSE) for details.
