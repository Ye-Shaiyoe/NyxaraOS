# Userland: Program ELF, libc, Rust SDK, `/bin/nsh`, `fork`, `execve` & `waitpid`

Nyxara menjalankan executable ELF32 i386 sebagai proses Ring 3, masing-masing memiliki page directory privat, stack kernel 16 KB, tabel descriptor, dan direktori kerja. Lapisan syscall `int 0x80` menyediakan operasi proses, file, pipe, direktori, stat, dan konsol shell. Program user dapat ditulis dalam C freestanding (`libc/`), Rust `#![no_std]` modern (`userland/rust/nyxrt.rs`), Assembly, atau NyxC.

## Tata Letak Ruang Alamat

| Rentang | Tujuan |
|---|---|
| `0x00000000 - 0x04000000` | Peta identitas kernel (bersama, khusus supervisor; halaman null dijaga/guard) |
| `0x04000000 - 0x08000000` | Ruang alamat user: segmen ELF `PT_LOAD`, stack user, guard page |
| `0x07FF8000 - 0x08000000` | Stack user (8 halaman writable berisi nol = 32 KB) |
| `0x07FF7000` | Guard page stack yang tidak dipetakan |
| `0xC0000000 - 0xC1000000` | Zona demand-paging kernel (bersama) |

Tata letak stack user yang dibuat saat spawn/exec: string di-push mendekati `0x08000000`, diikuti oleh `[argc][argv ptrs...][NULL][envp ptrs...][NULL]`; `ESP` menunjuk ke `argc`. `libc/crt0.asm` mengurai blok ini, meratakan stack, memanggil `__libc_start`, menyimpan `environ`, dan memanggil `main(argc, argv, envp)`.

## Loader ELF32 (`rust/src/elf.rs`)

`elf::load(pd_phys, image) -> Result<entry, errno>` memvalidasi header ELF32 little-endian `ET_EXEC` / `EM_386` dan memetakan setiap segmen `PT_LOAD` ke page directory target:

- Frame dinolkan dan dipetakan `PAGE_USER`, ditambah `PAGE_WRITABLE` untuk segmen yang dapat ditulis.
- Byte file disalin melalui peta identitas (memori fisik di bawah 64 MB dapat diakses secara langsung), sehingga direktori target tidak perlu dalam keadaan aktif.
- BSS `p_memsz > p_filesz` diinisialisasi dengan nol; segmen yang tumpang tindih atau alamat virtual di luar jangkauan mengembalikan `-ENOEXEC` (`-8`).

## Program Initrd (`rust/src/initrd.rs`)

Saat boot, `initrd::init()` menyalin image ELF yang disematkan ke dalam RamFS di bawah `/bin/<name>` melalui `vfs::write_file_ramfs_only`, sehingga eksekusi shell dan `execve` diselesaikan melalui path VFS normal tanpa memakan slot NyxFS persisten. `tools/generate_initrd.py` menyertakan:

- **Assembly**: `forktest` — melakukan fork, anak keluar dengan kode 42, induk me-reap dan keluar dengan kode 0.
- **C (`userland/*.c` + `libc/`)**: `demo` (pengujian mandiri mencakup argv/envp, cwd, file, stat/lseek, pipe/dup2, fork COW, offset bersama, `execve`), serta `hello`, `echo`, `pwd`, `cat`, `wc`, dan `env`.
- **Rust (`userland/rust/*.rs` + `nyxrt.rs`)**: `rhello`, `rstat`, dan `rhead`.
- **Shell Rust (`userland/sh/`)**: `nsh` — shell interaktif utama Ring 3 (`/bin/nsh`, ~46 KB stripped), diluncurkan dan diawasi oleh kernel PID 1. Mendukung `-c <command>` untuk subshell non-interaktif.
- **NyxC**: Program apa pun yang dikompilasi dari repositori sibling opsional `../NyxC` (di-deduplikasi terhadap nama yang sudah terdaftar di atas).

## ABI Bersama (`include/uapi/` & `rust/src/uapi.rs`)

Nomor syscall, `struct stat`, `ST_TYPE_*`, dan kode `errno` dipusatkan agar kernel dan userland tetap sinkron:

- `rust/src/uapi.rs` — sumber kebenaran tunggal Rust yang digunakan oleh `rust/src/syscall.rs` dan di-include ulang secara langsung oleh `userland/rust/nyxrt.rs`.
- `include/uapi/{syscall,stat,errno}.h` — header UAPI C yang di-include oleh `libc/syscall.c`, `libc/include/sys/stat.h`, dan `libc/include/errno.h`.

## libc & SDK Userland Rust

- **`libc/`** menyediakan header dan wrapper C freestanding untuk tabel syscall (lihat [System Call](syscalls.md)), beserta `crt0`, rutinitas dasar string/memori, dan `putchar`/`puts`. Program C ditautkan dengan `userland/user.ld` menggunakan `-mno-sse -mno-mmx -mno-sse2 -Iinclude`.
- **`userland/rust/nyxrt.rs`** menyediakan runtime Rust `#![no_std]` tanpa C dan SDK syscall yang aman:
  - `_start` murni Rust melalui `global_asm!`, `#[panic_handler]`, dan intrinsik kompilator minimal (`memcpy`, `memmove`, `memset`, `memcmp`, `bcmp`, `strlen`).
  - Penanganan error `Result<T>`, RAII `OwnedFd` (otomatis menutup saat drop), iterator zero-allocation `Args` / `Env` (`env.get("USER")`), makro `core::fmt::Write` (`print!`, `println!`, `eprint!`, `eprintln!`), dan `entry!(main)`.
  - Dikompilasi dengan `USER_RUST_FLAGS` (`-C opt-level=s -C debuginfo=0 -C codegen-units=1`) dan ditautkan dengan `--gc-sections -s -u _start` sehingga setiap ELF Rust tetap ringkas (~15–23 KB).

## Siklus Hidup Proses

- **Spawn (`spawn_elf_args`)**: mengalokasikan slot task, mengkloning page directory kernel yang bersih, memuat segmen ELF, memetakan delapan halaman stack (32 KB), membangun tata letak stack argv/envp, menginisialisasi FD stdio, menyalin cwd induk, dan mendaftarkan frame Ring 3.
- **fork (`EAX=2`, hanya Ring 3)**: mengkloning ruang alamat dengan copy-on-write (`vmm::clone_directory_cow`), mempertahankan deskripsi open file bersama (`FdTable::fork_clone`), menyalin cwd, dan melanjutkan anak dengan `EAX = 0`. Penulisan ke halaman bersama memicu pemecahan COW melalui page fault; penulisan kernel ke halaman COW user memecahnya melalui translasi writable.
- **execve (`EAX=11`)**: membaca path, argv, dan envp secara aman dari memori user, memuat image ELF dan tata letak stack baru ke dalam ruang alamat baru, mengganti CR3, melepaskan ruang alamat lama, dan menulis ulang frame syscall untuk masuk ke Ring 3 pada titik masuk ELF. Descriptor dan cwd dipertahankan.
- **exit (`EAX=1`, hanya Ring 3)**: menutup descriptor, membebaskan ruang alamat, membangunkan/mencatat status untuk induk, me-reparent atau me-reap anak, dan melanjutkan task siap berikutnya tanpa kembali melalui `iret`.
- **waitpid (`EAX=7`, hanya Ring 3)**: me-reap anak zombie yang cocok, menuliskan kode keluarnya melalui page directory induk, memblokir hingga seorang anak keluar, atau mengembalikan `-ECHILD`.
- **chdir/getcwd**: setiap task menyimpan cwd `[u8; 128]`; syscall menyelesaikan path relatif terhadapnya. `cd` di shell memperbarui baik cwd VFS shell maupun cwd task-nya.

## Integrasi Shell

Saat boot, kernel PID 1 meluncurkan `/bin/nsh` di Ring 3 dan men-respawn-nya jika keluar atau crash. Di dalam `/bin/nsh`:
- ELF `/bin/*` mandiri (mis. `hello`, `rhello`, `rstat`, `rhead`, `demo`, `forktest`, biner NyxC, `nsh` bersarang), atau perintah apa pun yang mengandung `/`, dijalankan melalui `fork()` + `execve()` + `waitpid()` sungguhan.
- Perintah perangkat keras, jaringan, dan Rich-Canvas yang di-host kernel dijalankan melalui `SYS_KERNEL_EXEC` untuk paritas 1:1 dengan Ring 0; perintah yang di-pipe/di-redirect tetap melakukan `fork()` dan menghubungkan FD 0/1 antara Ring 0 ↔ Ring 3.
- Page fault Ring 3 yang tidak tertangani mencetak `[SEGFAULT] PID ...` dan hanya menghentikan proses yang bermasalah (`exit 139`), membiarkan `/bin/nsh` dan kernel tetap hidup.

## Verifikasi

Pengujian QEMU headless menggunakan monitor (shell membaca input keyboard simulasi):

```text
run demo alpha beta         # C libc self-test: demo: ALL PASSED, exit 0
run forktest                # ASM fork/exit/waitpid test, exit 0
run hello arg1 arg2         # C greeting + PID + args
run echo -n halo            # C echo without trailing newline
run pwd                     # C getcwd
run cat /motd               # C read file or stdin
run wc /motd                # C line/word/byte count
run env                     # C print envp
run rhello satu dua         # Rust greeting + user@host + cwd + args
run rstat /motd /bin/rhello # Rust stat metadata inspector
run rhead -n 5 /motd        # Rust first N lines
```

Log serial mengonfirmasi proses spawn, pemecahan halaman COW, keluarnya task, dan reaping shell (`Shell reaped child <pid> (exit code 0).`).

## Batasan Saat Ini

- Belum ada syscall heap (`brk`/`mmap`), sinyal, thread, dynamic loader, atau dukungan shebang/interpreter.
- Belum ada `FD_CLOEXEC`; seluruh descriptor yang terbuka bertahan melewati `execve`.
- Program user mengakses VFS hanya melalui syscall; tidak ada shared memory POSIX atau lapisan disiplin baris terminal/TTY.
- Peta identitas mencakup 64 MB dan memori fisik dikonfigurasi sebesar 32 MB; penyalinan frame bergantung pada batas tersebut.
