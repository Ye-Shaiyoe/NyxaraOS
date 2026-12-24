# Processes, Scheduling, and Ring 3

Nyxara runs a fixed table of tasks with a five-tick round-robin scheduler in `rust/src/process.rs`. User tasks run in Ring 3 with per-process page directories, kernel stacks, file descriptor tables, and working directories. Unix process primitives `fork`, `execve`, `exit`, and `waitpid` are wired through `int 0x80`.

## Task Table and Scheduler

- Up to `MAX_TASKS = 8` tasks in `TASKS`. Task 0 is the kernel shell.
- Each `Task` records `pid`, `parent_pid`, `state` (`Empty`, `Ready`, `Running`, `Blocked`, `Zombie`), saved interrupt frame pointer, `stack_top`, page directory physical address, sleep/wake state, wait target/status, exit code, `fds: FdTable`, and `cwd: [u8; 128]`.
- The PIT runs at 100 Hz. `nyxara_scheduler_tick()` increments ticks, wakes blocked tasks whose `wake_at` expired, decrements the quantum (5 ticks), and switches to the next `Ready` task when the quantum expires.
- Task state mutation/query paths (`with_irq_disabled`, `free_slot`, `get_stack_top`, FD and cwd accessors) save `EFLAGS`, disable interrupts, and restore the previous `IF` state.
- `yield_now()` forces `QUANTUM = 0`, executes `sti; hlt`, and exposes its memory side effects to the compiler so state mutated by the wakeup/scheduler interrupt is reloaded.
- `sleep(ticks)` blocks until a future PIT tick wakes the task; `waitpid` blocks with `wake_at = u64::MAX` so only a child exit can wake it.

## Kernel Stacks & TSS

- Each task owns a 16 KB permanent contiguous kernel stack (`STACK_PAGES = 4`, allocated once via `pmm::alloc_frames` and zero-filled). `TASK_STACKS[slot]` caches its base.
- The TSS `ss0` selector is `0x10`. On every context switch, `tss_set_stack(0x10, stack_top)` updates `TSS.esp0`: user tasks use their own kernel stack top, while kernel tasks use the boot stack top `0x00140000`.
- Interrupt/exception/syscall stubs align the stack to 16 bytes before calling Rust handlers (and restore the original stack afterwards), which satisfies SSE-aligned spills in compiled Rust code.

## Address Spaces and Context Switch

- `vmm::clone_kernel_directory()` creates a page directory with the kernel identity/LFB/demand mappings and no user pages. New user tasks load ELF segments and stack into it.
- `vmm::switch_directory(pd)` reloads CR3 only when the active directory changes.
- Timer context switches save the current interrupt frame into `TASKS[CURRENT].frame`; the IRQ stub then switches CR3/TSS state and restores the next task's saved frame.
- Syscall paths that must not return to the caller (task exit, and child resume after `fork`/`exec`) use `task_resume_asm(frame, cr3)` to restore registers/CR3 and `iret` into the target task.

## Process Life Cycle

- **Spawn**: `spawn_elf_args(image, name, argv, envp)` allocates a slot and address space, loads ELF32 segments, maps two user stack pages below `0x08000000`, writes argv/envp strings and pointer tables, initializes stdio descriptors, copies the current task's cwd, and registers a Ring 3 task with a fresh frame. `spawn_elf` is the argv-only wrapper.
- **fork** (`SYS_FORK`, Ring 3 only): `vmm::clone_directory_cow()` shares user pages with `PAGE_COW` and PMM reference counts, `FdTable::fork_clone()` retains open descriptors (shared offsets/pipes), and the child gets a copy of the caller's frame with `EAX = 0`. Parent receives the new pid.
- **execve** (`SYS_EXECVE`): builds a fresh address space from the VFS ELF image with the supplied argv/envp, switches CR3, frees the old address space, updates the task name, and rewrites the in-flight register frame to enter the new Ring 3 entry point. Descriptors and cwd are retained.
- **exit** (`SYS_EXIT`, Ring 3 only): wakes a parent blocked in `waitpid` (writing the exit code through the parent's page directory), reparents or reaps child tasks, closes all descriptors, releases the address space, and either marks itself `Zombie` for later reaping or becomes `Empty` if reaped immediately. Then schedules the next ready task.
- **waitpid** (`SYS_WAITPID`, Ring 3 only): immediately reaps a matching `Zombie` child and writes its status, blocks until a child exits, or returns `-ECHILD` when no matching child exists.
- **wait_kernel(pid)**: kernel-side polling reap used by the shell `run`/command execution path; frees a child slot after reading its exit code.

## Current Limits

- Fixed 8-task table, fixed 5-tick quantum, single CPU; no priorities, real-time classes, or signals.
- Orphaned children are reparented to pid 0 and are not automatically reaped by a userspace init.
- No kernel threads beyond demo helper tasks; the shell is the permanent root task.
- User programs have no anonymous memory API (`brk`/`mmap`); their address space is ELF segments, two stack pages, and a guard page.
