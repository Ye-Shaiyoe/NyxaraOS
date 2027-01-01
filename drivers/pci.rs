//! Pure-Rust PCI bus enumerator and configuration space access.

use super::{inl, outl};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

const PCI_CONFIG_ADDR: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;

#[derive(Debug, Clone, Copy)]
pub struct PciDevice {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub header_type: u8,
    pub irq_line: u8,
    pub bars: [u32; 6],
}

impl PciDevice {
    /// Returns the memory-mapped base address encoded in `bars[idx]`, or `None`
    /// if the BAR is absent or an I/O-space BAR.
    pub fn mem_bar(&self, idx: usize) -> Option<usize> {
        let raw = *self.bars.get(idx)?;
        if raw == 0 || (raw & 1) != 0 {
            return None;
        }
        let addr = (raw & !0xF) as usize;
        if addr == 0 {
            None
        } else {
            Some(addr)
        }
    }

    pub fn enable_bus_master_mmio(&self) {
        let mut cmd = read_u16(self.bus, self.slot, self.func, 0x04);
        // Bit 1: Memory Space Enable, Bit 2: Bus Master Enable
        cmd |= (1 << 1) | (1 << 2);
        write_u16(self.bus, self.slot, self.func, 0x04, cmd);
    }

    pub fn enable_bus_master_all(&self) {
        let mut cmd = read_u16(self.bus, self.slot, self.func, 0x04);
        // Bit 0: I/O Space, Bit 1: Memory Space, Bit 2: Bus Master
        cmd |= (1 << 0) | (1 << 1) | (1 << 2);
        write_u16(self.bus, self.slot, self.func, 0x04, cmd);
    }
}

struct SafePciList(UnsafeCell<Vec<PciDevice>>);
unsafe impl Sync for SafePciList {}

static PCI_DEVICES: SafePciList = SafePciList(UnsafeCell::new(Vec::new()));

#[inline]
fn config_address(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    (1u32 << 31)
        | ((bus as u32) << 16)
        | (((slot & 0x1F) as u32) << 11)
        | (((func & 0x07) as u32) << 8)
        | ((offset & 0xFC) as u32)
}

pub fn read_u32(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    unsafe {
        outl(PCI_CONFIG_ADDR, config_address(bus, slot, func, offset));
        inl(PCI_CONFIG_DATA)
    }
}

pub fn write_u32(bus: u8, slot: u8, func: u8, offset: u8, val: u32) {
    unsafe {
        outl(PCI_CONFIG_ADDR, config_address(bus, slot, func, offset));
        outl(PCI_CONFIG_DATA, val);
    }
}

pub fn read_u16(bus: u8, slot: u8, func: u8, offset: u8) -> u16 {
    let dword = read_u32(bus, slot, func, offset);
    ((dword >> (((offset & 2) as u32) * 8)) & 0xFFFF) as u16
}

pub fn write_u16(bus: u8, slot: u8, func: u8, offset: u8, val: u16) {
    let shift = ((offset & 2) as u32) * 8;
    let old = read_u32(bus, slot, func, offset);
    let updated = (old & !(0xFFFFu32 << shift)) | ((val as u32) << shift);
    write_u32(bus, slot, func, offset, updated);
}

pub fn read_u8(bus: u8, slot: u8, func: u8, offset: u8) -> u8 {
    let dword = read_u32(bus, slot, func, offset);
    ((dword >> (((offset & 3) as u32) * 8)) & 0xFF) as u8
}

fn probe(bus: u8, slot: u8, func: u8) -> Option<PciDevice> {
    let vendor_id = read_u16(bus, slot, func, 0x00);
    if vendor_id == 0xFFFF || vendor_id == 0x0000 {
        return None;
    }

    let device_id = read_u16(bus, slot, func, 0x02);
    let class_reg = read_u32(bus, slot, func, 0x08);
    let prog_if = ((class_reg >> 8) & 0xFF) as u8;
    let subclass = ((class_reg >> 16) & 0xFF) as u8;
    let class_code = ((class_reg >> 24) & 0xFF) as u8;
    let header_type = read_u8(bus, slot, func, 0x0E);
    let irq_line = read_u8(bus, slot, func, 0x3C);

    let mut bars = [0u32; 6];
    if (header_type & 0x7F) == 0x00 {
        for (i, bar) in bars.iter_mut().enumerate() {
            *bar = read_u32(bus, slot, func, 0x10 + (i as u8) * 4);
        }
    }

    Some(PciDevice {
        bus,
        slot,
        func,
        vendor_id,
        device_id,
        class_code,
        subclass,
        prog_if,
        header_type,
        irq_line,
        bars,
    })
}

pub fn init() {
    let list = unsafe { &mut *PCI_DEVICES.0.get() };
    list.clear();

    for bus in 0u8..=255u8 {
        for slot in 0u8..32u8 {
            let Some(dev0) = probe(bus, slot, 0) else {
                continue;
            };
            let max_func = if (dev0.header_type & 0x80) != 0 {
                8u8
            } else {
                1u8
            };
            list.push(dev0);
            for func in 1..max_func {
                if let Some(dev) = probe(bus, slot, func) {
                    list.push(dev);
                }
            }
        }
    }

    crate::logln!("[PCI] Enumerated {} PCI function(s).", list.len());
    for dev in list.iter() {
        crate::logln!(
            "  PCI {:02X}:{:02X}.{} {:04X}:{:04X} class={:02X}:{:02X}:{:02X} irq={}",
            dev.bus,
            dev.slot,
            dev.func,
            dev.vendor_id,
            dev.device_id,
            dev.class_code,
            dev.subclass,
            dev.prog_if,
            dev.irq_line
        );
    }
}

pub fn devices() -> &'static [PciDevice] {
    unsafe { (&*PCI_DEVICES.0.get()).as_slice() }
}

pub fn find_by_id(vendor_id: u16, device_id: u16) -> Option<PciDevice> {
    devices()
        .iter()
        .copied()
        .find(|d| d.vendor_id == vendor_id && d.device_id == device_id)
}

pub fn find_by_class(class_code: u8, subclass: u8, prog_if: u8) -> Option<PciDevice> {
    devices().iter().copied().find(|d| {
        d.class_code == class_code && d.subclass == subclass && d.prog_if == prog_if
    })
}

pub fn class_name(class_code: u8, subclass: u8) -> &'static str {
    match (class_code, subclass) {
        (0x01, 0x01) => "IDE controller",
        (0x01, 0x06) => "SATA AHCI",
        (0x01, 0x08) => "NVMe controller",
        (0x01, _) => "Storage",
        (0x02, 0x00) => "Ethernet",
        (0x02, _) => "Network",
        (0x03, 0x00) => "VGA display",
        (0x03, _) => "Display",
        (0x04, 0x01) => "Audio",
        (0x04, 0x03) => "HD Audio",
        (0x06, 0x00) => "Host bridge",
        (0x06, 0x01) => "ISA bridge",
        (0x06, 0x04) => "PCI bridge",
        (0x06, 0x80) => "Bridge",
        (0x0C, 0x03) => "USB controller",
        _ => "Other",
    }
}
