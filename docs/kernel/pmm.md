# Physical Memory Manager (PMM)

The Physical Memory Manager (`rust/src/pmm.rs`) allocates 4 KB physical frames using a bitmap and tracks per-frame reference counts for copy-on-write shared pages.

## Core Specifications

- Frame size: 4,096 bytes.
- Maximum managed physical memory: 128 MB (`32,768` frames).
- Bitmap: `1,024` `u32` words (4 KB), one bit per frame: `1` = used/reserved, `0` = free.
- Reference table: `REFS: [u16; 32,768]`, one reference count per frame (used for COW sharing).

## Data Structures

```rust
static mut BITMAP: [u32; BITMAP_ENTRIES] = [0xFFFFFFFF; BITMAP_ENTRIES];
static mut REFS: [u16; TOTAL_PAGES] = [0; TOTAL_PAGES];
static mut TOTAL_FRAMES: usize = 0;
static mut USED_FRAMES: usize = 0;
```

## Initialization (`pmm::init`)

1. Zero all `REFS` entries and initialize the bitmap to all-used.
2. Compute `TOTAL_FRAMES = min(mem_size / 4096, 32768)`.
3. Free frames from `ceil(kernel_end)` to `TOTAL_FRAMES`, setting their refcount to 0.
4. Mark kernel frames (`kernel_start..kernel_end`) used with refcount 1.
5. Reserve the first 1 MB (frames `0..255`).
6. `nyxara_rust_main` also reserves `0x00100000..0x00140000` for page tables and the boot stack via `reserve_frame()`.

## Allocation & Reference Counting

- `alloc_frame()` scans the bitmap for the first zero bit within `TOTAL_FRAMES`, marks it used, sets `REFS[frame] = 1`, increments `USED_FRAMES`, and returns the physical address. Returns `None` when out of memory.
- `alloc_frames(count)` scans for `count` adjacent free frames (used for per-task kernel stacks and DMA buffers), marks the run used, sets each refcount to 1, and returns the base physical address.
- `alloc_frames_aligned_below(count, align_frames, max_addr)` allocates `count` contiguous 4 KB frames aligned to `align_frames` frames and strictly below `max_addr`. Used by the SB16 driver (`drivers/sb16.rs`) to reserve a 32 KiB buffer aligned to 64 KiB below the 16 MiB ISA DMA limit.
- `retain_frame(addr)` increments `REFS[frame]` for an already allocated frame (saturating); used when COW fork shares a page.
- `free_frame(addr)` drops one reference: if `REFS[frame] > 1` it only decrements; on the last reference it clears the bitmap bit, zeroes the refcount, and decrements `USED_FRAMES`.
- `free_frame_raw(addr)` is the internal bitmap-only release used during initialization.
- `reserve_frame(addr)` marks a frame used without freeing it later; `set_frame_raw` ensures a nonzero refcount.

## Query APIs

- `total_memory()` — `TOTAL_FRAMES * 4096`.
- `used_memory()` / `free_memory()` — used/free bytes based on `USED_FRAMES`.
- `frame_refcount(addr)` — current reference count for diagnostics.
- Used by the shell `free`/`meminfo` commands and `vmm::clone_directory_cow`/`cow_break_page_in`.
