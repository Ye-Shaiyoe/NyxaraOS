# Alokator Heap Kernel

Heap Kernel Nyxara (`rust/src/heap.rs`) mengimplementasikan trait standar Rust `core::alloc::GlobalAlloc`. Hal ini menjembatani memori tingkat rendah dengan `extern crate alloc` tingkat tinggi, sehingga mengaktifkan koleksi dinamis seperti `Vec`, `String`, `Box`, dan makro `format!` di dalam lingkungan `#![no_std]`.

## Arsitektur

Alokator ini menggunakan intrusive first-fit free list: setiap blok tetap berada di dalam list selama masa hidupnya dan ditandai sebagai teralokasi atau bebas. Alokasi memecah blok bebas pertama yang muat; dealokasi menggabungkan blok bebas yang bersebelahan secara alamat. `alloc`/`dealloc` berjalan dengan interupsi dinonaktifkan (`pushfd`/`cli`, flag dipulihkan saat keluar) sehingga IRQ timer atau keyboard tidak dapat masuk kembali ke alokator di tengah mutasi.

### Tata Letak Blok

```rust
struct BlockHeader {
    size: usize,             // Usable payload bytes (excluding header)
    free: u32,               // 1 = free, 0 = in-use
    next: *mut BlockHeader,  // Next block in the address-ordered list
    magic: u32,              // 0x4E595241 ("NYRA"), detects header corruption
}
```

Blok diratakan (aligned) ke batas 16 byte dan payload selalu dimulai pada `block + 16`, sehingga setiap pointer aktif memiliki alignment 16 byte dan header-nya berada tepat di `ptr - 16`. Oleh karena itu, `dealloc` menghitung alamat header secara langsung dan memvalidasi nilai magic sebelum membebaskannya; pointer yang header-nya telah tertimpa akan dicatat di log dan dibiarkan leak alih-alih ditebak kembali ke dalam pool. Layout dengan alignment di atas 16 tidak didukung.

`alloc` yang gagal akan menelusuri list dan mencatat jumlah blok/blok bebas, byte bebas, serta blok bebas terbesar melalui serial (`[Heap] alloc(N) failed: ...`) sebelum mengembalikan null.

## Inisialisasi Heap

Saat boot di `nyxara_rust_main()`:
1. `heap_start` dihitung dari simbol linker `kernel_end`, diratakan ke batas 4 KB berikutnya.
2. Wilayah memori sebesar 4 MB dicadangkan (reserved) di PMM.
3. `heap::init(heap_start, heap_size)` menginisialisasi satu blok bebas yang mencakup wilayah tersebut.
4. Static `#[global_allocator]` berada di dalam `heap.rs` itu sendiri.

## Observabilitas

Perintah `free` melaporkan penggunaan heap kernel bersama statistik PMM:

```
Kernel Heap:
  Used  : 10 KB / 4096 KB (peak 27 KB)
```

`heap::heap_used()`, `heap::heap_peak()`, dan `heap::heap_capacity()` mengekspos penghitung (counter) tersebut.

## Integrasi dengan Koleksi Rust

Dengan mendaftarkan:
```rust
#[global_allocator]
static ALLOCATOR: heap::KernelAllocator = heap::KernelAllocator::empty();
```
Seluruh konstruksi heap standar Rust tersedia di seluruh kernel:
- `alloc::string::String` dan `alloc::string::ToString`.
- `alloc::vec::Vec`.
- `alloc::boxed::Box`.
- Pemformatan string: `alloc::format!("{}:{}", host, port)`.
