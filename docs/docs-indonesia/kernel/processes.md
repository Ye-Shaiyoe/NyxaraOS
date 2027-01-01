# Proses, Penjadwalan, dan Ring 3

Nyxara menjalankan tabel task berukuran tetap dengan penjadwal round-robin lima tick di `rust/src/process.rs`. Task user berjalan di Ring 3 dengan page directory, stack kernel, tabel file descriptor, dan direktori kerja per proses. Primitif proses Unix `fork`, `execve`, `exit`, dan `waitpid` dihubungkan melalui `int 0x80`.

## Tabel Task dan Penjadwal

- Hingga `MAX_TASKS = 8` task di dalam `TASKS`. Task 0 adalah shell kernel.
- Setiap `Task` mencatat `pid`, `parent_pid`, `state` (`Empty`, `Ready`, `Running`, `Blocked`, `Zombie`), pointer interrupt frame tersimpan, `stack_top`, alamat fisik page directory, status sleep/wake, target/status wait, kode keluar (exit code), `fds: FdTable`, dan `cwd: [u8; 128]`.
- PIT berjalan pada 100 Hz. `nyxara_scheduler_tick()` menambah tick, membangunkan task yang diblokir ketika `wake_at` berakhir, mengurangi quantum (5 tick), dan beralih ke task `Ready` berikutnya saat quantum habis.
- Jalur mutasi/kueri status task (`with_irq_disabled`, `free_slot`, `get_stack_top`, aksesor FD dan cwd) menyimpan `EFLAGS`, menonaktifkan interupsi, dan memulihkan status `IF` sebelumnya.
- `yield_now()` memaksa `QUANTUM = 0`, mengeksekusi `sti; hlt`, dan mengekspos efek samping memorinya ke kompilator agar status yang dimutasi oleh interupsi wakeup/penjadwal dimuat ulang.
- `sleep(ticks)` memblokir hingga tick PIT di masa depan membangunkan task; `waitpid` memblokir dengan `wake_at = u64::MAX` sehingga hanya keluarnya proses anak yang dapat membangunkannya.

## Stack Kernel & TSS

- Setiap task memiliki stack kernel contiguous permanen berukuran 16 KB (`STACK_PAGES = 4`, dialokasikan sekali melalui `pmm::alloc_frames` dan diisi nol). `TASK_STACKS[slot]` menyimpan alamat basisnya.
- Selektor `ss0` TSS adalah `0x10`. Pada setiap context switch, `tss_set_stack(0x10, stack_top)` memperbarui `TSS.esp0`: task user menggunakan puncak stack kernel miliknya sendiri, sedangkan task kernel menggunakan puncak stack boot `0x00140000`.
- Stub interrupt/exception/syscall meratakan stack ke 16 byte sebelum memanggil handler Rust (dan memulihkan stack asli setelahnya), yang memenuhi spill ter-align SSE pada kode Rust hasil kompilasi.

## Ruang Alamat dan Context Switch

- `vmm::clone_kernel_directory()` membuat page directory berisi pemetaan identitas kernel/LFB/demand paging tanpa halaman user. Task user baru memuat segmen ELF dan stack ke dalamnya.
- `vmm::switch_directory(pd)` memuat ulang CR3 hanya saat direktori aktif berubah.
- Context switch timer menyimpan interrupt frame saat ini ke dalam `TASKS[CURRENT].frame`; stub IRQ kemudian mengganti status CR3/TSS dan memulihkan frame tersimpan milik task berikutnya.
- Jalur syscall yang tidak boleh kembali ke pemanggil (task exit, dan resume anak setelah `fork`/`exec`) menggunakan `task_resume_asm(frame, cr3)` untuk memulihkan register/CR3 dan melakukan `iret` ke task target.

## Siklus Hidup Proses

- **Spawn**: `spawn_elf_args(image, name, argv, envp)` mengalokasikan slot dan ruang alamat, memuat segmen ELF32, memetakan dua halaman stack user di bawah `0x08000000`, menuliskan string dan tabel pointer argv/envp, menginisialisasi descriptor stdio, menyalin cwd task saat ini, dan mendaftarkan task Ring 3 dengan frame baru. `spawn_elf` adalah wrapper khusus argv.
- **fork** (`SYS_FORK`, hanya Ring 3): `vmm::clone_directory_cow()` berbagi halaman user dengan `PAGE_COW` dan reference count PMM, `FdTable::fork_clone()` mempertahankan descriptor terbuka (offset/pipe bersama), dan anak mendapatkan salinan frame pemanggil dengan `EAX = 0`. Induk menerima pid baru.
- **execve** (`SYS_EXECVE`): membangun ruang alamat baru dari image ELF VFS dengan argv/envp yang diberikan, beralih CR3, membebaskan ruang alamat lama, memperbarui nama task, dan menulis ulang frame register yang sedang berjalan untuk masuk ke titik masuk Ring 3 yang baru. Descriptor dan cwd dipertahankan.
- **exit** (`SYS_EXIT`, hanya Ring 3): membangunkan induk yang terblokir pada `waitpid` (menulis kode keluar melalui page directory induk), memindahkan induk (reparent) atau me-reap task anak, menutup semua descriptor, melepaskan ruang alamat, dan menandai dirinya `Zombie` untuk di-reap nanti atau menjadi `Empty` jika langsung di-reap. Kemudian menjadwalkan task siap berikutnya.
- **waitpid** (`SYS_WAITPID`, hanya Ring 3): langsung me-reap anak `Zombie` yang cocok dan menuliskan statusnya, memblokir hingga seorang anak keluar, atau mengembalikan `-ECHILD` bila tidak ada anak yang cocok.
- **wait_kernel(pid)**: reaping polling sisi kernel yang digunakan oleh jalur eksekusi `run`/perintah shell; membebaskan slot anak setelah membaca kode keluarnya.

## Batasan Saat Ini

- Tabel tetap berisi 8 task, quantum tetap 5 tick, CPU tunggal; tidak ada prioritas, kelas real-time, atau sinyal.
- Anak yatim (orphaned) di-reparent ke pid 0 dan tidak di-reap secara otomatis oleh init userspace.
- Tidak ada thread kernel selain task bantu demo; shell merupakan task root permanen.
- Program user tidak memiliki API memori anonim (`brk`/`mmap`); ruang alamatnya hanya terdiri dari segmen ELF, dua halaman stack, dan satu guard page.
