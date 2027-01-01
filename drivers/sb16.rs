//! Pure-Rust Sound Blaster 16 (SB16) ISA audio driver.
//!
//! Probes standard ISA base ports (`0x220`, fallback `0x240`), verifies DSP
//! reset handshake and version (`>= 4.0`), configures the Mixer, allocates a
//! 64 KiB-aligned ISA DMA buffer strictly below 16 MiB, and drives both
//! 8-bit unsigned mono PCM (DMA Ch. 1) and 16-bit signed mono PCM (DMA Ch. 5).

use super::{inb, outb, spin_delay};
use crate::pmm;
use crate::syscall::{isr_register_handler, Registers};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

extern "C" {
    fn timer_get_uptime_ms() -> u32;
}

const SB16_BASES: [u16; 2] = [0x220, 0x240];
const ISA_DMA_LIMIT: usize = 0x0100_0000; // 16 MiB (24-bit ISA DMA address limit)
const DMA_BUF_FRAMES: usize = 8; // 32 KiB buffer (fits cleanly within one 64 KiB DMA page)
const DMA_BUF_BYTES: usize = DMA_BUF_FRAMES * pmm::PAGE_SIZE;

// DSP offsets relative to base port
const OFF_MIXER_ADDR: u16 = 0x04;
const OFF_MIXER_DATA: u16 = 0x05;
const OFF_RESET: u16 = 0x06;
const OFF_READ: u16 = 0x0A;
const OFF_WRITE: u16 = 0x0C;
const OFF_READ_STATUS: u16 = 0x0E;
const OFF_ACK_16: u16 = 0x0F;

// DSP commands
const CMD_SET_OUTPUT_RATE: u8 = 0x41;
const CMD_SPEAKER_ON: u8 = 0xD1;
const CMD_DSP_VERSION: u8 = 0xE1;
const CMD_DMA_16_OUT: u8 = 0xB0;
const CMD_DMA_8_OUT: u8 = 0xC0;

// 8237 DMA controller ports (Channel 1: 8-bit, Channel 5: 16-bit)
const DMA1_MASK: u16 = 0x0A;
const DMA1_MODE: u16 = 0x0B;
const DMA1_FF: u16 = 0x0C;
const DMA1_CH1_ADDR: u16 = 0x02;
const DMA1_CH1_COUNT: u16 = 0x03;
const DMA1_CH1_PAGE: u16 = 0x83;

const DMA2_MASK: u16 = 0xD4;
const DMA2_MODE: u16 = 0xD6;
const DMA2_FF: u16 = 0xD8;
const DMA2_CH5_ADDR: u16 = 0xC4;
const DMA2_CH5_COUNT: u16 = 0xC6;
const DMA2_CH5_PAGE: u16 = 0x8B;

#[derive(Clone, Copy)]
pub struct Sb16Info {
    pub active: bool,
    pub base_port: u16,
    pub dsp_major: u8,
    pub dsp_minor: u8,
    pub irq: u8,
    pub dma8: u8,
    pub dma16: u8,
    pub dma_buf_phys: usize,
    pub irq_count: u32,
}

struct Sb16State {
    active: bool,
    base: u16,
    dsp_major: u8,
    dsp_minor: u8,
    irq: u8,
    dma8: u8,
    dma16: u8,
    dma_buf_phys: usize,
}

impl Sb16State {
    const fn new() -> Self {
        Self {
            active: false,
            base: 0,
            dsp_major: 0,
            dsp_minor: 0,
            irq: 5,
            dma8: 1,
            dma16: 5,
            dma_buf_phys: 0,
        }
    }
}

struct SafeSb16(UnsafeCell<Sb16State>);
unsafe impl Sync for SafeSb16 {}

static STATE: SafeSb16 = SafeSb16(UnsafeCell::new(Sb16State::new()));
static IRQ_COUNT: AtomicU32 = AtomicU32::new(0);

extern "C" fn sb16_irq_handler(_regs: &mut Registers) {
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return;
        }
        // Read mixer IRQ status (reg 0x82) to determine 8-bit vs 16-bit ack.
        let status = mixer_read(st.base, 0x82);
        if (status & 0x01) != 0 {
            let _ = inb(st.base + OFF_READ_STATUS);
        }
        if (status & 0x02) != 0 {
            let _ = inb(st.base + OFF_ACK_16);
        }
        // Always ensure both latches are cleared if status was zero.
        if (status & 0x03) == 0 {
            let _ = inb(st.base + OFF_READ_STATUS);
            let _ = inb(st.base + OFF_ACK_16);
        }
    }
    IRQ_COUNT.fetch_add(1, Ordering::Relaxed);
}

unsafe fn mixer_write(base: u16, reg: u8, val: u8) {
    outb(base + OFF_MIXER_ADDR, reg);
    outb(base + OFF_MIXER_DATA, val);
}

unsafe fn mixer_read(base: u16, reg: u8) -> u8 {
    outb(base + OFF_MIXER_ADDR, reg);
    inb(base + OFF_MIXER_DATA)
}

unsafe fn dsp_write(base: u16, val: u8) -> bool {
    for _ in 0..100_000 {
        if (inb(base + OFF_WRITE) & 0x80) == 0 {
            outb(base + OFF_WRITE, val);
            return true;
        }
        spin_delay(4);
    }
    false
}

unsafe fn dsp_read(base: u16) -> Option<u8> {
    for _ in 0..100_000 {
        if (inb(base + OFF_READ_STATUS) & 0x80) != 0 {
            return Some(inb(base + OFF_READ));
        }
        spin_delay(4);
    }
    None
}

unsafe fn dsp_reset(base: u16) -> bool {
    outb(base + OFF_RESET, 1);
    spin_delay(2000);
    outb(base + OFF_RESET, 0);
    for _ in 0..100 {
        if let Some(b) = dsp_read(base) {
            if b == 0xAA {
                return true;
            }
        }
    }
    false
}

unsafe fn detect_irq(base: u16) -> u8 {
    let val = mixer_read(base, 0x80);
    if (val & 0x08) != 0 {
        10
    } else if (val & 0x04) != 0 {
        7
    } else if (val & 0x02) != 0 {
        5
    } else if (val & 0x01) != 0 {
        2
    } else {
        5
    }
}

pub fn init() -> bool {
    let mut found_base = None;
    for &base in SB16_BASES.iter() {
        if unsafe { dsp_reset(base) } {
            found_base = Some(base);
            break;
        }
    }
    let Some(base) = found_base else {
        return false;
    };

    let (major, minor) = unsafe {
        if !dsp_write(base, CMD_DSP_VERSION) {
            return false;
        }
        let maj = match dsp_read(base) {
            Some(v) => v,
            None => return false,
        };
        let min = match dsp_read(base) {
            Some(v) => v,
            None => return false,
        };
        (maj, min)
    };

    if major < 4 {
        crate::logln!("[SB16] DSP at 0x{:03X} reports v{}.{} (< 4.0, not SB16).", base, major, minor);
        return false;
    }

    // Allocate 32 KiB buffer aligned to 64 KiB (16 frames) strictly below 16 MiB.
    let Some(dma_buf) = pmm::alloc_frames_aligned_below(DMA_BUF_FRAMES, 16, ISA_DMA_LIMIT) else {
        crate::logln!("[SB16] Failed to allocate <16MiB 64KiB-aligned ISA DMA buffer.");
        return false;
    };

    unsafe {
        core::ptr::write_bytes(dma_buf as *mut u8, 0, DMA_BUF_BYTES);

        // Configure master & voice volume to comfortable high level.
        mixer_write(base, 0x30, 0xE8); // Master Left
        mixer_write(base, 0x31, 0xE8); // Master Right
        mixer_write(base, 0x32, 0xE8); // Voice Left
        mixer_write(base, 0x33, 0xE8); // Voice Right

        let irq = detect_irq(base);
        let st = &mut *STATE.0.get();
        st.active = true;
        st.base = base;
        st.dsp_major = major;
        st.dsp_minor = minor;
        st.irq = irq;
        st.dma8 = 1;
        st.dma16 = 5;
        st.dma_buf_phys = dma_buf;

        if irq < 16 {
            isr_register_handler(32 + irq, sb16_irq_handler);
        }

        let _ = dsp_write(base, CMD_SPEAKER_ON);

        crate::logln!(
            "[SB16] Detected DSP v{}.{} at 0x{:03X} IRQ={} DMA8={} DMA16={} buf=0x{:08X}",
            major,
            minor,
            base,
            irq,
            st.dma8,
            st.dma16,
            dma_buf
        );
    }

    true
}

pub fn is_active() -> bool {
    unsafe { (*STATE.0.get()).active }
}

pub fn info() -> Option<Sb16Info> {
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return None;
        }
        Some(Sb16Info {
            active: st.active,
            base_port: st.base,
            dsp_major: st.dsp_major,
            dsp_minor: st.dsp_minor,
            irq: st.irq,
            dma8: st.dma8,
            dma16: st.dma16,
            dma_buf_phys: st.dma_buf_phys,
            irq_count: IRQ_COUNT.load(Ordering::Relaxed),
        })
    }
}

#[inline]
fn interrupts_enabled() -> bool {
    let eflags: u32;
    unsafe {
        core::arch::asm!(
            "pushfd",
            "pop {0}",
            out(reg) eflags,
            options(nomem, preserves_flags)
        );
    }
    (eflags & (1 << 9)) != 0
}

fn wait_for_irq_or_ms(base: u16, prev_irqs: u32, max_ms: u32) {
    if interrupts_enabled() {
        let start = unsafe { timer_get_uptime_ms() };
        loop {
            if IRQ_COUNT.load(Ordering::Relaxed) != prev_irqs {
                return;
            }
            let now = unsafe { timer_get_uptime_ms() };
            if now.wrapping_sub(start) >= max_ms {
                return;
            }
            spin_delay(64);
        }
    } else {
        // Inside an interrupt gate (e.g. int 0x80 SYS_KERNEL_EXEC) IF=0, so
        // PIT timer and IRQ5 handlers cannot run. Poll the SB16 mixer IRQ
        // status latch (0x82) directly with a bounded spin timeout.
        let max_iters = max_ms.saturating_mul(2_000).max(10_000);
        for _ in 0..max_iters {
            unsafe {
                let status = mixer_read(base, 0x82);
                if (status & 0x03) != 0 {
                    if (status & 0x01) != 0 {
                        let _ = inb(base + OFF_READ_STATUS);
                    }
                    if (status & 0x02) != 0 {
                        let _ = inb(base + OFF_ACK_16);
                    }
                    IRQ_COUNT.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
            spin_delay(16);
        }
    }
}

/// Play 8-bit unsigned mono PCM samples using ISA DMA Channel 1.
pub fn play_pcm8(sample_rate: u16, samples: &[u8]) -> Result<(), &'static str> {
    if samples.is_empty() {
        return Ok(());
    }
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return Err("SB16 not detected");
        }
        let len = samples.len().min(DMA_BUF_BYTES);
        let buf = st.dma_buf_phys;
        core::ptr::copy_nonoverlapping(samples.as_ptr(), buf as *mut u8, len);

        let page = ((buf >> 16) & 0xFF) as u8;
        let offset = (buf & 0xFFFF) as u16;
        let count = (len - 1) as u16;
        let prev_irqs = IRQ_COUNT.load(Ordering::Relaxed);

        // Program 8237 DMA Channel 1 (single-cycle, increment, read/mem->dev).
        outb(DMA1_MASK, 0x04 | 1);
        outb(DMA1_FF, 0x00);
        outb(DMA1_MODE, 0x48 | 1);
        outb(DMA1_CH1_PAGE, page);
        outb(DMA1_CH1_ADDR, (offset & 0xFF) as u8);
        outb(DMA1_CH1_ADDR, (offset >> 8) as u8);
        outb(DMA1_CH1_COUNT, (count & 0xFF) as u8);
        outb(DMA1_CH1_COUNT, (count >> 8) as u8);
        outb(DMA1_MASK, 1);

        // Configure SB16 output rate and start 8-bit unsigned mono playback.
        dsp_write(st.base, CMD_SET_OUTPUT_RATE);
        dsp_write(st.base, (sample_rate >> 8) as u8);
        dsp_write(st.base, (sample_rate & 0xFF) as u8);

        dsp_write(st.base, CMD_DMA_8_OUT);
        dsp_write(st.base, 0x00); // Unsigned mono
        dsp_write(st.base, (count & 0xFF) as u8);
        dsp_write(st.base, (count >> 8) as u8);

        let dur_ms = ((len as u32) * 1000) / (sample_rate as u32).max(1) + 50;
        wait_for_irq_or_ms(st.base, prev_irqs, dur_ms);
        Ok(())
    }
}

/// Play 16-bit signed little-endian mono PCM samples using ISA DMA Channel 5.
pub fn play_pcm16(sample_rate: u16, samples: &[i16]) -> Result<(), &'static str> {
    if samples.is_empty() {
        return Ok(());
    }
    unsafe {
        let st = &*STATE.0.get();
        if !st.active {
            return Err("SB16 not detected");
        }
        let max_samples = DMA_BUF_BYTES / 2;
        let sample_count = samples.len().min(max_samples);
        let buf = st.dma_buf_phys;
        core::ptr::copy_nonoverlapping(
            samples.as_ptr() as *const u8,
            buf as *mut u8,
            sample_count * 2,
        );

        let page = ((buf >> 16) & 0xFF) as u8;
        // 16-bit ISA DMA uses word offsets (bits 1..16 of physical address).
        let word_offset = ((buf >> 1) & 0xFFFF) as u16;
        let word_count = (sample_count - 1) as u16;
        let prev_irqs = IRQ_COUNT.load(Ordering::Relaxed);

        outb(DMA2_MASK, 0x04 | 1); // Channel 5 = slave channel 1
        outb(DMA2_FF, 0x00);
        outb(DMA2_MODE, 0x48 | 1); // Single-cycle, increment, read/mem->dev
        outb(DMA2_CH5_PAGE, page);
        outb(DMA2_CH5_ADDR, (word_offset & 0xFF) as u8);
        outb(DMA2_CH5_ADDR, (word_offset >> 8) as u8);
        outb(DMA2_CH5_COUNT, (word_count & 0xFF) as u8);
        outb(DMA2_CH5_COUNT, (word_count >> 8) as u8);
        outb(DMA2_MASK, 1);

        dsp_write(st.base, CMD_SET_OUTPUT_RATE);
        dsp_write(st.base, (sample_rate >> 8) as u8);
        dsp_write(st.base, (sample_rate & 0xFF) as u8);

        dsp_write(st.base, CMD_DMA_16_OUT);
        dsp_write(st.base, 0x10); // Signed mono
        dsp_write(st.base, (word_count & 0xFF) as u8);
        dsp_write(st.base, (word_count >> 8) as u8);

        let dur_ms = ((sample_count as u32) * 1000) / (sample_rate as u32).max(1) + 50;
        wait_for_irq_or_ms(st.base, prev_irqs, dur_ms);
        Ok(())
    }
}

/// Generate and play a smooth triangle-wave tone via 16-bit DMA Channel 5.
pub fn play_tone(freq_hz: u32, duration_ms: u32) -> Result<(), &'static str> {
    if !is_active() {
        return Err("SB16 not detected");
    }
    const RATE: u32 = 22050;
    let max_samples = DMA_BUF_BYTES / 2;
    let total = (((RATE as u64) * (duration_ms.min(700) as u64)) / 1000) as usize;
    let count = total.clamp(64, max_samples);
    let freq = freq_hz.clamp(60, 4000);

    let mut samples = alloc::vec![0i16; count];
    let period = (RATE / freq).max(2) as usize;
    let half = period / 2;
    for (i, sample) in samples.iter_mut().enumerate() {
        let phase = i % period;
        let tri = if phase < half {
            ((phase as i32 * 2 * 12000) / half as i32) - 12000
        } else {
            (((period - phase) as i32 * 2 * 12000) / (period - half).max(1) as i32) - 12000
        };
        // Short fade-out at the end to avoid clicks.
        let fade = if count - i < 128 {
            (count - i) as i32
        } else {
            128
        };
        *sample = ((tri * fade) / 128) as i16;
    }

    play_pcm16(RATE as u16, &samples)
}

/// Play a short 4-note startup chime (C5-E5-G5-C6).
pub fn play_demo() -> Result<(), &'static str> {
    for &(freq, ms) in &[(523u32, 110u32), (659, 110), (784, 110), (1047, 220)] {
        play_tone(freq, ms)?;
    }
    Ok(())
}
