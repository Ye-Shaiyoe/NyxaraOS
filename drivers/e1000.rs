//! Pure-Rust Intel 8254x (E1000) Gigabit Ethernet driver.
//!
//! Uses MMIO BAR0 register access and PMM-backed TX/RX descriptor rings
//! (32 RX descriptors, 16 TX descriptors, 2048-byte packet buffers).
//! Supports polling TX/RX compatible with NyxaraOS's `net::poll()` loop.

use super::{map_mmio, mmio_read32, mmio_write32, pci, spin_delay};
use crate::pmm;
use core::cell::UnsafeCell;
use core::sync::atomic::{fence, Ordering};

const INTEL_VENDOR_ID: u16 = 0x8086;
const SUPPORTED_DEVICE_IDS: [u16; 4] = [
    0x100E, // 82540EM (QEMU default -device e1000)
    0x100F, // 82545EM
    0x1004, // 82543GC
    0x10D3, // 82574L (e1000e)
];

const MMIO_SIZE: usize = 0x20000; // 128 KiB

// Register offsets
const REG_CTRL: usize = 0x0000;
const REG_STATUS: usize = 0x0008;
const REG_EERD: usize = 0x0014;
const REG_ICR: usize = 0x00C0;
const REG_IMC: usize = 0x00D8;
const REG_RCTL: usize = 0x0100;
const REG_TCTL: usize = 0x0400;
const REG_TIPG: usize = 0x0410;
const REG_RDBAL: usize = 0x2800;
const REG_RDBAH: usize = 0x2804;
const REG_RDLEN: usize = 0x2808;
const REG_RDH: usize = 0x2810;
const REG_RDT: usize = 0x2818;
const REG_TDBAL: usize = 0x3800;
const REG_TDBAH: usize = 0x3804;
const REG_TDLEN: usize = 0x3808;
const REG_TDH: usize = 0x3810;
const REG_TDT: usize = 0x3818;
const REG_MTA: usize = 0x5200;
const REG_RAL0: usize = 0x5400;
const REG_RAH0: usize = 0x5404;

// CTRL bits
const CTRL_SLU: u32 = 1 << 6; // Set Link Up
const CTRL_RST: u32 = 1 << 26; // Device Reset

// STATUS bits
const STATUS_LU: u32 = 1 << 1; // Link Up

// RCTL bits
const RCTL_EN: u32 = 1 << 1;
const RCTL_BAM: u32 = 1 << 15; // Broadcast Accept Mode
const RCTL_SECRC: u32 = 1 << 26; // Strip Ethernet CRC

// TCTL bits
const TCTL_EN: u32 = 1 << 1;
const TCTL_PSP: u32 = 1 << 3; // Pad Short Packets
const TCTL_CT_SHIFT: u32 = 4;
const TCTL_COLD_SHIFT: u32 = 12;

// Descriptor command & status bits
const TDESC_CMD_EOP: u8 = 1 << 0;
const TDESC_CMD_IFCS: u8 = 1 << 1;
const TDESC_CMD_RS: u8 = 1 << 3;
const TDESC_STA_DD: u8 = 1 << 0;
const RDESC_STA_DD: u8 = 1 << 0;

const NUM_RX_DESC: usize = 32;
const NUM_TX_DESC: usize = 16;
const BUF_SIZE: usize = 2048;

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct RxDesc {
    addr: u64,
    length: u16,
    checksum: u16,
    status: u8,
    errors: u8,
    special: u16,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct TxDesc {
    addr: u64,
    length: u16,
    cso: u8,
    cmd: u8,
    status: u8,
    css: u8,
    special: u16,
}

#[derive(Clone, Copy)]
pub struct E1000Info {
    pub active: bool,
    pub link_up: bool,
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub device_id: u16,
    pub mmio_base: usize,
    pub irq: u8,
    pub mac: [u8; 6],
    pub rx_pkts: u32,
    pub tx_pkts: u32,
    pub rx_bytes: u32,
    pub tx_bytes: u32,
}

struct E1000State {
    active: bool,
    dev: Option<pci::PciDevice>,
    mmio: usize,
    mac: [u8; 6],
    rx_ring: *mut RxDesc,
    tx_ring: *mut TxDesc,
    rx_bufs: [usize; NUM_RX_DESC],
    tx_bufs: [usize; NUM_TX_DESC],
    rx_cur: usize,
    tx_cur: usize,
    rx_pkts: u32,
    tx_pkts: u32,
    rx_bytes: u32,
    tx_bytes: u32,
}

impl E1000State {
    const fn new() -> Self {
        Self {
            active: false,
            dev: None,
            mmio: 0,
            mac: [0; 6],
            rx_ring: core::ptr::null_mut(),
            tx_ring: core::ptr::null_mut(),
            rx_bufs: [0; NUM_RX_DESC],
            tx_bufs: [0; NUM_TX_DESC],
            rx_cur: 0,
            tx_cur: 0,
            rx_pkts: 0,
            tx_pkts: 0,
            rx_bytes: 0,
            tx_bytes: 0,
        }
    }
}

struct SafeE1000(UnsafeCell<E1000State>);
unsafe impl Sync for SafeE1000 {}

static STATE: SafeE1000 = SafeE1000(UnsafeCell::new(E1000State::new()));

fn find_device() -> Option<pci::PciDevice> {
    for &id in SUPPORTED_DEVICE_IDS.iter() {
        if let Some(dev) = pci::find_by_id(INTEL_VENDOR_ID, id) {
            return Some(dev);
        }
    }
    None
}

unsafe fn read_eeprom(mmio: usize, offset: u8) -> Option<u16> {
    mmio_write32(mmio, REG_EERD, ((offset as u32) << 8) | 1);
    for _ in 0..10_000 {
        let val = mmio_read32(mmio, REG_EERD);
        if (val & (1 << 4)) != 0 {
            return Some((val >> 16) as u16);
        }
        spin_delay(16);
    }
    None
}

unsafe fn read_mac(mmio: usize) -> [u8; 6] {
    // Try EEPROM words 0..2 first.
    if let (Some(w0), Some(w1), Some(w2)) = (
        read_eeprom(mmio, 0),
        read_eeprom(mmio, 1),
        read_eeprom(mmio, 2),
    ) {
        let mac = [
            (w0 & 0xFF) as u8,
            (w0 >> 8) as u8,
            (w1 & 0xFF) as u8,
            (w1 >> 8) as u8,
            (w2 & 0xFF) as u8,
            (w2 >> 8) as u8,
        ];
        let all_zero = mac.iter().all(|&b| b == 0x00);
        let all_ff = mac.iter().all(|&b| b == 0xFF);
        if !all_zero && !all_ff {
            return mac;
        }
    }

    // Fallback to RAL0 / RAH0.
    let ral = mmio_read32(mmio, REG_RAL0);
    let rah = mmio_read32(mmio, REG_RAH0);
    [
        (ral & 0xFF) as u8,
        ((ral >> 8) & 0xFF) as u8,
        ((ral >> 16) & 0xFF) as u8,
        ((ral >> 24) & 0xFF) as u8,
        (rah & 0xFF) as u8,
        ((rah >> 8) & 0xFF) as u8,
    ]
}

pub fn init() -> bool {
    let Some(dev) = find_device() else {
        return false;
    };
    let Some(bar0) = dev.mem_bar(0) else {
        crate::logln!("[E1000] Found PCI device {:04X}:{:04X} but BAR0 is not MMIO.", dev.vendor_id, dev.device_id);
        return false;
    };

    if map_mmio(bar0, MMIO_SIZE).is_err() {
        crate::logln!("[E1000] Failed to map BAR0 MMIO at 0x{:08X}.", bar0);
        return false;
    }

    dev.enable_bus_master_mmio();

    // Allocate descriptor rings (1 frame each) and packet buffers (2 per 4 KiB frame).
    let Some(rx_ring_phys) = pmm::alloc_frame() else {
        crate::logln!("[E1000] OOM allocating RX descriptor ring.");
        return false;
    };
    let Some(tx_ring_phys) = pmm::alloc_frame() else {
        pmm::free_frame(rx_ring_phys);
        crate::logln!("[E1000] OOM allocating TX descriptor ring.");
        return false;
    };

    let rx_buf_frames = (NUM_RX_DESC * BUF_SIZE) / pmm::PAGE_SIZE;
    let tx_buf_frames = (NUM_TX_DESC * BUF_SIZE) / pmm::PAGE_SIZE;
    let Some(rx_buf_base) = pmm::alloc_frames(rx_buf_frames) else {
        pmm::free_frame(rx_ring_phys);
        pmm::free_frame(tx_ring_phys);
        crate::logln!("[E1000] OOM allocating RX DMA buffers.");
        return false;
    };
    let Some(tx_buf_base) = pmm::alloc_frames(tx_buf_frames) else {
        for i in 0..rx_buf_frames {
            pmm::free_frame(rx_buf_base + i * pmm::PAGE_SIZE);
        }
        pmm::free_frame(rx_ring_phys);
        pmm::free_frame(tx_ring_phys);
        crate::logln!("[E1000] OOM allocating TX DMA buffers.");
        return false;
    };

    unsafe {
        core::ptr::write_bytes(rx_ring_phys as *mut u8, 0, pmm::PAGE_SIZE);
        core::ptr::write_bytes(tx_ring_phys as *mut u8, 0, pmm::PAGE_SIZE);
        core::ptr::write_bytes(rx_buf_base as *mut u8, 0, rx_buf_frames * pmm::PAGE_SIZE);
        core::ptr::write_bytes(tx_buf_base as *mut u8, 0, tx_buf_frames * pmm::PAGE_SIZE);

        // Disable interrupts and reset controller.
        mmio_write32(bar0, REG_IMC, 0xFFFF_FFFF);
        let ctrl = mmio_read32(bar0, REG_CTRL);
        mmio_write32(bar0, REG_CTRL, ctrl | CTRL_RST);
        for _ in 0..100_000 {
            if (mmio_read32(bar0, REG_CTRL) & CTRL_RST) == 0 {
                break;
            }
            spin_delay(16);
        }

        // Disable interrupts again after reset and bring link up.
        mmio_write32(bar0, REG_IMC, 0xFFFF_FFFF);
        let _ = mmio_read32(bar0, REG_ICR);
        let ctrl = mmio_read32(bar0, REG_CTRL);
        mmio_write32(bar0, REG_CTRL, ctrl | CTRL_SLU);

        let mac = read_mac(bar0);

        // Program RAL0/RAH0 with Receive Address Valid (bit 31).
        let ral = (mac[0] as u32)
            | ((mac[1] as u32) << 8)
            | ((mac[2] as u32) << 16)
            | ((mac[3] as u32) << 24);
        let rah = (mac[4] as u32) | ((mac[5] as u32) << 8) | (1 << 31);
        mmio_write32(bar0, REG_RAL0, ral);
        mmio_write32(bar0, REG_RAH0, rah);

        // Clear multicast table array.
        for i in 0..128 {
            mmio_write32(bar0, REG_MTA + i * 4, 0);
        }

        let st = &mut *STATE.0.get();
        st.dev = Some(dev);
        st.mmio = bar0;
        st.mac = mac;
        st.rx_ring = rx_ring_phys as *mut RxDesc;
        st.tx_ring = tx_ring_phys as *mut TxDesc;
        st.rx_cur = 0;
        st.tx_cur = 0;
        st.rx_pkts = 0;
        st.tx_pkts = 0;
        st.rx_bytes = 0;
        st.tx_bytes = 0;

        for i in 0..NUM_RX_DESC {
            let buf_phys = rx_buf_base + i * BUF_SIZE;
            st.rx_bufs[i] = buf_phys;
            let desc = st.rx_ring.add(i);
            (*desc).addr = buf_phys as u64;
            (*desc).status = 0;
            (*desc).length = 0;
        }
        for i in 0..NUM_TX_DESC {
            let buf_phys = tx_buf_base + i * BUF_SIZE;
            st.tx_bufs[i] = buf_phys;
            let desc = st.tx_ring.add(i);
            (*desc).addr = buf_phys as u64;
            (*desc).status = TDESC_STA_DD; // Mark initially free
            (*desc).cmd = 0;
            (*desc).length = 0;
        }

        fence(Ordering::SeqCst);

        // Configure RX ring.
        mmio_write32(bar0, REG_RDBAL, rx_ring_phys as u32);
        mmio_write32(bar0, REG_RDBAH, 0);
        mmio_write32(
            bar0,
            REG_RDLEN,
            (NUM_RX_DESC * core::mem::size_of::<RxDesc>()) as u32,
        );
        mmio_write32(bar0, REG_RDH, 0);
        mmio_write32(bar0, REG_RDT, (NUM_RX_DESC - 1) as u32);
        mmio_write32(bar0, REG_RCTL, RCTL_EN | RCTL_BAM | RCTL_SECRC);

        // Configure TX ring.
        mmio_write32(bar0, REG_TDBAL, tx_ring_phys as u32);
        mmio_write32(bar0, REG_TDBAH, 0);
        mmio_write32(
            bar0,
            REG_TDLEN,
            (NUM_TX_DESC * core::mem::size_of::<TxDesc>()) as u32,
        );
        mmio_write32(bar0, REG_TDH, 0);
        mmio_write32(bar0, REG_TDT, 0);
        mmio_write32(
            bar0,
            REG_TCTL,
            TCTL_EN | TCTL_PSP | (15 << TCTL_CT_SHIFT) | (64 << TCTL_COLD_SHIFT),
        );
        mmio_write32(bar0, REG_TIPG, 10 | (8 << 10) | (6 << 20));

        st.active = true;

        let link_up = (mmio_read32(bar0, REG_STATUS) & STATUS_LU) != 0;
        crate::logln!(
            "[E1000] Intel {:04X}:{:04X} at BAR0=0x{:08X} MAC={:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} link={}",
            dev.vendor_id,
            dev.device_id,
            bar0,
            mac[0],
            mac[1],
            mac[2],
            mac[3],
            mac[4],
            mac[5],
            if link_up { "UP" } else { "DOWN" }
        );
    }

    true
}

pub fn is_active() -> bool {
    unsafe { (*STATE.0.get()).active }
}

pub fn is_link_up() -> bool {
    unsafe {
        let st = &*STATE.0.get();
        st.active && (mmio_read32(st.mmio, REG_STATUS) & STATUS_LU) != 0
    }
}

pub fn get_mac() -> [u8; 6] {
    unsafe { (*STATE.0.get()).mac }
}

pub fn get_stats() -> (u32, u32, u32, u32) {
    unsafe {
        let st = &*STATE.0.get();
        (st.rx_pkts, st.tx_pkts, st.rx_bytes, st.tx_bytes)
    }
}

pub fn info() -> Option<E1000Info> {
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return None;
        }
        let dev = st.dev?;
        Some(E1000Info {
            active: st.active,
            link_up: (mmio_read32(st.mmio, REG_STATUS) & STATUS_LU) != 0,
            bus: dev.bus,
            slot: dev.slot,
            func: dev.func,
            device_id: dev.device_id,
            mmio_base: st.mmio,
            irq: dev.irq_line,
            mac: st.mac,
            rx_pkts: st.rx_pkts,
            tx_pkts: st.tx_pkts,
            rx_bytes: st.rx_bytes,
            tx_bytes: st.tx_bytes,
        })
    }
}

pub fn has_packet() -> bool {
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return false;
        }
        fence(Ordering::Acquire);
        let status = core::ptr::read_volatile(&(*st.rx_ring.add(st.rx_cur)).status);
        (status & RDESC_STA_DD) != 0
    }
}

pub fn send_packet(data: &[u8]) -> Result<(), &'static str> {
    if data.is_empty() || data.len() > BUF_SIZE {
        return Err("Invalid packet length");
    }
    unsafe {
        let st = &mut *STATE.0.get();
        if !st.active {
            return Err("E1000 inactive");
        }

        let idx = st.tx_cur;
        let desc = st.tx_ring.add(idx);

        // Wait until this descriptor slot is complete.
        let mut ready = false;
        for _ in 0..100_000 {
            if (core::ptr::read_volatile(&(*desc).status) & TDESC_STA_DD) != 0 {
                ready = true;
                break;
            }
            spin_delay(8);
        }
        if !ready {
            return Err("E1000 TX ring full");
        }

        let buf = st.tx_bufs[idx] as *mut u8;
        core::ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());

        core::ptr::write_volatile(&mut (*desc).length, data.len() as u16);
        core::ptr::write_volatile(&mut (*desc).status, 0);
        core::ptr::write_volatile(&mut (*desc).cmd, TDESC_CMD_EOP | TDESC_CMD_IFCS | TDESC_CMD_RS);

        fence(Ordering::SeqCst);

        let next = (idx + 1) % NUM_TX_DESC;
        st.tx_cur = next;
        mmio_write32(st.mmio, REG_TDT, next as u32);

        st.tx_pkts = st.tx_pkts.wrapping_add(1);
        st.tx_bytes = st.tx_bytes.wrapping_add(data.len() as u32);
        Ok(())
    }
}

pub fn receive_packet(out: &mut [u8]) -> usize {
    unsafe {
        let st = &mut *STATE.0.get();
        if !st.active {
            return 0;
        }
        fence(Ordering::Acquire);
        let idx = st.rx_cur;
        let desc = st.rx_ring.add(idx);
        let status = core::ptr::read_volatile(&(*desc).status);
        if (status & RDESC_STA_DD) == 0 {
            return 0;
        }

        let pkt_len = core::ptr::read_volatile(&(*desc).length) as usize;
        let copy_len = pkt_len.min(out.len()).min(BUF_SIZE);
        if copy_len > 0 {
            core::ptr::copy_nonoverlapping(st.rx_bufs[idx] as *const u8, out.as_mut_ptr(), copy_len);
        }

        // Return descriptor back to hardware.
        core::ptr::write_volatile(&mut (*desc).status, 0);
        core::ptr::write_volatile(&mut (*desc).length, 0);
        fence(Ordering::Release);

        st.rx_cur = (idx + 1) % NUM_RX_DESC;
        mmio_write32(st.mmio, REG_RDT, idx as u32);

        st.rx_pkts = st.rx_pkts.wrapping_add(1);
        st.rx_bytes = st.rx_bytes.wrapping_add(copy_len as u32);
        copy_len
    }
}
