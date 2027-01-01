# Rust Device Drivers (`drivers/`)

NyxaraOS includes a pure-Rust (`#![no_std]`) device driver subsystem located in `drivers/`. It is mounted directly into the kernel crate from `rust/src/lib.rs` via `#[path = "../../drivers/mod.rs"] pub mod drivers;` and compiled together with `rust/src/` by `Makefile`.

Unlike the C drivers in `hal/` (which provide low-level platform setup such as GDT, IDT, PIT, PS/2, VGA, ATA PIO, and RTL8139), the `drivers/` directory implements higher-level bus and peripheral drivers using MMIO mapping, DMA rings, FIS/PRDT descriptors, and ISA DMA channels.

## Directory Layout

| File | Responsibility |
|---|---|
| `drivers/mod.rs` | Shared x86 port I/O (`inb`/`outb`/`inw`/`outw`/`inl`/`outl`), `map_mmio()`, MMIO read/write helpers, and `drivers::init()` |
| `drivers/pci.rs` | PCI configuration space access (`0xCF8`/`0xCFC`), full bus enumeration, BAR helpers, and Bus Master/MMIO enablement |
| `drivers/e1000.rs` | Intel 8254x Gigabit Ethernet controller (`8086:100E`, `100F`, `1004`, `10D3`) |
| `drivers/ahci.rs` | SATA AHCI 1.0 storage controller (PCI class `01:06:01`) |
| `drivers/sb16.rs` | Sound Blaster 16 ISA audio card (`0x220`, fallback `0x240`) |

## Initialization Order

During boot (`nyxara_rust_main` in `rust/src/lib.rs`), `drivers::init()` runs **after** `pmm::init()`, `heap::init()`, `vmm::init()`, `framebuffer::init()`, and `syscall::init()`, and **before** `net::init()` and `process::init()`:

1. `pci::init()` — scans PCI buses `0..255` and records all discovered functions (vendor/device IDs, class/subclass/prog-if, IRQ line, and BAR0–BAR5).
2. `e1000::init()` — probes supported Intel Ethernet controllers and sets up DMA descriptor rings.
3. `ahci::init()` — probes SATA AHCI controllers, rebases active SATA ports, and queries drive metadata with `IDENTIFY DEVICE`.
4. `sb16::init()` — probes the SB16 DSP, configures the Mixer, allocates a `< 16 MiB` ISA DMA buffer, and registers IRQ 5.

Because MMIO BARs (e.g., `0xFEBC0000`, `0xFEBF1000`) are mapped above `0xC1000000` before any Ring 3 process is created, those page directory entries are automatically shared across cloned process address spaces.

## Core Helpers (`drivers/mod.rs`)

- **Port I/O**: `inb`/`outb`, `inw`/`outw`, `inl`/`outl`, and `io_wait`.
- **MMIO Mapping**: `map_mmio(phys_addr, size)` identity-maps each 4 KiB page of a device BAR via `vmm::map_page()` with `PAGE_PRESENT | PAGE_WRITABLE | PAGE_NOCACHE` (`PCD`) so register reads/writes are never cached.
- **Volatile Access**: `mmio_read32(base, offset)` and `mmio_write32(base, offset, val)`.

## Drivers

### 1. PCI Bus Enumerator (`drivers/pci.rs`)

- Scans buses `0..255`, slots `0..31`, and functions `0..7` (checking header type bit 7 for multi-function devices).
- Stores discovered `PciDevice` entries in memory for both drivers (`find_by_id`, `find_by_class`) and the `lspci` shell command.
- Provides `mem_bar(idx)` to decode memory BAR base addresses and `enable_bus_master_mmio()` / `enable_bus_master_all()` to enable PCI command bits.

### 2. Intel E1000 Gigabit Ethernet (`drivers/e1000.rs`)

- **Matches**: Vendor `0x8086`, Device `0x100E` (82540EM, QEMU default `-device e1000`), `0x100F` (82545EM), `0x1004` (82543GC), `0x10D3` (82574L).
- **MMIO**: Maps 128 KiB (`0x20000`) of BAR0 as uncacheable memory and enables PCI Bus Master + Memory Space.
- **MAC Address**: Reads words `0..2` from EEPROM (`EERD`), falling back to `RAL0`/`RAH0` if unavailable.
- **DMA Rings**: Allocates 4 KiB-aligned descriptors and 2048-byte packet buffers from the PMM:
  - **RX**: 32 descriptors (`RCTL = EN | BAM | SECRC`, stripping Ethernet CRC).
  - **TX**: 16 descriptors (`TCTL = EN | PSP | CT=15 | COLD=64`, `TIPG = 0x0060200A`).
- **Network Stack Integration**: `rust/src/net/mod.rs` automatically prefers `e1000` when active and falls back to `hal/rtl8139.c` otherwise. Polling TX/RX integrates directly with `net::poll()`.

### 3. SATA AHCI 1.0 (`drivers/ahci.rs`)

- **Matches**: PCI class `0x01` (Mass Storage), subclass `0x06` (SATA), prog-if `0x01` (AHCI 1.0).
- **MMIO**: Maps 8 KiB (`0x2000`) of BAR5 (`ABAR`) covering HBA registers and all 32 port register blocks (`0x100 + port * 0x80`).
- **Initialization**: Enables `GHC.AE`, scans implemented ports (`PI`), filters active SATA drives (`SSTS.DET == 3`, `SSTS.IPM == 1`, `SIG == 0x00000101`), and rebases each port onto PMM-allocated frames:
  - Command List (`CLB`), Received FIS (`FB`), Command Table (`CTBA`), and a 4 KiB DMA bounce buffer.
- **Commands**: Builds Register H2D FIS (`0x27`) frames with a single PRDT entry on slot 0 for:
  - `IDENTIFY DEVICE` (`0xEC`) — reads model string (byte-swapped words `27..47`) and LBA48/LBA28 sector count.
  - `READ DMA EXT` (`0x25`) — chunked up to 8 sectors (4 KiB) per transfer.
  - `WRITE DMA EXT` (`0x35`) — chunked up to 8 sectors (4 KiB) per transfer.

### 4. Sound Blaster 16 (`drivers/sb16.rs`)

- **Detection**: Probes ISA base port `0x220` (fallback `0x240`), performs the DSP reset handshake expecting `0xAA`, and queries DSP version (`0xE1`, requiring major version `>= 4`).
- **Mixer & IRQ**: Sets Master and Voice volumes (`0x30`–`0x33`), reads the configured IRQ from mixer register `0x80` (typically IRQ 5 in QEMU), and registers vector `32 + irq`.
- **ISA DMA Buffer**: Allocates 32 KiB (8 contiguous frames) aligned to 64 KiB strictly below 16 MiB using `pmm::alloc_frames_aligned_below()`, satisfying the 24-bit ISA DMA limit and avoiding 64 KiB page-boundary crossings.
- **Playback APIs**:
  - `play_pcm8(sample_rate, samples)` — 8-bit unsigned mono PCM over 8237 DMA Channel 1.
  - `play_pcm16(sample_rate, samples)` — 16-bit signed mono PCM over 8237 DMA Channel 5 (word-addressed).
  - `play_tone(freq_hz, duration_ms)` — software triangle-wave generator with fade-out.
  - `play_demo()` — plays a 4-note startup chime (`C5-E5-G5-C6`).
- **Interrupt-Gate Safety**: When invoked through `int 0x80` (`SYS_KERNEL_EXEC`), CPU interrupts are disabled (`IF=0`). `wait_for_irq_or_ms()` detects `EFLAGS.IF` and polls the SB16 mixer IRQ status latch (`0x82`) directly with a bounded timeout instead of waiting on timer/IRQ5 interrupts.

## Running with QEMU

Use the dedicated Makefile targets to boot NyxaraOS with all three devices attached:

```bash
# GUI mode (with host audio backend for SB16)
make run-drivers

# Serial output redirected to stdio
make run-drivers-serial
```

`QEMU_EXTRA_DRIVERS` attaches:
- `-netdev user,id=net1 -device e1000,netdev=net1`
- `-device ich9-ahci,id=ahci -drive id=sata0,file=nyxara_disk.img,if=none,format=raw,snapshot=on -device ide-hd,drive=sata0,bus=ahci.0` (`snapshot=on` prevents file-lock conflicts with the IDE drive using `nyxara_disk.img`)
- `-device sb16`

## Shell Commands

All commands below work in both the Ring 0 fallback shell and Ring 3 `/bin/nsh` (bridged via `SYS_KERNEL_EXEC`):

```text
lspci                    # List detected PCI devices, IRQs, and BARs
drivers                  # Summary of E1000, AHCI, SB16, and active net backend
e1000                    # Intel E1000 link state, MAC, MMIO BAR0, and RX/TX stats
ahci                     # AHCI controller info and attached SATA drives
ahci read 0 0            # Read LBA 0 from SATA drive 0 via DMA (hex preview)
sb16                     # SB16 DSP version, IRQ/DMA channels, and buffer info
sb16 beep 440 120        # Play a 440 Hz tone for 120 ms
sb16 demo                # Play the 4-note chime
```
