//! Pure-Rust SATA AHCI 1.0 storage driver.
//!
//! Enumerates PCI class 0x01:0x06:0x01, maps ABAR (BAR5) as uncacheable MMIO,
//! rebases active SATA ports onto PMM-allocated Command Lists / FIS / Command
//! Tables, and issues real FIS H2D commands (`IDENTIFY DEVICE`, `READ DMA EXT`,
//! `WRITE DMA EXT`) through PRDT DMA.

use super::{map_mmio, mmio_read32, mmio_write32, pci, spin_delay};
use crate::pmm;
use core::cell::UnsafeCell;
use core::sync::atomic::{fence, Ordering};

pub const SECTOR_SIZE: usize = 512;
const MAX_PORTS: usize = 32;
const MAX_SATA_DEVS: usize = 8;
const MAX_SECTORS_PER_CMD: usize = 8; // Matches 4 KiB DMA bounce buffer

const ABAR_MAP_SIZE: usize = 0x2000; // 8 KiB covers HBA regs + 32 port blocks (0x1100)

// HBA Generic Host Control registers
const HBA_CAP: usize = 0x00;
const HBA_GHC: usize = 0x04;
const HBA_IS: usize = 0x08;
const HBA_PI: usize = 0x0C;
const HBA_VS: usize = 0x10;

const GHC_AE: u32 = 1 << 31; // AHCI Enable

// Per-port register offsets (port base = 0x100 + port * 0x80)
const PORT_CLB: usize = 0x00;
const PORT_CLBU: usize = 0x04;
const PORT_FB: usize = 0x08;
const PORT_FBU: usize = 0x0C;
const PORT_IS: usize = 0x10;
const PORT_IE: usize = 0x14;
const PORT_CMD: usize = 0x18;
const PORT_TFD: usize = 0x20;
const PORT_SIG: usize = 0x24;
const PORT_SSTS: usize = 0x28;
const PORT_SERR: usize = 0x30;
const PORT_CI: usize = 0x38;

const PORT_CMD_ST: u32 = 1 << 0;
const PORT_CMD_FRE: u32 = 1 << 4;
const PORT_CMD_FR: u32 = 1 << 14;
const PORT_CMD_CR: u32 = 1 << 15;

const PORT_IS_TFES: u32 = 1 << 30;
const PORT_TFD_DRQ: u32 = 1 << 3;
const PORT_TFD_BSY: u32 = 1 << 7;

const SATA_SIG_ATA: u32 = 0x0000_0101;
const SSTS_DET_PRESENT: u32 = 0x03;
const SSTS_IPM_ACTIVE: u32 = 0x01;

// ATA commands
const ATA_CMD_IDENTIFY: u8 = 0xEC;
const ATA_CMD_READ_DMA_EXT: u8 = 0x25;
const ATA_CMD_WRITE_DMA_EXT: u8 = 0x35;

const FIS_TYPE_REG_H2D: u8 = 0x27;

#[repr(C)]
#[derive(Clone, Copy)]
struct HbaCmdHeader {
    flags: u16, // bits 0..4: CFL in dwords, bit 6: Write
    prdtl: u16,
    prdbc: u32,
    ctba: u32,
    ctbau: u32,
    rsv: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HbaPrdtEntry {
    dba: u32,
    dbau: u32,
    rsv0: u32,
    dbc_i: u32, // bits 0..21: byte count - 1
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HbaCmdTable {
    cfis: [u8; 64],
    acmd: [u8; 16],
    rsv: [u8; 48],
    prdt: [HbaPrdtEntry; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FisRegH2D {
    fis_type: u8,
    pmport_c: u8,
    command: u8,
    featurel: u8,
    lba0: u8,
    lba1: u8,
    lba2: u8,
    device: u8,
    lba3: u8,
    lba4: u8,
    lba5: u8,
    featureh: u8,
    countl: u8,
    counth: u8,
    icc: u8,
    control: u8,
    rsv: [u8; 4],
}

#[derive(Clone, Copy)]
pub struct AhciPortInfo {
    pub port: u8,
    pub sectors: u64,
    pub model: [u8; 40],
}

impl AhciPortInfo {
    pub fn model_str(&self) -> &str {
        let len = self
            .model
            .iter()
            .rposition(|&b| b != 0 && b != b' ')
            .map(|i| i + 1)
            .unwrap_or(0);
        core::str::from_utf8(&self.model[..len]).unwrap_or("SATA Drive")
    }
}

#[derive(Clone, Copy)]
struct PortState {
    active: bool,
    port: u8,
    clb: usize,
    #[allow(dead_code)]
    fb: usize,
    ctba: usize,
    dma_buf: usize,
    sectors: u64,
    model: [u8; 40],
}

impl PortState {
    const fn empty() -> Self {
        Self {
            active: false,
            port: 0,
            clb: 0,
            fb: 0,
            ctba: 0,
            dma_buf: 0,
            sectors: 0,
            model: [0; 40],
        }
    }
}

struct AhciState {
    available: bool,
    abar: usize,
    version: u32,
    cap: u32,
    pi: u32,
    bus: u8,
    slot: u8,
    func: u8,
    irq: u8,
    port_count: usize,
    ports: [PortState; MAX_SATA_DEVS],
}

impl AhciState {
    const fn new() -> Self {
        Self {
            available: false,
            abar: 0,
            version: 0,
            cap: 0,
            pi: 0,
            bus: 0,
            slot: 0,
            func: 0,
            irq: 0,
            port_count: 0,
            ports: [PortState::empty(); MAX_SATA_DEVS],
        }
    }
}

#[derive(Clone, Copy)]
pub struct AhciControllerInfo {
    pub abar: usize,
    pub version: u32,
    pub cap: u32,
    pub pi: u32,
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub irq: u8,
    pub port_count: usize,
}

struct SafeAhci(UnsafeCell<AhciState>);
unsafe impl Sync for SafeAhci {}

static STATE: SafeAhci = SafeAhci(UnsafeCell::new(AhciState::new()));

#[inline]
fn port_off(port: u8, reg: usize) -> usize {
    0x100 + (port as usize) * 0x80 + reg
}

unsafe fn stop_cmd(abar: usize, port: u8) {
    let mut cmd = mmio_read32(abar, port_off(port, PORT_CMD));
    cmd &= !PORT_CMD_ST;
    mmio_write32(abar, port_off(port, PORT_CMD), cmd);
    for _ in 0..100_000 {
        if (mmio_read32(abar, port_off(port, PORT_CMD)) & PORT_CMD_CR) == 0 {
            break;
        }
        spin_delay(8);
    }

    cmd = mmio_read32(abar, port_off(port, PORT_CMD));
    cmd &= !PORT_CMD_FRE;
    mmio_write32(abar, port_off(port, PORT_CMD), cmd);
    for _ in 0..100_000 {
        if (mmio_read32(abar, port_off(port, PORT_CMD)) & PORT_CMD_FR) == 0 {
            break;
        }
        spin_delay(8);
    }
}

unsafe fn start_cmd(abar: usize, port: u8) {
    for _ in 0..100_000 {
        if (mmio_read32(abar, port_off(port, PORT_CMD)) & PORT_CMD_CR) == 0 {
            break;
        }
        spin_delay(8);
    }
    let mut cmd = mmio_read32(abar, port_off(port, PORT_CMD));
    cmd |= PORT_CMD_FRE;
    mmio_write32(abar, port_off(port, PORT_CMD), cmd);
    cmd |= PORT_CMD_ST;
    mmio_write32(abar, port_off(port, PORT_CMD), cmd);
}

unsafe fn issue_cmd(
    abar: usize,
    ps: &PortState,
    ata_cmd: u8,
    lba: u64,
    sector_count: u16,
    byte_count: usize,
    write: bool,
) -> Result<(), &'static str> {
    // Wait until port is not busy.
    for _ in 0..500_000 {
        let tfd = mmio_read32(abar, port_off(ps.port, PORT_TFD));
        if (tfd & (PORT_TFD_BSY | PORT_TFD_DRQ)) == 0 {
            break;
        }
        spin_delay(4);
    }
    let tfd = mmio_read32(abar, port_off(ps.port, PORT_TFD));
    if (tfd & (PORT_TFD_BSY | PORT_TFD_DRQ)) != 0 {
        return Err("AHCI port hung (BSY/DRQ)");
    }

    // Clear pending interrupt status.
    mmio_write32(abar, port_off(ps.port, PORT_IS), 0xFFFF_FFFF);

    // Prepare command header (slot 0).
    let hdr = ps.clb as *mut HbaCmdHeader;
    let cfl = (core::mem::size_of::<FisRegH2D>() / 4) as u16;
    (*hdr).flags = cfl | if write { 1 << 6 } else { 0 };
    (*hdr).prdtl = 1;
    (*hdr).prdbc = 0;
    (*hdr).ctba = ps.ctba as u32;
    (*hdr).ctbau = 0;

    // Prepare command table + single PRDT entry pointing at dma_buf.
    let tbl = ps.ctba as *mut HbaCmdTable;
    core::ptr::write_bytes(tbl as *mut u8, 0, core::mem::size_of::<HbaCmdTable>());
    (*tbl).prdt[0].dba = ps.dma_buf as u32;
    (*tbl).prdt[0].dbau = 0;
    (*tbl).prdt[0].rsv0 = 0;
    (*tbl).prdt[0].dbc_i = (byte_count.saturating_sub(1)) as u32;

    // Build Register H2D FIS.
    let fis = &mut *((*tbl).cfis.as_mut_ptr() as *mut FisRegH2D);
    fis.fis_type = FIS_TYPE_REG_H2D;
    fis.pmport_c = 0x80; // Command register update
    fis.command = ata_cmd;
    fis.lba0 = (lba & 0xFF) as u8;
    fis.lba1 = ((lba >> 8) & 0xFF) as u8;
    fis.lba2 = ((lba >> 16) & 0xFF) as u8;
    fis.lba3 = ((lba >> 24) & 0xFF) as u8;
    fis.lba4 = ((lba >> 32) & 0xFF) as u8;
    fis.lba5 = ((lba >> 40) & 0xFF) as u8;
    fis.device = if ata_cmd == ATA_CMD_IDENTIFY {
        0x00
    } else {
        0x40 // LBA mode
    };
    fis.countl = (sector_count & 0xFF) as u8;
    fis.counth = ((sector_count >> 8) & 0xFF) as u8;

    fence(Ordering::SeqCst);

    // Issue slot 0.
    mmio_write32(abar, port_off(ps.port, PORT_CI), 1);

    // Poll completion.
    for _ in 0..1_000_000 {
        let ci = mmio_read32(abar, port_off(ps.port, PORT_CI));
        if (ci & 1) == 0 {
            fence(Ordering::Acquire);
            if (mmio_read32(abar, port_off(ps.port, PORT_IS)) & PORT_IS_TFES) != 0 {
                return Err("AHCI task file error");
            }
            return Ok(());
        }
        if (mmio_read32(abar, port_off(ps.port, PORT_IS)) & PORT_IS_TFES) != 0 {
            return Err("AHCI task file error");
        }
        spin_delay(4);
    }

    Err("AHCI command timeout")
}

unsafe fn init_port(abar: usize, port: u8) -> Option<PortState> {
    let clb = pmm::alloc_frame()?;
    let fb = match pmm::alloc_frame() {
        Some(f) => f,
        None => {
            pmm::free_frame(clb);
            return None;
        }
    };
    let ctba = match pmm::alloc_frame() {
        Some(f) => f,
        None => {
            pmm::free_frame(clb);
            pmm::free_frame(fb);
            return None;
        }
    };
    let dma_buf = match pmm::alloc_frame() {
        Some(f) => f,
        None => {
            pmm::free_frame(clb);
            pmm::free_frame(fb);
            pmm::free_frame(ctba);
            return None;
        }
    };

    core::ptr::write_bytes(clb as *mut u8, 0, pmm::PAGE_SIZE);
    core::ptr::write_bytes(fb as *mut u8, 0, pmm::PAGE_SIZE);
    core::ptr::write_bytes(ctba as *mut u8, 0, pmm::PAGE_SIZE);
    core::ptr::write_bytes(dma_buf as *mut u8, 0, pmm::PAGE_SIZE);

    stop_cmd(abar, port);

    mmio_write32(abar, port_off(port, PORT_CLB), clb as u32);
    mmio_write32(abar, port_off(port, PORT_CLBU), 0);
    mmio_write32(abar, port_off(port, PORT_FB), fb as u32);
    mmio_write32(abar, port_off(port, PORT_FBU), 0);
    mmio_write32(abar, port_off(port, PORT_SERR), 0xFFFF_FFFF);
    mmio_write32(abar, port_off(port, PORT_IS), 0xFFFF_FFFF);
    mmio_write32(abar, port_off(port, PORT_IE), 0);

    start_cmd(abar, port);

    let mut ps = PortState {
        active: true,
        port,
        clb,
        fb,
        ctba,
        dma_buf,
        sectors: 0,
        model: [0; 40],
    };

    if issue_cmd(abar, &ps, ATA_CMD_IDENTIFY, 0, 1, SECTOR_SIZE, false).is_ok() {
        let id_words = dma_buf as *const u16;
        // Model string: words 27..47, big-endian byte order per word.
        for i in 0..20 {
            let w = core::ptr::read_volatile(id_words.add(27 + i));
            ps.model[i * 2] = (w >> 8) as u8;
            ps.model[i * 2 + 1] = (w & 0xFF) as u8;
        }
        // LBA48 addressable sectors: words 100..104.
        let s0 = core::ptr::read_volatile(id_words.add(100)) as u64;
        let s1 = core::ptr::read_volatile(id_words.add(101)) as u64;
        let s2 = core::ptr::read_volatile(id_words.add(102)) as u64;
        let s3 = core::ptr::read_volatile(id_words.add(103)) as u64;
        let lba48 = s0 | (s1 << 16) | (s2 << 32) | (s3 << 48);
        if lba48 > 0 {
            ps.sectors = lba48;
        } else {
            let l0 = core::ptr::read_volatile(id_words.add(60)) as u64;
            let l1 = core::ptr::read_volatile(id_words.add(61)) as u64;
            ps.sectors = l0 | (l1 << 16);
        }
    }

    Some(ps)
}

pub fn init() -> bool {
    let Some(dev) = pci::find_by_class(0x01, 0x06, 0x01) else {
        return false;
    };
    let Some(abar) = dev.mem_bar(5) else {
        crate::logln!("[AHCI] Found SATA controller {:04X}:{:04X} but BAR5 (ABAR) invalid.", dev.vendor_id, dev.device_id);
        return false;
    };

    if map_mmio(abar, ABAR_MAP_SIZE).is_err() {
        crate::logln!("[AHCI] Failed to map ABAR MMIO at 0x{:08X}.", abar);
        return false;
    }

    dev.enable_bus_master_mmio();

    unsafe {
        // Enable AHCI mode (GHC.AE).
        let ghc = mmio_read32(abar, HBA_GHC);
        mmio_write32(abar, HBA_GHC, ghc | GHC_AE);
        mmio_write32(abar, HBA_IS, 0xFFFF_FFFF);

        let version = mmio_read32(abar, HBA_VS);
        let cap = mmio_read32(abar, HBA_CAP);
        let pi = mmio_read32(abar, HBA_PI);

        let st = &mut *STATE.0.get();
        st.available = true;
        st.abar = abar;
        st.version = version;
        st.cap = cap;
        st.pi = pi;
        st.bus = dev.bus;
        st.slot = dev.slot;
        st.func = dev.func;
        st.irq = dev.irq_line;
        st.port_count = 0;

        for p in 0..MAX_PORTS as u8 {
            if (pi & (1u32 << p)) == 0 {
                continue;
            }
            let ssts = mmio_read32(abar, port_off(p, PORT_SSTS));
            let det = ssts & 0x0F;
            let ipm = (ssts >> 8) & 0x0F;
            if det != SSTS_DET_PRESENT || ipm != SSTS_IPM_ACTIVE {
                continue;
            }
            let sig = mmio_read32(abar, port_off(p, PORT_SIG));
            if sig != SATA_SIG_ATA {
                continue;
            }
            if st.port_count >= MAX_SATA_DEVS {
                break;
            }
            if let Some(ps) = init_port(abar, p) {
                let info = AhciPortInfo {
                    port: ps.port,
                    sectors: ps.sectors,
                    model: ps.model,
                };
                crate::logln!(
                    "[AHCI] Port {} SATA: '{}' ({} sectors, {} MiB)",
                    info.port,
                    info.model_str(),
                    info.sectors,
                    (info.sectors * SECTOR_SIZE as u64) / (1024 * 1024)
                );
                st.ports[st.port_count] = ps;
                st.port_count += 1;
            }
        }

        crate::logln!(
            "[AHCI] Controller {:04X}:{:04X} ABAR=0x{:08X} ver={}.{} PI=0x{:08X} drives={}",
            dev.vendor_id,
            dev.device_id,
            abar,
            version >> 16,
            version & 0xFFFF,
            pi,
            st.port_count
        );
    }

    true
}

pub fn is_available() -> bool {
    unsafe { (*STATE.0.get()).available }
}

pub fn controller_info() -> Option<AhciControllerInfo> {
    unsafe {
        let st = &*STATE.0.get();
        if !st.available {
            return None;
        }
        Some(AhciControllerInfo {
            abar: st.abar,
            version: st.version,
            cap: st.cap,
            pi: st.pi,
            bus: st.bus,
            slot: st.slot,
            func: st.func,
            irq: st.irq,
            port_count: st.port_count,
        })
    }
}

pub fn port_count() -> usize {
    unsafe { (*STATE.0.get()).port_count }
}

pub fn port_info(idx: usize) -> Option<AhciPortInfo> {
    unsafe {
        let st = &*STATE.0.get();
        if idx >= st.port_count || !st.ports[idx].active {
            return None;
        }
        let p = &st.ports[idx];
        Some(AhciPortInfo {
            port: p.port,
            sectors: p.sectors,
            model: p.model,
        })
    }
}

pub fn read_sectors(drive_idx: usize, mut lba: u64, buf: &mut [u8]) -> Result<usize, &'static str> {
    if buf.is_empty() || buf.len() % SECTOR_SIZE != 0 {
        return Err("Buffer length must be non-zero multiple of 512");
    }
    unsafe {
        let st = &*STATE.0.get();
        if !st.available || drive_idx >= st.port_count || !st.ports[drive_idx].active {
            return Err("AHCI drive not available");
        }
        let ps = &st.ports[drive_idx];
        let total_sectors = buf.len() / SECTOR_SIZE;
        let mut done = 0usize;

        while done < total_sectors {
            let chunk = (total_sectors - done).min(MAX_SECTORS_PER_CMD);
            let bytes = chunk * SECTOR_SIZE;
            issue_cmd(st.abar, ps, ATA_CMD_READ_DMA_EXT, lba, chunk as u16, bytes, false)?;
            core::ptr::copy_nonoverlapping(
                ps.dma_buf as *const u8,
                buf.as_mut_ptr().add(done * SECTOR_SIZE),
                bytes,
            );
            done += chunk;
            lba += chunk as u64;
        }
        Ok(done)
    }
}

pub fn write_sectors(drive_idx: usize, mut lba: u64, buf: &[u8]) -> Result<usize, &'static str> {
    if buf.is_empty() || buf.len() % SECTOR_SIZE != 0 {
        return Err("Buffer length must be non-zero multiple of 512");
    }
    unsafe {
        let st = &*STATE.0.get();
        if !st.available || drive_idx >= st.port_count || !st.ports[drive_idx].active {
            return Err("AHCI drive not available");
        }
        let ps = &st.ports[drive_idx];
        let total_sectors = buf.len() / SECTOR_SIZE;
        let mut done = 0usize;

        while done < total_sectors {
            let chunk = (total_sectors - done).min(MAX_SECTORS_PER_CMD);
            let bytes = chunk * SECTOR_SIZE;
            core::ptr::copy_nonoverlapping(
                buf.as_ptr().add(done * SECTOR_SIZE),
                ps.dma_buf as *mut u8,
                bytes,
            );
            issue_cmd(st.abar, ps, ATA_CMD_WRITE_DMA_EXT, lba, chunk as u16, bytes, true)?;
            done += chunk;
            lba += chunk as u64;
        }
        Ok(done)
    }
}
