# Physical Memory Manager (PMM)

Physical Memory Manager (`rust/src/pmm.rs`) mengalokasikan frame fisik 4 KB menggunakan bitmap dan melacak jumlah referensi (reference count) per frame untuk halaman bersama copy-on-write (COW).

## Spesifikasi Inti

- Ukuran frame: 4.096 byte.
- Memori fisik maksimum yang dikelola: 128 MB (`32,768` frame).
- Bitmap: `1,024` word `u32` (4 KB), satu bit per frame: `1` = terpakai/dicadangkan, `0` = bebas.
- Tabel referensi: `REFS: [u16; 32,768]`, satu jumlah referensi per frame (digunakan untuk berbagi COW).

## Struktur Data

```rust
static mut BITMAP: [u32; BITMAP_ENTRIES] = [0xFFFFFFFF; BITMAP_ENTRIES];
static mut REFS: [u16; TOTAL_PAGES] = [0; TOTAL_PAGES];
static mut TOTAL_FRAMES: usize = 0;
static mut USED_FRAMES: usize = 0;
```

## Inisialisasi (`pmm::init`)

1. Nolkan semua entri `REFS` dan inisialisasi bitmap menjadi terpakai seluruhnya.
2. Hitung `TOTAL_FRAMES = min(mem_size / 4096, 32768)`.
3. Bebaskan frame dari `ceil(kernel_end)` hingga `TOTAL_FRAMES`, dengan mengatur refcount menjadi 0.
4. Tandai frame kernel (`kernel_start..kernel_end`) sebagai terpakai dengan refcount 1.
5. Cadangkan 1 MB pertama (frame `0..255`).
6. `nyxara_rust_main` juga mencadangkan `0x00100000..0x00140000` untuk page table dan stack boot melalui `reserve_frame()`.

## Alokasi & Reference Counting

- `alloc_frame()` memindai bitmap untuk bit nol pertama dalam batas `TOTAL_FRAMES`, menandainya terpakai, mengatur `REFS[frame] = 1`, menaikkan `USED_FRAMES`, dan mengembalikan alamat fisik. Mengembalikan `None` saat memori habis.
- `alloc_frames(count)` memindai `count` frame bebas yang berurutan (digunakan untuk stack kernel per task dan buffer DMA), menandai rentang tersebut terpakai, mengatur tiap refcount ke 1, dan mengembalikan alamat fisik basis.
- `alloc_frames_aligned_below(count, align_frames, max_addr)` mengalokasikan `count` frame 4 KB yang berdampingan (contiguous), diratakan ke kelipatan `align_frames` frame, dan berada tepat di bawah `max_addr`. Digunakan oleh driver SB16 (`drivers/sb16.rs`) untuk mencadangkan buffer 32 KiB yang diratakan ke 64 KiB di bawah batas ISA DMA 16 MiB.
- `retain_frame(addr)` menaikkan `REFS[frame]` untuk frame yang sudah dialokasikan (saturating); digunakan saat fork COW berbagi halaman.
- `free_frame(addr)` menurunkan satu referensi: jika `REFS[frame] > 1`, fungsi hanya melakukan dekremen; pada referensi terakhir, fungsi membersihkan bit bitmap, menolkan refcount, dan menurunkan `USED_FRAMES`.
- `free_frame_raw(addr)` adalah pelepasan internal khusus bitmap yang digunakan saat inisialisasi.
- `reserve_frame(addr)` menandai frame sebagai terpakai tanpa membebaskannya nanti; `set_frame_raw` memastikan refcount tidak bernilai nol.

## API Kueri

- `total_memory()` — `TOTAL_FRAMES * 4096`.
- `used_memory()` / `free_memory()` — byte terpakai/bebas berdasarkan `USED_FRAMES`.
- `frame_refcount(addr)` — jumlah referensi saat ini untuk diagnostik.
- Digunakan oleh perintah shell `free`/`meminfo` dan `vmm::clone_directory_cow`/`cow_break_page_in`.
