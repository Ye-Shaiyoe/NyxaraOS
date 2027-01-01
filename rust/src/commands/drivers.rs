use crate::drivers;
use crate::vga::Color;
use crate::{print, print_colored, println};
use alloc::string::String;

pub fn cmd_lspci() -> i32 {
    let devs = drivers::pci::devices();
    print_colored!(Color::LightCyan, Color::Black, "PCI Devices ({}):\n", devs.len());
    for d in devs {
        let bar_info = if let Some(b0) = d.mem_bar(0) {
            alloc::format!("BAR0=0x{:08X}", b0)
        } else if let Some(b5) = d.mem_bar(5) {
            alloc::format!("BAR5=0x{:08X}", b5)
        } else if d.bars[0] != 0 && (d.bars[0] & 1) != 0 {
            alloc::format!("IO0=0x{:04X}", d.bars[0] & !3)
        } else {
            String::from("-")
        };
        println!(
            "  {:02X}:{:02X}.{}  {:04X}:{:04X}  {:<16} IRQ {:<3} {}",
            d.bus,
            d.slot,
            d.func,
            d.vendor_id,
            d.device_id,
            drivers::pci::class_name(d.class_code, d.subclass),
            d.irq_line,
            bar_info
        );
    }
    0
}

pub fn cmd_drivers() -> i32 {
    print_colored!(Color::LightCyan, Color::Black, "NyxaraOS Rust Driver Subsystem:\n");

    if let Some(info) = drivers::e1000::info() {
        print_colored!(Color::LightGreen, Color::Black, "  [ACTIVE] ");
        println!(
            "e1000  {:02X}:{:02X}.{} dev=0x{:04X} MMIO=0x{:08X} link={} MAC={:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            info.bus, info.slot, info.func, info.device_id, info.mmio_base,
            if info.link_up { "UP" } else { "DOWN" },
            info.mac[0], info.mac[1], info.mac[2], info.mac[3], info.mac[4], info.mac[5]
        );
    } else {
        print_colored!(Color::DarkGray, Color::Black, "  [ABSENT] ");
        println!("e1000  (add QEMU '-device e1000')");
    }

    if let Some(info) = drivers::ahci::controller_info() {
        print_colored!(Color::LightGreen, Color::Black, "  [ACTIVE] ");
        println!(
            "ahci   {:02X}:{:02X}.{} ver={}.{} ABAR=0x{:08X} drives={}",
            info.bus, info.slot, info.func, info.version >> 16, info.version & 0xFFFF,
            info.abar, info.port_count
        );
    } else {
        print_colored!(Color::DarkGray, Color::Black, "  [ABSENT] ");
        println!("ahci   (add QEMU '-device ich9-ahci,id=ahci')");
    }

    if let Some(info) = drivers::sb16::info() {
        print_colored!(Color::LightGreen, Color::Black, "  [ACTIVE] ");
        println!(
            "sb16   DSP v{}.{} port=0x{:03X} IRQ={} DMA8={} DMA16={} irqs={}",
            info.dsp_major, info.dsp_minor, info.base_port, info.irq,
            info.dma8, info.dma16, info.irq_count
        );
    } else {
        print_colored!(Color::DarkGray, Color::Black, "  [ABSENT] ");
        println!("sb16   (add QEMU '-device sb16')");
    }

    let nic = crate::net::active_driver_name();
    println!("  Active net backend: {}", nic);
    0
}

pub fn cmd_e1000() -> i32 {
    let Some(info) = drivers::e1000::info() else {
        println!("e1000: controller not detected.");
        return 1;
    };
    print_colored!(Color::LightCyan, Color::Black, "Intel E1000 Driver Status:\n");
    println!("  PCI Location : {:02X}:{:02X}.{} (8086:{:04X})", info.bus, info.slot, info.func, info.device_id);
    println!("  MMIO BAR0    : 0x{:08X}", info.mmio_base);
    println!("  IRQ Line     : {}", info.irq);
    println!("  Link Status  : {}", if info.link_up { "UP" } else { "DOWN" });
    println!(
        "  MAC Address  : {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        info.mac[0], info.mac[1], info.mac[2], info.mac[3], info.mac[4], info.mac[5]
    );
    println!("  RX Packets   : {} ({} bytes)", info.rx_pkts, info.rx_bytes);
    println!("  TX Packets   : {} ({} bytes)", info.tx_pkts, info.tx_bytes);
    0
}

pub fn cmd_ahci(argv: &[String]) -> i32 {
    let Some(ctrl) = drivers::ahci::controller_info() else {
        println!("ahci: controller not detected.");
        return 1;
    };

    if argv.first().map(|s| s.as_str()) == Some("read") {
        let drive_idx = argv.get(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let lba = argv.get(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let mut buf = [0u8; drivers::ahci::SECTOR_SIZE];
        match drivers::ahci::read_sectors(drive_idx, lba, &mut buf) {
            Ok(_) => {
                println!("AHCI drive {} LBA {} (first 64 bytes):", drive_idx, lba);
                for row in 0..4 {
                    let off = row * 16;
                    print!("  {:04X}: ", off);
                    for i in 0..16 {
                        print!("{:02X} ", buf[off + i]);
                    }
                    println!("");
                }
                return 0;
            }
            Err(e) => {
                print_colored!(Color::LightRed, Color::Black, "AHCI error: ");
                println!("{}", e);
                return 1;
            }
        }
    }

    print_colored!(Color::LightCyan, Color::Black, "SATA AHCI Controller Status:\n");
    println!("  PCI Location : {:02X}:{:02X}.{} (IRQ {})", ctrl.bus, ctrl.slot, ctrl.func, ctrl.irq);
    println!("  ABAR (BAR5)  : 0x{:08X}", ctrl.abar);
    println!("  Version      : {}.{}", ctrl.version >> 16, ctrl.version & 0xFFFF);
    println!("  CAP / PI     : 0x{:08X} / 0x{:08X}", ctrl.cap, ctrl.pi);
    println!("  SATA Drives  : {}", ctrl.port_count);
    for idx in 0..ctrl.port_count {
        if let Some(p) = drivers::ahci::port_info(idx) {
            let mib = (p.sectors * drivers::ahci::SECTOR_SIZE as u64) / (1024 * 1024);
            println!(
                "    [{}] port {} | '{}' | {} sectors ({} MiB)",
                idx, p.port, p.model_str(), p.sectors, mib
            );
        }
    }
    println!("  Usage: ahci [info | read <drive_idx> <lba>]");
    0
}

pub fn cmd_sb16(argv: &[String]) -> i32 {
    let Some(info) = drivers::sb16::info() else {
        println!("sb16: device not detected.");
        return 1;
    };

    let sub = argv.first().map(|s| s.as_str()).unwrap_or("info");
    match sub {
        "beep" => {
            let freq = argv.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(440);
            let ms = argv.get(2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(200);
            match drivers::sb16::play_tone(freq, ms) {
                Ok(()) => {
                    println!("SB16 played {} Hz for {} ms.", freq, ms);
                    0
                }
                Err(e) => {
                    print_colored!(Color::LightRed, Color::Black, "SB16 error: ");
                    println!("{}", e);
                    1
                }
            }
        }
        "demo" => match drivers::sb16::play_demo() {
            Ok(()) => {
                println!("SB16 demo chime finished.");
                0
            }
            Err(e) => {
                print_colored!(Color::LightRed, Color::Black, "SB16 error: ");
                println!("{}", e);
                1
            }
        },
        _ => {
            print_colored!(Color::LightCyan, Color::Black, "Sound Blaster 16 Status:\n");
            println!("  Base Port    : 0x{:03X}", info.base_port);
            println!("  DSP Version  : {}.{}", info.dsp_major, info.dsp_minor);
            println!("  IRQ / DMA    : IRQ {} | DMA8 Ch.{} | DMA16 Ch.{}", info.irq, info.dma8, info.dma16);
            println!("  DMA Buffer   : 0x{:08X} (< 16 MiB, 64 KiB aligned)", info.dma_buf_phys);
            println!("  IRQ Count    : {}", info.irq_count);
            println!("  Usage: sb16 [info | beep [freq_hz] [ms] | demo]");
            0
        }
    }
}
