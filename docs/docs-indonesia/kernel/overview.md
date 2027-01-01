# Ringkasan Inti Kernel

Inti Kernel Nyxara (`rust/src/`) ditulis dalam Rust freestanding (`#![no_std]`, `#![no_main]`), memanfaatkan jaminan keamanan bahasa tersebut untuk mengelola sumber daya perangkat keras, page table, system call, dan virtual filesystem tanpa runtime C atau pustaka standar di bawahnya. Penjadwal proses dan task proof-of-life Ring 3 dijelaskan di [Proses, Penjadwalan, dan Ring 3](processes.md); keduanya merupakan prototipe dan bukan isolasi proses yang sepenuhnya lengkap.

## Transisi Titik Masuk (`nyxara_rust_main`)

Eksekusi berpindah dari `kmain` C melalui trampoline assembly yang meratakan stack pointer ke batas 16 byte untuk memenuhi ABI System V i386:

```c
__asm__ volatile (
    "movl $0x00140000, %%esp\n\t"
    "andl $0xFFFFFFF0, %%esp\n\t"
    "subl $12, %%esp\n\t"
    "call nyxara_rust_main\n\t"
    : : : "memory"
);
```

Di `rust/src/lib.rs`, `nyxara_rust_main()` mengambil alih kendali:

```rust
#[no_mangle]
pub extern "C" fn nyxara_rust_main() -> ! {
    vga::clear_screen();

    // 1. Determine kernel boundaries from linker script
    let k_start = unsafe { &kernel_start as *const u8 as usize };
    let k_end = unsafe { &kernel_end as *const u8 as usize };

    // 2. Initialize Physical Frame Allocator (32 MB)
    pmm::init(32 * 1024 * 1024, k_start, k_end);

    // 3. Reserve VMM & Kernel Stack (0x100000..0x140000), then setup 6 MB Kernel Heap
    let heap_base: usize = 0x200000;
    let heap_start = heap_base.max((k_end + 4095) & !4095);
    let heap_size = 6 * 1024 * 1024;
    heap::init(heap_start, heap_size);

    // 4. Activate Virtual Memory Manager & Paging
    vmm::init();

    // 5. Setup display and input boundaries
    framebuffer::init();
    if framebuffer::is_active() {
        mouse::set_bounds(framebuffer::width(), framebuffer::height());
    } else {
        mouse::set_bounds(80, 25);
    }

    // 6. Initialize Syscalls, ATA/NyxFS, VFS, Initrd, and Networking
    syscall::init();
    disk::init();
    if disk::is_available() {
        nyxfs::init(0);
    }
    vfs::init();
    initrd::init();
    net::init();

    // 7. Automated diagnostics, scheduler setup, and interactive shell
    vmm::test_vmm();
    process::init();
    shell::run_shell();
}
```

## Panic Handler Kustom

Di lingkungan bare-metal `#![no_std]`, kesalahan runtime yang tidak dapat dipulihkan akan memanggil `#[panic_handler]` kustom:

```rust
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    vga::set_color(Color::White, Color::Red);
    println!("\n[KERNEL PANIC]");
    if let Some(location) = info.location() {
        println!("Location: {}:{}", location.file(), location.line());
    }
    println!("Message: {}", info.message());
    println!("System halted. Please reboot.");

    logln!("[Nyxara Kernel Panic] {}", info.message());

    loop {
        unsafe { core::arch::asm!("cli; hlt"); }
    }
}
```

### Fitur Panic Handler
- **Peringatan Visual**: Langsung mewarnai layar dengan teks Putih kontras tinggi di atas latar Merah.
- **Inspeksi Sumber**: Mengekstrak dan mencetak nama file sumber serta nomor baris penyebab error menggunakan `info.location()`.
- **Logging Ganda**: Mengirimkan string diagnostik panic lengkap melalui serial COM1 (`logln!`) untuk analisis post-mortem.
- **Penghentian Aman**: Menonaktifkan interupsi (`cli`) dan masuk ke loop halt CPU tak terbatas (`hlt`) untuk mencegah korupsi memori.

## Hook Runtime Freestanding

Untuk dikompilasi tanpa pustaka standar Rust:
- **Personality Routine**: `rust_eh_personality()` menyediakan stub kosong karena exception unwinding dinonaktifkan (`panic = "abort"`).
- **Unwind Resume**: `_Unwind_Resume()` menghentikan CPU jika unwinding yang tidak diharapkan terpicu.
- **Global Allocator**: `#[global_allocator]` mengikat `KernelAllocator` kustom milik kernel ke crate `alloc` standar Rust.
