//! Centralized kernel configuration constants.
//!
//! Keep memory addresses synchronized with:
//! - `linker.ld`
//! - `boot/kernel_entry.asm`
//! - `config/nyxara.h`

/// Total physical memory managed by PMM (32 MiB).
pub const PMM_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// Start of reserved extended low memory (VMM page tables + kernel stack).
pub const RESERVED_LOW_MEM_START: usize = 0x0010_0000;
/// End (exclusive) of reserved extended low memory.
pub const RESERVED_LOW_MEM_END: usize = 0x0014_0000;

/// Base address of kernel ELF (`linker.ld`) and minimum kernel heap base.
pub const HEAP_BASE: usize = 0x0020_0000;
/// Kernel heap size (6 MiB).
pub const HEAP_SIZE_BYTES: usize = 6 * 1024 * 1024;

/// Default disk LBA offset used when mounting NyxFS persistent storage.
pub const DEFAULT_DISK_OFFSET: u32 = 0;

/// Fallback VGA text-mode dimensions when framebuffer is inactive.
pub const FB_FALLBACK_COLS: usize = 80;
pub const FB_FALLBACK_ROWS: usize = 25;

/// PIT timer frequency in Hz (mirrors `NYX_TIMER_HZ` in `config/nyxara.h`).
pub const TIMER_HZ: u32 = 100;
/// Serial COM1 baud rate (mirrors `NYX_SERIAL_BAUD` in `config/nyxara.h`).
pub const SERIAL_BAUD: u32 = 38400;
