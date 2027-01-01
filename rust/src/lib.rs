#![no_std]
#![no_main]

extern crate alloc;

pub mod canvas;
pub mod canvas_core;
pub mod commands;
pub mod config;
pub mod cpu;
pub mod disk;
#[path = "../../drivers/mod.rs"]
pub mod drivers;
pub mod editor;
pub mod elf;
pub mod fd;
pub mod font;
pub mod framebuffer;
pub mod heap;
pub mod identity;
pub mod initrd;
pub mod line_editor;
pub mod mouse;
pub mod net;
#[path = "../../fs/nyxfs/mod.rs"]
pub mod nyxfs;
pub mod pmm;
pub mod process;
pub mod serial;
pub mod shell;
pub mod shell_lang;
pub mod syscall;
pub mod uapi;
pub mod vfs;
pub mod vga;
pub mod vmm;

use core::panic::PanicInfo;
use vga::Color;

extern "C" {
    static kernel_start: u8;
    static kernel_end: u8;
}

#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[no_mangle]
pub extern "C" fn _Unwind_Resume() -> ! {
    loop {
        unsafe {
            core::arch::asm!("cli; hlt");
        }
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    vga::set_color(Color::White, Color::Red);
    println!("\n[KERNEL PANIC]");
    if let Some(location) = info.location() {
        println!("Location: {}:{}", location.file(), location.line());
    }
    println!("Message: {}", info.message());
    println!("System halted. Please reboot.");

    logln!("[Nyxara Kernel Is Panic] {}", info.message());

    loop {
        unsafe {
            core::arch::asm!("cli; hlt");
        }
    }
}

#[no_mangle]
pub extern "C" fn nyxara_rust_main() -> ! {
    vga::clear_screen();

    let k_start = unsafe { &kernel_start as *const u8 as usize };
    let k_end = unsafe { &kernel_end as *const u8 as usize };

    pmm::init(config::PMM_TOTAL_BYTES, k_start, k_end);

    // Reserve extended memory for VMM Page Tables & Kernel Stack (0x00100000..0x00140000)
    for page in (config::RESERVED_LOW_MEM_START / pmm::PAGE_SIZE)
        ..(config::RESERVED_LOW_MEM_END / pmm::PAGE_SIZE)
    {
        pmm::reserve_frame(page * pmm::PAGE_SIZE);
    }

    // Heap must start ABOVE all reserved low memory regions:
    // - VMM Page Tables: 0x100000..0x120000
    // - Kernel Stack:    0x130000..0x140000
    // Kernel ELF itself starts at 0x200000 (linker.ld), so heap_start resolves
    // to the first 4 KB-aligned address immediately after kernel_end.
    let heap_start = config::HEAP_BASE.max((k_end + 4095) & !4095);
    let heap_size = config::HEAP_SIZE_BYTES;
    let heap_end = heap_start + heap_size;

    let heap_start_page = heap_start / pmm::PAGE_SIZE;
    let heap_end_page = heap_end / pmm::PAGE_SIZE;
    for page in heap_start_page..heap_end_page {
        pmm::reserve_frame(page * pmm::PAGE_SIZE);
    }

    heap::init(heap_start, heap_size);

    vmm::init();
    framebuffer::init();
    if framebuffer::is_active() {
        mouse::set_bounds(framebuffer::width(), framebuffer::height());
    } else {
        mouse::set_bounds(config::FB_FALLBACK_COLS, config::FB_FALLBACK_ROWS);
    }
    // Clear screen again after VMM+FB init to erase any VBE boot artifacts / rainbow glitches
    vga::clear_screen();
    logln!("[Rust] Initializing syscall layer...");
    syscall::init();
    logln!("[Rust] Initializing Rust hardware drivers (PCI, E1000, AHCI, SB16)...");
    drivers::init();
    logln!("[Rust] Detecting ATA storage...");
    disk::init();
    if disk::is_available() {
        logln!("[Rust] Mounting NyxFS persistent filesystem...");
        nyxfs::init(config::DEFAULT_DISK_OFFSET);
    }
    logln!("[Rust] Initializing VFS...");
    vfs::init();
    logln!("[Rust] Registering embedded userland programs...");
    initrd::init();
    logln!("[Rust] Initializing network stack...");
    net::init();
    logln!("[Rust] Core subsystems initialized.");

    print_colored!(
        Color::LightCyan,
        Color::Black,
        r#"
    _   _                            ____   _____
   | \ | |                          / __ \ / ____|
   |  \| |_   ___  ____ _ _ __ __ _| |  | | (___
   | . ` | | | \ \/ / _` | '__/ _` | |  | |\___ \
   | |\  | |_| |>  < (_| | | | (_| | |__| |____) |
   |_| \_|\__, /_/\_\__,_|_|  \__,_|\____/|_____/
           __/ |
          |___/
    "#
    );

    print_colored!(
        Color::Yellow,
        Color::Black,
        " {} {} \"{}\" - {}\n",
        identity::OS_NAME,
        identity::OS_RELEASE,
        identity::OS_CODENAME,
        identity::OS_TAGLINE
    );
    println!(" -------------------------------------------------------------");
    print_colored!(
        Color::LightGray,
        Color::Black,
        " * Low-Level HAL & Drivers : C / Assembly (NASM)\n"
    );
    print_colored!(
        Color::LightGray,
        Color::Black,
        " * Kernel Core & Shell     : Rust (no_std, alloc, 16 KB stacks)\n"
    );
    print_colored!(
        Color::LightGray,
        Color::Black,
        " * Ecosystem               : NyxFS + {} + NyxC (/bin)\n",
        identity::OS_SHELL
    );
    println!(" -------------------------------------------------------------\n");

    print_colored!(Color::LightGreen, Color::Black, "[OK] ");
    println!("Physical memory (PMM) and kernel heap initialized.");
    print_colored!(Color::LightGreen, Color::Black, "[OK] ");
    println!("VMM paging, null guard page, and user-pointer validation active.");
    print_colored!(Color::LightGreen, Color::Black, "[OK] ");
    println!("Unix syscalls (int 0x80), NyxFS/VFS, and Ring 3 scheduler ready.");
    print_colored!(Color::LightGreen, Color::Black, "[OK] ");
    println!("Hardware drivers & RTL8139 network stack initialized.\n");

    if canvas::is_rich_enabled() {
        let quick = |badge: &str, badge_bg: u32, label: &str, cmd: &str| canvas::ChipSpec {
            badge: alloc::string::String::from(badge),
            badge_bg,
            badge_fg: framebuffer::palette::BASE,
            label: alloc::string::String::from(label),
            meta: None,
            bg: framebuffer::palette::SURFACE0,
            border: framebuffer::palette::SURFACE1,
            hover_border: badge_bg,
            text_fg: framebuffer::palette::TEXT,
            left_action: canvas_core::WidgetAction::RunCommand(alloc::string::String::from(cmd)),
            right_action: None,
        };
        let chips = [
            quick("INFO", framebuffer::palette::MAUVE, "lalaufetch", "lalaufetch"),
            quick("SYS", framebuffer::palette::SKY, "sysinfo", "sysinfo"),
            quick("MEM", framebuffer::palette::GREEN, "free", "free"),
            quick("PROC", framebuffer::palette::YELLOW, "ps", "ps"),
            quick("UI", framebuffer::palette::PINK, "canvas", "canvas demo"),
            quick("APP", framebuffer::palette::PEACH, "paint", "paint"),
            quick("?", framebuffer::palette::LAVENDER, "help", "help"),
        ];
        canvas::emit_chips(&chips);
        println!();
    } else {
        print_colored!(Color::LightCyan, Color::Black, "[INFO] ");
        println!("Try: 'lalaufetch', 'sysinfo', 'free', 'ps', or 'help'.\n");
    }

    logln!("[Nyxara Kernel] Rust core initialized.");
    crate::serial::log_mem(pmm::total_memory() / 1024, pmm::free_memory() / 1024);

    let test_msg = "POSIX syscall test verified at boot.\n";
    // Run automated self-test of Virtual Memory Manager (Identity & Demand Paging)
    vmm::test_vmm();

    process::init();

    unsafe {
        core::arch::asm!(
            "int 0x80",
            in("eax") 4u32, // SYS_WRITE
            in("ebx") 1u32, // fd 1
            in("ecx") test_msg.as_ptr() as u32,
            in("edx") test_msg.len() as u32,
        );
    }

    commands::init_shell();
    if let Some(nsh_image) = vfs::read_file("/bin/nsh") {
        let argv = [alloc::string::String::from("/bin/nsh")];
        let envp = [
            alloc::string::String::from("PATH=/bin"),
            alloc::string::String::from("HOME=/"),
            alloc::format!("USER={}", identity::OS_DEFAULT_USER),
            alloc::format!("HOSTNAME={}", identity::OS_DEFAULT_HOST),
            alloc::string::String::from("SHELL=/bin/nsh"),
            alloc::format!("PWD={}", vfs::current_dir()),
        ];
        loop {
            match process::spawn_elf_args(&nsh_image, "nsh", &argv, &envp) {
                Ok(pid) => {
                    logln!("[Init] Launched Ring 3 shell /bin/nsh (pid={}).", pid);
                    let code = process::wait_kernel(pid);
                    logln!("[Init] /bin/nsh (pid={}) exited with code {}. Respawning...", pid, code);
                }
                Err(err) => {
                    logln!("[Init] Failed to spawn /bin/nsh (errno {}), falling back to Ring 0 shell.", -err);
                    break;
                }
            }
        }
    }

    shell::run_shell();
}
