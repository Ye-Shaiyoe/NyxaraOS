# Virtual Memory Manager (VMM) & x86 Paging

The Virtual Memory Manager (`rust/src/vmm.rs`) implements two-level x86 paging, per-process address spaces, copy-on-write fork, user memory validation, and demand paging via CPU exception 14.

## Two-Level Page Translation

```
Virtual Address (32-bit):
+--------------------+--------------------+--------------------+
| Directory (10 bit) | Table (10 bit)     | Offset (12 bit)    |
+--------------------+--------------------+--------------------+
         |                    |                    |
         v                    v                    v
  [Page Directory] ---> [Page Table] -------> [Physical Frame]
  (CR3)
```

Core paging structures reside above 1 MB:
- `0x00100000` (`PAGE_DIR_PHYS`): kernel page directory (4 KB).
- `0x00101000` (`LFB_TABLE_PHYS`): linear framebuffer page table.
- `0x00110000` (`IDENT_TABLES_PHYS`): 16 identity page tables (64 MB).

## Kernel Identity Map & Demand Paging

- `0x00000000..0x03FFFFFF` is identity-mapped supervisor-only (`PAGE_PRESENT | PAGE_WRITABLE`, no `PAGE_USER`) with page 0 left unmapped as a null guard.
- The VBE linear framebuffer is mapped uncached at its 4 MB slot.
- `0xC0000000..0xC1000000` is a supervisor demand-paging zone: non-present faults allocate and zero a frame and map it writable.
- `CR0` enables paging and write-protect (`PG | WP`), so supervisor writes to read-only mappings fault (important for COW).

## Per-Process Address Spaces

PD entries `16..768` (`0x04000000..0xC0000000`) are user space; kernel entries are shared across directories. APIs:

- `map_page_in(pd, virt, phys, flags)` / `get_phys_addr_in(pd, virt)` — map/translate an arbitrary directory; TLB invalidation is skipped for inactive directories.
- `clone_kernel_directory()` — allocate a directory containing only kernel mappings.
- `clone_directory_cow(src_pd)` — fork clone: allocates new page directories/tables for user ranges, shares kernel entries, and shares user data frames.
- `free_user_space(pd)` — releases user page tables and drops a PMM reference for every mapped user frame; caller frees the directory frame.
- `switch_directory(pd)` — reloads CR3 when the active directory changes.

### Copy-on-Write Fork

`PAGE_COW` is software PTE bit 9 (`1 << 9`). During `clone_directory_cow()`:

1. Each present user page frame is retained (`pmm::retain_frame`, incrementing its reference count).
2. Writably mapped user PTEs are made read-only (`PAGE_WRITABLE` cleared) and marked `PAGE_COW` in both the source and cloned page tables; new page tables are private per directory.
3. CR3 is reloaded so stale writable TLB entries for the parent are flushed.

When a Ring 3 write faults on a present, writable-attempt, user page, `page_fault_handler` calls `cow_break_page_in()`: it allocates a new frame, copies the old page, installs a writable PTE without `PAGE_COW`, drops the old frame reference (`pmm::free_frame`), invalidates the TLB entry, and retries. Kernel writes through `translate_user_byte_in(pd, addr, true)` / `translate_user_byte(addr, true)` also detect COW mappings and break them proactively so supervisor writes never trigger a user COW fault.

### User Pointer Translation and Validation

- `translate_user_byte_in(pd, virt, writable)` enforces `USER_SPACE_START..USER_SPACE_END`, both PDE and PTE carry `PAGE_PRESENT | PAGE_USER`, verifies writability (breaking COW when `writable` is true), and returns the physical byte address.
- `translate_user_byte` uses the active directory.
- `validate_user_buffer(ptr, len, writable)` checks `[ptr, ptr + len)` for overflow and validates every covered page; writable validation breaks COW mappings it touches.

## Page Fault Handler (`page_fault_handler`)

Handles:
1. Non-present supervisor faults in the demand-paging zone by allocating/mapping a zeroed writable frame.
2. Present user write faults on `PAGE_COW` pages by copying the frame (`cow_break_page_in`) and retrying.
3. Unhandled **Ring 3 (user)** faults via **fault isolation**: logs and prints `[SEGFAULT] PID <pid> terminated (CR2=..., EIP=..., <reason>)` and terminates only the offending process (`process::exit_current(139)`), keeping the kernel and `/bin/nsh` alive.
4. Unhandled **Ring 0 (supervisor)** faults: diagnostic register dump and halt.

## Automated Verification

At boot, `vmm::test_vmm()` checks identity mappings, the null guard, demand-page allocation/readback at `0xC0002000`, manual map/unmap, and user pointer validation. Runtime counters expose `demand_page_fault_count()` and `cow_fault_count()`. Userland `run demo alpha beta` exercises COW globals, stack values, and kernel syscall writes to COW buffers.
