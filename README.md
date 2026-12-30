# Nyxara OS (`1.6.0-hybrid "Aurora"`)

**A Rust-first 32-bit OS with a Ring 3 Userland Shell (`/bin/nsh`), Rich-Canvas UI, persistent NyxFS, and its own companion language (NyxC).**

Nyxara bridges low-level hardware control using **C and Assembly** at the Hardware Abstraction Layer (HAL) with the memory safety, expressive abstractions, and type system of **Rust (`no_std`)** at the kernel core and interactive shell level.

---

## Preview

<img width="1920" height="1080" alt="photo-collage png" src="https://github.com/user-attachments/assets/5481c0d2-de37-4e04-b72a-6c4406746f5c" />


---

## System Architecture

```text
                              +-----------------------------+
                              |   /bin/nsh (Ring 3 Shell)   |
                              | (Rust no_std, userland/sh/) |
                              +-----------------------------+
                                             |  (int 0x80)
                              +-----------------------------+
                              |      Rust Kernel Core       |
                              | (no_std, VMM, VFS, Net, UI) |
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
* **`boot/kernel_entry.asm`**: 32-bit entry point linked via `linker.ld` at `kernel_start = 0x200000` (2 MB). Provides kernel entry, FPU/SSE setup via `CR0`/`CR4`, and interrupt service routine (ISR 0–31) / hardware IRQ (0–15) assembly stubs.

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

* **Kernel Core & Power (`kernel/kmain.c`, `kernel/acpi.c`, `kernel/acpi.h`)**: C kernel handoff into Rust (`nyxara_rust_main`) and ACPI table discovery/control.

### 3. Rust Core and Subsystems (`rust/`)
* **Entry Point (`rust/src/lib.rs`)**: `#![no_std]` runtime entry (`nyxara_rust_main`), memory init (`PMM`, `Heap`, `VMM`), banner rendering, panic handler, and PID 1 `init` loop that spawns and supervises `/bin/nsh` in Ring 3 (falling back to `shell::run_shell()` if `/bin/nsh` is absent).
* **Memory & Process (`rust/src/pmm.rs`, `vmm.rs`, `heap.rs`, `process.rs`, `syscall.rs`, `elf.rs`, `uapi.rs`)**: 32 MB physical frame manager, two-level x86 paging with copy-on-write `fork()`, demand paging, **Ring 3 page-fault isolation (`[SEGFAULT]`)**, 6 MB kernel heap placed after `kernel_end`, round-robin scheduler (16 KB kernel stacks, 32 KB user stacks), `int 0x80` syscalls, centralized UAPI, and ELF32 loader.
* **Storage, VFS & NyxFS (`rust/src/disk.rs`, `vfs.rs`, `fd.rs`, `initrd.rs`, `fs/nyxfs/`)**: ATA disk abstraction, persistent NyxFS filesystem, VFS tree, refcounted file descriptor table & pipes, and embedded initrd binaries.
* **Networking (`rust/src/net.rs`)**: Network stack on top of the RTL8139 driver (DHCP, DNS, ARP, ICMP ping, HTTP fetch/server, netcat).
* **Graphics & UI (`rust/src/framebuffer.rs`, `canvas.rs`, `canvas_core.rs`, `font.rs`, `editor.rs`, `mouse.rs`)**: Linear framebuffer renderer, Unified Rich-Canvas compositor, built-in text editor, and mouse cursor handling.
* **Userland Shell & Runtime (`userland/sh/`, `userland/rust/nyxrt.rs`, `libc/`)**: Primary interactive shell **`/bin/nsh`** running in Ring 3 (`fork`/`pipe`/`dup2`/`execve`/`waitpid`), reusing `rust/src/line_editor.rs`, plus freestanding C and Rust userland SDKs. Kernel-side `rust/src/shell.rs`, `shell_lang.rs`, and `commands/` provide Ring 0 fallback and kernel-hosted hardware/canvas/network commands via `SYS_KERNEL_EXEC`.

---

## Interactive Shell Commands

| Category | Commands |
| :--- | :--- |
| **System & Process** | `sysinfo`, `free` / `meminfo`, `uptime`, `vmm`, `syscall`, `ps`, `yield`, `run`, `sleep`, `date`, `time`, `uname`, `whoami`, `hostname`, `panic`, `reboot`, `exit` |
| **Filesystem (`fs.rs`)** | `pwd`, `cd`, `mkdir`, `ls`, `rm`, `rmdir`, `cp`, `mv`, `stat`, `cat`, `touch`, `write` |
| **Text & Filters (`filters.rs`)** | `test` / `[`, `grep`, `head`, `tail`, `wc`, `sort`, `uniq`, `tee` |
| **Networking (`net.rs`)** | `ifconfig` / `netinfo`, `dhcp`, `dns` / `nslookup`, `ping`, `arp`, `netstat`, `curl` / `fetch`, `httpd`, `nc` |
| **Shell & Utilities (`utils.rs`)** | `help`, `clear`, `about` / `version`, `echo`, `color`, `calc`, `env`, `export`, `unset`, `alias`, `unalias`, `motd`, `lalaufetch`, `mway`, `mouse`, `paint`, `canvas`, `hex` |

---

## Project Structure & Workspace

NyxaraOS can run standalone or alongside **NyxC** (the companion compiler for userland programs).

```text
Projects/
├── NyxaraOS/             # Operating system source (this repository)
│   ├── boot/             # Assembly MBR bootloader and kernel entry
│   ├── hal/              # C Hardware Abstraction Layer
│   ├── kernel/           # C kernel routines & ACPI
│   ├── include/uapi/     # Shared C UAPI headers (syscall, stat, errno)
│   ├── libc/             # Freestanding C runtime & syscall wrappers
│   ├── fs/               # Persistent NyxFS filesystem
│   ├── rust/             # Rust (#![no_std]) kernel core, uapi & fallback shell
│   ├── tests/            # Host unit tests
│   ├── tools/            # Build automation scripts (initrd generator)
│   ├── userland/         # Ring 3 ELF programs
│   │   ├── sh/           # Primary Ring 3 Rust shell (/bin/nsh)
│   │   ├── rust/         # Rust userland SDK (nyxrt.rs) & utilities
│   │   └── *.c, *.asm    # C & Assembly userland utilities (demo, hello, forktest, ...)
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
* `b *0x200000` (Protected mode kernel entry)
* `b kmain` (C kernel initialization)
* `b nyxara_rust_main` (Rust kernel entry)

---

## Unit Testing

Run all standalone host unit tests:

```bash
make test
```

Or run individual suites:

```bash
make test-line-editor   # Shell line editor and history buffer
make test-vfs           # Virtual file system path parsing and node tree
make test-shell         # Shell parser, pipelines, redirection, and chaining
make test-canvas        # Canvas rendering core helpers
```

---

## License

Nyxara OS is open-source software provided under the terms of the MIT License. See [LICENSE](file:///home/akrom/Projects/NyxaraOS/LICENSE) for details.
