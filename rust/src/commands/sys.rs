use crate::vga::Color;
use crate::{logln, print, print_colored, println};
use alloc::format;
use alloc::string::String;

extern "C" {
    fn timer_get_ticks() -> u32;
    fn timer_get_uptime_seconds() -> u32;
    fn timer_get_uptime_ms() -> u32;
    fn outb(port: u16, val: u8);
    fn rtc_get_datetime(t: *mut RtcTime);
}

#[repr(C)]
pub struct RtcTime {
    pub second: u8,
    pub minute: u8,
    pub hour: u8,
    pub day: u8,
    pub month: u8,
    pub _pad: u8,
    pub year: u16,
}

pub fn read_rtc() -> RtcTime {
    let mut t = RtcTime {
        second: 0,
        minute: 0,
        hour: 0,
        day: 0,
        month: 0,
        _pad: 0,
        year: 0,
    };
    unsafe {
        rtc_get_datetime(&mut t as *mut RtcTime);
    }
    t
}

pub fn print_padded2(val: u32, pad: bool) {
    if pad && val < 10 {
        print!("0{}", val);
    } else {
        print!("{}", val);
    }
}

pub fn resolve_binary(name: &str) -> Option<(alloc::string::String, alloc::vec::Vec<u8>)> {
    let cwd = crate::process::current_cwd();
    if name.contains('/') {
        let path = crate::vfs::resolve_path(&cwd, name)?;
        let data = crate::vfs::read_file(&path)?;
        return Some((path, data));
    }

    let path_env = crate::commands::get_env("PATH").unwrap_or("/bin");
    for dir in path_env.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = if dir == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", dir.trim_end_matches('/'), name)
        };
        let Some(path) = crate::vfs::resolve_path(&cwd, &candidate) else {
            continue;
        };
        if let Some(data) = crate::vfs::read_file(&path) {
            return Some((path, data));
        }
    }
    None
}

pub fn run_elf_binary_args(argv: &[String], envp: &[String], verbose: bool) -> i32 {
    let Some(name) = argv.first() else {
        return 1;
    };
    let Some((path, image)) = resolve_binary(name) else {
        if verbose {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("'{}' not found in PATH.", name);
        }
        return 127;
    };

    match crate::process::spawn_elf_args(&image, name, argv, envp) {
        Ok(pid) => {
            if verbose {
                println!(
                    "Started '{}' ({}, pid {}), waiting for exit...",
                    name, path, pid
                );
            }
            let code = crate::process::wait_kernel(pid);
            if verbose && code >= 0 {
                println!("'{}' finished with exit code {}.", name, code);
            }
            code
        }
        Err(err) => {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("failed to start '{}' (errno {}).", name, -err);
            1
        }
    }
}

pub fn run_elf_binary(name: &str, verbose: bool) -> i32 {
    let argv = [alloc::string::String::from(name)];
    run_elf_binary_args(&argv, &crate::commands::env_strings(), verbose)
}

pub fn cmd_run(args: &[String]) -> i32 {
    if args.is_empty() {
        println!("Usage: run <program> [args...]  (programs live in $PATH)");
        return 1;
    }
    let envp = crate::commands::env_strings();
    run_elf_binary_args(args, &envp, true)
}

pub fn cmd_sleep(args: &str) -> i32 {
    let ticks = match args.trim().parse::<u32>() {
        Ok(ticks) if ticks > 0 => ticks,
        _ => {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("sleep <ticks>");
            return 1;
        }
    };

    crate::process::sleep(ticks);
    0
}

pub fn cmd_syscall_test() {
    print_colored!(
        Color::LightCyan,
        Color::Black,
        "Testing Unix System Call (int 0x80)...\n"
    );

    let msg = "Hello from Unix sys_write via int 0x80!\n";
    let ret: i32;

    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("eax") 4u32 => ret,
            in("ebx") 1u32,
            in("ecx") msg.as_ptr() as u32,
            in("edx") msg.len() as u32,
        );
    }

    println!("Syscall return value (bytes written): {}", ret);

    let pid: i32;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("eax") 20u32 => pid,
            in("ebx") 0u32,
            in("ecx") 0u32,
            in("edx") 0u32,
        );
    }
    println!("Current PID from sys_getpid: {}", pid);
}

pub fn cmd_free() {
    let total = crate::pmm::total_memory() / 1024;
    let used = crate::pmm::used_memory() / 1024;
    let free = crate::pmm::free_memory() / 1024;

    if crate::canvas::is_rich_enabled() {
        let pct_pmm = if total > 0 { (used * 100) / total } else { 0 };
        crate::canvas::draw_gauge_bar(
            "Physical Memory (PMM)",
            &format!(
                "{} KB / {} KB ({}% | {} MB free)",
                used,
                total,
                pct_pmm,
                free / 1024
            ),
            used,
            total,
            None,
            crate::framebuffer::palette::SKY,
        );

        let h_used = crate::heap::heap_used();
        let h_cap = crate::heap::heap_capacity();
        let h_peak = crate::heap::heap_peak();
        crate::canvas::draw_gauge_bar(
            "Kernel Heap Allocator",
            &format!(
                "{} KB / {} KB (peak {} KB)",
                h_used / 1024,
                h_cap / 1024,
                h_peak / 1024
            ),
            h_used,
            h_cap,
            Some(h_peak),
            crate::framebuffer::palette::GREEN,
        );
    } else {
        print_colored!(Color::LightCyan, Color::Black, "Physical Memory (PMM):\n");
        println!("  Total : {} KB ({} MB)", total, total / 1024);
        println!("  Used  : {} KB ({} MB)", used, used / 1024);
        println!("  Free  : {} KB ({} MB)", free, free / 1024);

        print_colored!(Color::LightCyan, Color::Black, "Kernel Heap:\n");
        println!(
            "  Used  : {} KB / {} KB (peak {} KB)",
            crate::heap::heap_used() / 1024,
            crate::heap::heap_capacity() / 1024,
            crate::heap::heap_peak() / 1024
        );
    }

    print_colored!(Color::LightCyan, Color::Black, "Virtual Memory (VMM):\n");
    let paging_active = crate::vmm::is_paging_enabled();
    println!(
        "  Paging       : {}",
        if paging_active {
            "Active (32-bit Protected Mode, CR0.PG=1, CR0.WP=1)"
        } else {
            "Inactive"
        }
    );
    if paging_active {
        let cr3 = unsafe { crate::vmm::read_cr3() };
        println!("  CR3 (PD)     : 0x{:08X}", cr3);
        println!(
            "  Mapped Pages : {} pages ({} KB)",
            crate::vmm::total_mapped_pages(),
            crate::vmm::total_mapped_pages() * 4
        );
        println!(
            "  Demand Faults: {} auto-handled",
            crate::vmm::demand_page_fault_count()
        );
    }
    if crate::canvas::is_rich_enabled() {
        let chips = [crate::canvas::ChipSpec {
            badge: String::from("VMM"),
            badge_bg: crate::framebuffer::palette::MAUVE,
            badge_fg: crate::framebuffer::palette::BASE,
            label: String::from("Run VMM Self-Test"),
            meta: None,
            bg: crate::framebuffer::palette::SURFACE0,
            border: crate::framebuffer::palette::MAUVE,
            hover_border: crate::framebuffer::palette::YELLOW,
            text_fg: crate::framebuffer::palette::TEXT,
            left_action: crate::canvas_core::WidgetAction::RunCommand(String::from("vmm test")),
            right_action: None,
        }];
        crate::canvas::emit_chips(&chips);
    }
}

pub fn cmd_sysinfo() {
    let ticks = unsafe { timer_get_ticks() };
    let uptime_sec = unsafe { timer_get_uptime_seconds() };
    let uptime_ms = unsafe { timer_get_uptime_ms() };

    let esp_val: u32;
    unsafe {
        core::arch::asm!("mov {0:e}, esp", out(reg) esp_val);
    }

    let total_mib = crate::pmm::total_memory() / (1024 * 1024);
    let free_mib = crate::pmm::free_memory() / (1024 * 1024);
    let paging = if crate::vmm::is_paging_enabled() {
        "Active (WP=1, Null Guard)"
    } else {
        "Inactive"
    };
    let tasks = crate::process::task_snapshots().len();

    if crate::canvas::is_rich_enabled() {
        let fh = crate::font::FONT_H;
        let fw = crate::font::FONT_W;
        let palette = crate::framebuffer::palette::SURFACE0;
        let border = crate::framebuffer::palette::SURFACE1;
        let rows_needed = 6usize;
        if let Some((start_row, _)) = crate::canvas::reserve_rows(rows_needed) {
            let py = start_row * fh + 2;
            let card_w = crate::framebuffer::width().saturating_sub(32).min(640);
            let card_h = rows_needed * fh - 4;
            crate::framebuffer::draw_rounded_chip(16, py, card_w, card_h, palette, border);

            let header = format!(
                "{} {} \"{}\"  |  {} Protected Mode",
                crate::identity::OS_NAME,
                crate::identity::OS_RELEASE,
                crate::identity::OS_CODENAME,
                crate::identity::OS_ARCH
            );
            crate::framebuffer::draw_text_transparent(
                &header,
                28,
                py + 5,
                crate::framebuffer::palette::MAUVE,
            );
            crate::framebuffer::fill_rect(
                28,
                py + fh + 2,
                card_w.saturating_sub(24),
                1,
                border,
            );

            let line_y = |idx: usize| py + fh + 6 + idx * fh;
            let draw_kv = |idx: usize, key: &str, val: &str, val_color: u32| {
                let y = line_y(idx);
                crate::framebuffer::draw_text_transparent(
                    key,
                    28,
                    y,
                    crate::framebuffer::palette::SUBTEXT,
                );
                crate::framebuffer::draw_text_transparent(val, 28 + 15 * fw, y, val_color);
            };

            draw_kv(
                0,
                "Uptime / PIT",
                &format!("{}s ({} ms) | {} ticks @ 100 Hz", uptime_sec, uptime_ms, ticks),
                crate::framebuffer::palette::GREEN,
            );
            draw_kv(
                1,
                "Memory / Tasks",
                &format!("{} MB free / {} MB total | {} active tasks", free_mib, total_mib, tasks),
                crate::framebuffer::palette::SKY,
            );
            draw_kv(
                2,
                "Paging / VMM",
                paging,
                crate::framebuffer::palette::YELLOW,
            );
            draw_kv(
                3,
                "ESP / COM1",
                &format!("0x{:08X} | 0x3F8 @ 38400 baud", esp_val),
                crate::framebuffer::palette::TEXT,
            );
        }

        let quick = |badge: &str, bg: u32, label: &str, cmd: &str| crate::canvas::ChipSpec {
            badge: String::from(badge),
            badge_bg: bg,
            badge_fg: crate::framebuffer::palette::BASE,
            label: String::from(label),
            meta: None,
            bg: crate::framebuffer::palette::SURFACE0,
            border: crate::framebuffer::palette::SURFACE1,
            hover_border: bg,
            text_fg: crate::framebuffer::palette::TEXT,
            left_action: crate::canvas_core::WidgetAction::RunCommand(String::from(cmd)),
            right_action: None,
        };
        let chips = [
            quick("MEM", crate::framebuffer::palette::SKY, "free", "free"),
            quick("PROC", crate::framebuffer::palette::YELLOW, "ps", "ps"),
            quick("VMM", crate::framebuffer::palette::MAUVE, "vmm test", "vmm test"),
            quick("FETCH", crate::framebuffer::palette::PINK, "lalaufetch", "lalaufetch"),
        ];
        crate::canvas::emit_chips(&chips);
        return;
    }

    print_colored!(Color::LightCyan, Color::Black, "System Status:\n");
    println!(
        "  OS           : {} {} \"{}\"",
        crate::identity::OS_NAME,
        crate::identity::OS_RELEASE,
        crate::identity::OS_CODENAME
    );
    println!("  CPU Mode     : 32-bit Protected Mode ({})", crate::identity::OS_ARCH);
    println!("  Stack Pointer: 0x{:08X}", esp_val);
    println!("  PIT Ticks    : {} (100 Hz)", ticks);
    println!("  Uptime       : {} seconds ({} ms)", uptime_sec, uptime_ms);
    println!("  Memory       : {} MB free / {} MB total", free_mib, total_mib);
    println!("  Paging       : {}", paging);
    println!("  Tasks        : {} active", tasks);
    println!("  Interrupts   : Enabled (IDT vectors 0..47)");
    println!("  Serial COM1  : 0x3F8 @ 38400 baud");
}

pub fn cmd_uptime() {
    let sec = unsafe { timer_get_uptime_seconds() };
    let ms = unsafe { timer_get_uptime_ms() };
    let minutes = sec / 60;
    let seconds = sec % 60;
    print_colored!(Color::LightGreen, Color::Black, "Uptime: ");
    println!("{}m {}s (total {} ms)", minutes, seconds, ms);
}

pub fn cmd_panic(args: &str) {
    let msg = if args.trim().is_empty() {
        "Manual panic triggered by user from Nyxara shell!"
    } else {
        args.trim()
    };
    panic!("{}", msg);
}

pub fn cmd_reboot() {
    print_colored!(Color::Yellow, Color::Black, "Rebooting Nyxara OS...\n");
    logln!("[Nyxara Kernel] System reboot triggered.");

    unsafe {
        core::arch::asm!("cli");
        for _ in 0..1000 {
            outb(0x64, 0xFE);
        }
        let null_idt: [u16; 3] = [0, 0, 0];
        core::arch::asm!("lidt [{}]", in(reg) null_idt.as_ptr());
        core::arch::asm!("int3");
    }
}

pub fn cmd_date() {
    let t = read_rtc();
    print_colored!(Color::LightCyan, Color::Black, "Date: ");
    print_padded2(t.year as u32, false);
    print!("-");
    print_padded2(t.month as u32, true);
    print!("-");
    print_padded2(t.day as u32, true);
    println!("  (from RTC/CMOS)");
}

pub fn cmd_time() {
    let t = read_rtc();
    print_colored!(Color::LightCyan, Color::Black, "Time: ");
    print_padded2(t.hour as u32, true);
    print!(":");
    print_padded2(t.minute as u32, true);
    print!(":");
    print_padded2(t.second as u32, true);
    println!("  (from RTC/CMOS)");
}

pub fn cmd_vmm(args: &str) {
    let parts: alloc::vec::Vec<&str> = args.split_whitespace().collect();
    let subcmd = if parts.is_empty() { "info" } else { parts[0] };

    match subcmd {
        "info" | "status" => {
            print_colored!(
                Color::LightCyan,
                Color::Black,
                "Virtual Memory Manager (VMM) Status:\n"
            );
            let active = crate::vmm::is_paging_enabled();
            println!(
                "  x86 Paging      : {}",
                if active {
                    "ENABLED (32-bit Protected Mode)"
                } else {
                    "DISABLED"
                }
            );
            if active {
                let cr3 = unsafe { crate::vmm::read_cr3() };
                println!("  Page Dir (CR3)  : 0x{:08X}", cr3);
                println!("  Identity Map    : 0x00000000 - 0x03FFFFFF (64 MB)");
                println!(
                    "  Total Mapped    : {} pages ({} KB)",
                    crate::vmm::total_mapped_pages(),
                    crate::vmm::total_mapped_pages() * 4
                );
                println!(
                    "  Demand Range    : 0x{:08X} - 0x{:08X} (16 MB)",
                    crate::vmm::DEMAND_PAGING_START,
                    crate::vmm::DEMAND_PAGING_END
                );
                println!("  Demand Faults   : {} auto-allocated via ISR 14", crate::vmm::demand_page_fault_count());
                println!(
                    "  Null Guard Page : {}",
                    if crate::vmm::get_phys_addr(0x00000000).is_none() {
                        "Unmapped (0x00000000 protected)"
                    } else {
                        "Mapped (WARNING)"
                    }
                );
                println!("  Protection      : Supervisor Write-Protect (CR0.WP=1)");
            }
        }
        "test" => {
            print_colored!(Color::LightCyan, Color::Black, "[VMM Test] ");
            println!("Running automated paging, guard, and demand-paging verification suite...");
            let mut all_ok = true;

            print!("  1. Testing Identity Mapping (Kernel & VGA) ... ");
            let k_ok = crate::vmm::get_phys_addr(0x10000) == Some(0x10000);
            let vga_ok = crate::vmm::get_phys_addr(0xB8000) == Some(0xB8000);
            if k_ok && vga_ok {
                print_colored!(Color::LightGreen, Color::Black, "PASSED\n");
            } else {
                all_ok = false;
                print_colored!(Color::LightRed, Color::Black, "FAILED\n");
            }

            print!("  2. Testing Demand Paging on 0xC0002000 ... ");
            let test_addr = 0xC0002000 as *mut u32;
            let val = 0x5A5A1234;
            unsafe {
                core::ptr::write_volatile(test_addr, val);
                let read = core::ptr::read_volatile(test_addr);
                if read == val && crate::vmm::get_phys_addr(0xC0002000).is_some() {
                    print_colored!(Color::LightGreen, Color::Black, "PASSED");
                    println!(
                        " (auto-allocated frame: 0x{:08X})",
                        crate::vmm::get_phys_addr(0xC0002000).unwrap()
                    );
                } else {
                    all_ok = false;
                    print_colored!(Color::LightRed, Color::Black, "FAILED\n");
                }
            }

            print!("  3. Testing Dynamic Mapping & Unmapping ... ");
            let custom_v = 0xD0001000;
            if let Some(frame) = crate::pmm::alloc_frame() {
                let map_res = crate::vmm::map_page(custom_v, frame, crate::vmm::PAGE_WRITABLE);
                let mut data_ok = false;
                if map_res.is_ok() {
                    unsafe {
                        let ptr = custom_v as *mut u32;
                        core::ptr::write_volatile(ptr, 0xCAFEBABE);
                        data_ok = core::ptr::read_volatile(ptr) == 0xCAFEBABE;
                    }
                    let _ = crate::vmm::unmap_page(custom_v);
                }
                crate::pmm::free_frame(frame);
                if data_ok {
                    print_colored!(Color::LightGreen, Color::Black, "PASSED\n");
                } else {
                    all_ok = false;
                    print_colored!(Color::LightRed, Color::Black, "FAILED\n");
                }
            } else {
                all_ok = false;
                print_colored!(Color::LightRed, Color::Black, "OUT OF MEMORY\n");
            }

            print!("  4. Testing Null Guard Page (0x00000000) ... ");
            if crate::vmm::get_phys_addr(0x00000000).is_none() {
                print_colored!(Color::LightGreen, Color::Black, "PASSED\n");
            } else {
                all_ok = false;
                print_colored!(Color::LightRed, Color::Black, "FAILED\n");
            }

            print!("  5. Testing User Pointer Boundary Validation ... ");
            let rejects_kernel = crate::vmm::translate_user_byte(0x00200000, false).is_none()
                && !crate::vmm::validate_user_buffer(0x00200000, 16, false);
            let rejects_null = !crate::vmm::validate_user_buffer(0x00000000, 4, true);
            if rejects_kernel && rejects_null {
                print_colored!(Color::LightGreen, Color::Black, "PASSED\n");
            } else {
                all_ok = false;
                print_colored!(Color::LightRed, Color::Black, "FAILED\n");
            }

            if all_ok {
                print_colored!(Color::LightGreen, Color::Black, "\n[SUCCESS] ");
                println!("All Virtual Memory Manager tests passed!");
            } else {
                print_colored!(Color::LightRed, Color::Black, "\n[FAILED] ");
                println!("One or more Virtual Memory Manager tests failed.");
            }
        }
        "map" => {
            if parts.len() < 3 {
                print_colored!(Color::LightRed, Color::Black, "Usage: ");
                println!("vmm map <virt_hex> <phys_hex>");
                println!("  Example: vmm map D0000000 1000000");
                return;
            }
            let virt = usize::from_str_radix(parts[1].trim_start_matches("0x"), 16);
            let phys = usize::from_str_radix(parts[2].trim_start_matches("0x"), 16);
            match (virt, phys) {
                (Ok(v), Ok(p)) => match crate::vmm::map_page(v, p, crate::vmm::PAGE_WRITABLE) {
                    Ok(_) => {
                        print_colored!(Color::LightGreen, Color::Black, "[OK] ");
                        println!("Mapped virt 0x{:08X} -> phys 0x{:08X}", v, p);
                    }
                    Err(e) => {
                        print_colored!(Color::LightRed, Color::Black, "Error: ");
                        println!("{}", e);
                    }
                },
                _ => {
                    print_colored!(Color::LightRed, Color::Black, "Error: ");
                    println!("Invalid hexadecimal address.");
                }
            }
        }
        "fault" => {
            print_colored!(Color::Yellow, Color::Black, "[WARNING] ");
            println!("Triggering intentional Page Fault at unmapped address 0xDEAD0000...");
            println!("This will invoke the Page Fault Exception Handler (ISR 14).");
            unsafe {
                let ptr = 0xDEAD0000 as *const u32;
                let _ = core::ptr::read_volatile(ptr);
            }
        }
        _ => {
            print_colored!(Color::LightCyan, Color::Black, "VMM Commands:\n");
            println!("  vmm info                   - Display paging and directory information");
            println!("  vmm test                   - Run automated Demand Paging & VMM test suite");
            println!("  vmm map <virt_hex> <phys>  - Map virtual page to physical frame");
            println!("  vmm fault                  - Trigger intentional page fault exception (panic test)");
        }
    }
}
