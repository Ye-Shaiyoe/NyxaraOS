//! NyxaraOS Rust Device Drivers subsystem.
//!
//! Contains pure-Rust (`no_std`) drivers built on top of NyxaraOS's
//! PMM, VMM, and x86 port/MMIO primitives:
//! - `pci`   — PCI bus enumerator and configuration space helper
//! - `e1000` — Intel 8254x Gigabit Ethernet controller (MMIO + DMA rings)
//! - `ahci`  — SATA AHCI 1.0 controller (MMIO + FIS/PRDT DMA)
//! - `sb16`  — Sound Blaster 16 ISA audio (DSP + 8237 DMA)

pub mod ahci;
pub mod e1000;
pub mod pci;
pub mod sb16;

use crate::vmm;
use core::arch::asm;

// ---------------------------------------------------------------------------
// Low-level x86 Port I/O helpers
// ---------------------------------------------------------------------------

#[inline]
pub unsafe fn outb(port: u16, val: u8) {
    asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    asm!("in al, dx", out("al") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

#[inline]
pub unsafe fn outw(port: u16, val: u16) {
    asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack, preserves_flags));
}

#[inline]
pub unsafe fn inw(port: u16) -> u16 {
    let val: u16;
    asm!("in ax, dx", out("ax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

#[inline]
pub unsafe fn outl(port: u16, val: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
}

#[inline]
pub unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    asm!("in eax, dx", out("eax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

#[inline]
pub unsafe fn io_wait() {
    outb(0x80, 0);
}

#[inline]
pub fn spin_delay(iters: u32) {
    for _ in 0..iters {
        unsafe {
            core::arch::asm!("pause", options(nomem, nostack, preserves_flags));
        }
    }
}

// ---------------------------------------------------------------------------
// MMIO mapping helper
// ---------------------------------------------------------------------------

/// Identity-map an MMIO physical range as writable and uncacheable (`PCD`).
/// Returns `Err` if `phys_addr` is zero or a page table allocation fails.
pub fn map_mmio(phys_addr: usize, size: usize) -> Result<usize, &'static str> {
    if phys_addr == 0 || size == 0 {
        return Err("Invalid MMIO range");
    }
    let start = phys_addr & !(vmm::PAGE_SIZE - 1);
    let end = (phys_addr + size + vmm::PAGE_SIZE - 1) & !(vmm::PAGE_SIZE - 1);
    let flags = vmm::PAGE_PRESENT | vmm::PAGE_WRITABLE | vmm::PAGE_NOCACHE;

    let mut addr = start;
    while addr < end {
        vmm::map_page(addr, addr, flags)?;
        addr += vmm::PAGE_SIZE;
    }
    Ok(phys_addr)
}

#[inline]
pub unsafe fn mmio_read32(base: usize, offset: usize) -> u32 {
    core::ptr::read_volatile((base + offset) as *const u32)
}

#[inline]
pub unsafe fn mmio_write32(base: usize, offset: usize, val: u32) {
    core::ptr::write_volatile((base + offset) as *mut u32, val);
}

// ---------------------------------------------------------------------------
// Subsystem initialization
// ---------------------------------------------------------------------------

/// Probe PCI bus and initialize all built-in Rust hardware drivers.
pub fn init() {
    crate::logln!("[Drivers] Initializing Rust driver subsystem...");
    pci::init();

    if e1000::init() {
        crate::logln!("[Drivers] e1000 ready.");
    }
    if ahci::init() {
        crate::logln!("[Drivers] AHCI ready.");
    }
    if sb16::init() {
        crate::logln!("[Drivers] SB16 ready.");
    }
}
