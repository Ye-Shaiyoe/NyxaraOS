pub const PAGE_SIZE: usize = 4096;
const MAX_PHYSICAL_MEM: usize = 128 * 1024 * 1024;
const TOTAL_PAGES: usize = MAX_PHYSICAL_MEM / PAGE_SIZE;
const BITMAP_ENTRIES: usize = TOTAL_PAGES / 32;

static mut BITMAP: [u32; BITMAP_ENTRIES] = [0xFFFFFFFF; BITMAP_ENTRIES];
static mut REFS: [u16; TOTAL_PAGES] = [0; TOTAL_PAGES];
static mut TOTAL_FRAMES: usize = 0;
static mut USED_FRAMES: usize = 0;

pub fn init(mem_size: usize, kernel_start: usize, kernel_end: usize) {
    let pages = mem_size / PAGE_SIZE;
    unsafe {
        for i in 0..TOTAL_PAGES {
            REFS[i] = 0;
        }
        TOTAL_FRAMES = if pages > TOTAL_PAGES {
            TOTAL_PAGES
        } else {
            pages
        };
        USED_FRAMES = TOTAL_FRAMES;

        let end_idx = (TOTAL_FRAMES + 31) / 32;
        for i in 0..end_idx {
            BITMAP[i] = 0xFFFFFFFF;
        }

        let start_page = (kernel_end + PAGE_SIZE - 1) / PAGE_SIZE;
        for page in start_page..TOTAL_FRAMES {
            free_frame_raw(page * PAGE_SIZE);
        }

        let kernel_start_page = kernel_start / PAGE_SIZE;
        let kernel_end_page = (kernel_end + PAGE_SIZE - 1) / PAGE_SIZE;
        for page in kernel_start_page..kernel_end_page {
            set_frame_raw(page * PAGE_SIZE);
        }

        for page in 0..256 {
            set_frame_raw(page * PAGE_SIZE);
        }
    }
}

unsafe fn set_frame_raw(addr: usize) {
    let frame = addr / PAGE_SIZE;
    let idx = frame / 32;
    let off = frame % 32;
    if idx < BITMAP_ENTRIES && (BITMAP[idx] & (1 << off)) == 0 {
        BITMAP[idx] |= 1 << off;
        USED_FRAMES += 1;
    }
    if frame < TOTAL_PAGES && REFS[frame] == 0 {
        REFS[frame] = 1;
    }
}

unsafe fn free_frame_raw(addr: usize) {
    let frame = addr / PAGE_SIZE;
    let idx = frame / 32;
    let off = frame % 32;
    if idx < BITMAP_ENTRIES && (BITMAP[idx] & (1 << off)) != 0 {
        BITMAP[idx] &= !(1 << off);
        USED_FRAMES -= 1;
    }
    if frame < TOTAL_PAGES {
        REFS[frame] = 0;
    }
}

pub fn alloc_frame() -> Option<usize> {
    unsafe {
        let max_idx = (TOTAL_FRAMES + 31) / 32;
        for idx in 0..max_idx {
            if BITMAP[idx] != 0xFFFFFFFF {
                for bit in 0..32 {
                    let frame = idx * 32 + bit;
                    if frame >= TOTAL_FRAMES {
                        return None;
                    }
                    if (BITMAP[idx] & (1 << bit)) == 0 {
                        BITMAP[idx] |= 1 << bit;
                        REFS[frame] = 1;
                        USED_FRAMES += 1;
                        return Some(frame * PAGE_SIZE);
                    }
                }
            }
        }
        None
    }
}

pub fn alloc_frames(count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if count == 1 {
        return alloc_frame();
    }
    alloc_frames_aligned_below(count, 1, usize::MAX)
}

/// Allocate `count` physically contiguous 4 KB frames aligned to `align_frames`
/// frames, strictly below `max_addr` (exclusive). Useful for ISA DMA (< 16 MiB)
/// and hardware buffers that must not cross 64 KiB boundaries.
pub fn alloc_frames_aligned_below(
    count: usize,
    align_frames: usize,
    max_addr: usize,
) -> Option<usize> {
    if count == 0 || align_frames == 0 {
        return None;
    }
    unsafe {
        let max_frame = (max_addr / PAGE_SIZE).min(TOTAL_FRAMES);
        let mut frame = 0usize;
        while frame + count <= max_frame {
            if frame % align_frames != 0 {
                frame += align_frames - (frame % align_frames);
                continue;
            }
            let mut ok = true;
            for offset in 0..count {
                let f = frame + offset;
                let idx = f / 32;
                let bit = f % 32;
                if (BITMAP[idx] & (1 << bit)) != 0 {
                    ok = false;
                    frame = f + 1;
                    break;
                }
            }
            if ok {
                for f in frame..(frame + count) {
                    let fi = f / 32;
                    let fb = f % 32;
                    BITMAP[fi] |= 1 << fb;
                    REFS[f] = 1;
                }
                USED_FRAMES += count;
                return Some(frame * PAGE_SIZE);
            }
        }
        None
    }
}

pub fn reserve_frame(addr: usize) {
    unsafe {
        set_frame_raw(addr);
    }
}

/// Increment the reference count of an already allocated frame (copy-on-write sharing).
pub fn retain_frame(addr: usize) {
    unsafe {
        let frame = addr / PAGE_SIZE;
        if frame < TOTAL_FRAMES && REFS[frame] > 0 {
            REFS[frame] = REFS[frame].saturating_add(1);
        }
    }
}

/// Drop one reference to a frame. The frame returns to the bitmap only when
/// the last reference is released.
pub fn free_frame(addr: usize) {
    unsafe {
        let frame = addr / PAGE_SIZE;
        if frame >= TOTAL_FRAMES {
            return;
        }
        if REFS[frame] > 1 {
            REFS[frame] -= 1;
            return;
        }
        free_frame_raw(addr);
    }
}

pub fn frame_refcount(addr: usize) -> u16 {
    unsafe {
        let frame = addr / PAGE_SIZE;
        if frame < TOTAL_FRAMES {
            REFS[frame]
        } else {
            0
        }
    }
}

pub fn total_memory() -> usize {
    unsafe { TOTAL_FRAMES * PAGE_SIZE }
}

pub fn used_memory() -> usize {
    unsafe { USED_FRAMES * PAGE_SIZE }
}

pub fn free_memory() -> usize {
    unsafe { (TOTAL_FRAMES.saturating_sub(USED_FRAMES)) * PAGE_SIZE }
}
