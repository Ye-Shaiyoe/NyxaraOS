# System Call Unix (`int 0x80`)

Nyxara mengimplementasikan dispatcher syscall bergaya Unix pada vektor interupsi perangkat lunak 128 (`0x80`) di `rust/src/syscall.rs`. Trap gate ini dapat dipanggil dari Ring 3 dan menjembatani proses userland ke file descriptor VFS, pipe, manajemen proses, dan direktori kerja per task.

Konstanta ABI (`SYSCALL_VECTOR`, `SYS_*`, `ST_TYPE_*`, `struct Stat`, dan `errno`) didefinisikan secara terpusat di:
- `rust/src/uapi.rs` — digunakan oleh kernel (`rust/src/syscall.rs`) dan SDK userland Rust (`userland/rust/nyxrt.rs`).
- `include/uapi/{syscall,stat,errno}.h` — digunakan oleh `libc/` dan program userland C.

## ABI & Konvensi Pemanggilan Register

Nyxara mengikuti konvensi syscall Linux i386:

| Register | Tujuan |
|---|---|
| **`EAX`** | Nomor syscall saat input; nilai kembalian (atau errno negatif) saat output |
| **`EBX`** | Argumen 1 |
| **`ECX`** | Argumen 2 |
| **`EDX`** | Argumen 3 |

Saat terjadi kesalahan, dispatcher mengembalikan nilai errno negatif (misalnya `-EFAULT = -14`). Wrapper libc userland mengubah hasil negatif menjadi `-1` dan menyimpan errno positif di dalam `errno`.

## Tabel System Call

| Nomor | Nama | Argumen |
|---|---|---|
| `1` | `SYS_EXIT` | `exit(code)` (hanya Ring 3) |
| `2` | `SYS_FORK` | `fork()` (hanya Ring 3) |
| `3` | `SYS_READ` | `read(fd, buf, count)` |
| `4` | `SYS_WRITE` | `write(fd, buf, count)` |
| `5` | `SYS_OPEN` | `open(path, flags)` |
| `6` | `SYS_CLOSE` | `close(fd)` |
| `7` | `SYS_WAITPID` | `waitpid(pid, status_ptr, options)` (hanya Ring 3) |
| `11` | `SYS_EXECVE` | `execve(path, argv, envp)` |
| `12` | `SYS_CHDIR` | `chdir(path)` |
| `19` | `SYS_LSEEK` | `lseek(fd, offset, whence)` |
| `20` | `SYS_GETPID` | `getpid()` |
| `42` | `SYS_PIPE` | `pipe(fds_ptr[2])` |
| `63` | `SYS_DUP2` | `dup2(oldfd, newfd)` |
| `106` | `SYS_STAT` | `stat(path, stat_ptr)` |
| `108` | `SYS_FSTAT` | `fstat(fd, stat_ptr)` |
| `141` | `SYS_GETDENTS` | `getdents(path, dirent_buf, max_entries)` |
| `183` | `SYS_GETCWD` | `getcwd(buf, size)` |
| `240` | `SYS_POLL_EVENT` | `poll_event(event_ptr)` |
| `241` | `SYS_CONSOLE_CTL` | `console_ctl(op, arg1, arg2)` |
| `242` | `SYS_KERNEL_EXEC` | `kernel_exec(argc, packed_argv_ptr, packed_len)` |

Nomor syscall yang tidak dikenal mengembalikan `-ENOSYS` (`-38`).

## Validasi Pointer User

Untuk pemanggil Ring 3 (`is_user = (regs.cs & 3) == 3`), seluruh pointer user divalidasi dan diterjemahkan melalui page directory aktif:

- **Syscall buffer** (`read`, `write`, `pipe`, output `stat`/`fstat`, `getcwd`): menolak pointer null atau di luar jangkauan serta memvalidasi bahwa setiap halaman yang tercakup dipetakan di dalam `USER_SPACE_START..USER_SPACE_END` dengan `PAGE_USER`; buffer tulis diterjemahkan dengan `writable = true`, yang juga memecah pemetaan copy-on-write sebelum kernel menulis.
- **String dan array string** (`open`, `stat`, `chdir`, `execve`): `read_user_cstr` dan `read_user_u32` menerjemahkan byte demi byte, sehingga string dan array pointer dapat melintasi batas halaman dengan aman.
- **Panggilan internal Ring 0** (seperti smoke test `int 0x80` saat boot) menggunakan translasi fisik kernel melalui `vmm::get_phys_addr`.
- **Pointer status `waitpid`** ditulis melalui page directory induk yang sedang menunggu dengan `translate_user_byte_in(pd, addr, true)`.

## Deskripsi System Call

### `SYS_EXIT` (`1`)
Menghentikan task Ring 3 pemanggil, menutup file descriptor-nya, melepaskan ruang alamatnya, membangunkan induk yang terblokir pada `waitpid`, me-reparent atau me-reap anak-anaknya, dan menjadwalkan task siap berikutnya. Pemanggil non-Ring-3 mendapatkan `-EPERM`.

### `SYS_FORK` (`2`)
Membuat anak dari batas pool 8 task (`-EAGAIN` jika penuh). Ruang alamat dikloning dengan copy-on-write (`vmm::clone_directory_cow`), deskripsi open file dibagi berdasarkan referensi (`FdTable::fork_clone`), dan direktori kerja task disalin. Anak melanjutkan dengan `EAX = 0`; induk menerima pid anak. Mengembalikan `-ENOMEM` bila alokasi frame gagal.

### `SYS_READ` (`3`)
- `ConsoleIn` (stdin): membaca dari buffer input pipe/redirect shell saat aktif, atau jika tidak membaca input keyboard PS/2 sambil melakukan yield saat menunggu. Pembacaan berhenti setelah newline atau setelah setidaknya satu byte tersedia.
- `VfsFile`: menolak descriptor write-only dengan `-EBADF`; membaca pada offset open-file bersama (hingga 512 byte per panggilan) dan memajukannya.
- `PipeRead`: melakukan block/yield hingga data pipe tiba atau seluruh writer menutup (`0` = EOF); mengembalikan jumlah byte yang terbaca.
- `ConsoleOut`, `PipeWrite`: `-EBADF`.

### `SYS_WRITE` (`4`)
- `ConsoleOut` (stdout/stderr): menulis ke buffer tangkapan shell aktif saat di-pipe/di-redirect, atau jika tidak ke konsol VGA dan log serial.
- `VfsFile`: menolak descriptor read-only; menulis pada offset saat ini (`O_APPEND` menggunakan akhir file) dan memperbarui offset bersama.
- `PipeWrite`: menulis ke ring buffer pipe sambil melakukan yield saat penuh; mengembalikan `-EPIPE` jika seluruh reader telah ditutup.
- `ConsoleIn`, `PipeRead`: `-EBADF`.

### `SYS_OPEN` (`5`)
Menyelesaikan `path` relatif terhadap direktori kerja task pemanggil. Mendukung `O_RDONLY`, `O_WRONLY`, `O_RDWR`, `O_CREAT`, `O_TRUNC`, dan `O_APPEND`. Membuka direktori gagal dengan `-EISDIR`; file yang tidak ditemukan gagal dengan `-ENOENT` kecuali `O_CREAT` diaktifkan. Mengalokasikan slot descriptor kosong terendah dan deskripsi open-file bereferensi pada offset 0.

### `SYS_CLOSE` (`6`)
Menutup descriptor pada tabel task saat ini. Deskripsi open-file bersama dan ujung pipe apa pun hanya dilepaskan saat referensi terakhir ditutup.

### `SYS_WAITPID` (`7`)
Dengan `pid == -1`, mencocokkan anak mana pun; selain itu mencocokkan pid anak yang diberikan. Me-reap anak yang sudah keluar (`Zombie`), menuliskan kode keluarnya ke pointer status user, dan mengembalikan pid anak. Jika terdapat anak yang cocok namun belum ada yang keluar, pemanggil diblokir hingga salah satu keluar. Jika tidak ada anak yang cocok, mengembalikan `-ECHILD`.

### `SYS_EXECVE` (`11`)
Membaca path, `argv`, dan `envp` dari memori user (argv/envp boleh null/kosong), memuat image ELF32 dari VFS, membangun ruang alamat dan stack user baru yang berisi `[argc][argv ptrs...][NULL][envp ptrs...][NULL]` beserta string berakhiran NUL, mengganti page directory, dan menulis ulang frame register yang sedang berjalan untuk masuk ke image baru pada Ring 3 dengan `EAX = 0`. File descriptor dan direktori kerja dipertahankan. Mengembalikan `-ENOENT`, `-ENOEXEC`, `-EFAULT`, `-E2BIG`, atau `-ENOMEM` jika gagal.

### `SYS_CHDIR` (`12`)
Menyelesaikan path relatif terhadap direktori kerja task, memverifikasi keberadaan direktori target, dan memperbarui buffer `cwd` per task (`PATH_MAX = 128` byte). Tidak mengubah cwd shell global VFS untuk task lain.

### `SYS_LSEEK` (`19`)
Untuk descriptor `VfsFile`, mengatur offset open-file bersama ke `SEEK_SET` (0), `SEEK_CUR` (offset saat ini + offset), atau `SEEK_END` (ukuran file + offset). Menolak offset negatif atau overflow dengan `-EINVAL`, `whence` tidak valid dengan `-EINVAL`, descriptor non-file dengan `-ESPIPE`, dan descriptor tidak valid dengan `-EBADF`.

### `SYS_GETPID` (`20`)
Mengembalikan pid task saat ini.

### `SYS_PIPE` (`42`)
Mengalokasikan pipe 1024 byte dan dua descriptor (ujung baca dan ujung tulis), menuliskan kedua descriptor `i32` ke array user, dan mengembalikan `0`. Pembacaan pipe melihat EOF saat semua ujung tulis ditutup; penulisan gagal dengan `-EPIPE` saat semua ujung baca ditutup. Pipe menggunakan reference counting melalui tabel open-file sehingga tetap bertahan melewati `fork`, `dup2`, dan pewarisan descriptor.

### `SYS_DUP2` (`63`)
Menduplikasi `oldfd` ke `newfd`, dan mengembalikan `newfd`. Kedua descriptor berbagi deskripsi open-file yang sama (termasuk offset dan flag). Jika `newfd` sedang terbuka, descriptor tersebut ditutup terlebih dahulu; `oldfd == newfd` adalah no-op jika valid. Mengembalikan `-EBADF` untuk descriptor yang tidak valid.

### `SYS_STAT` (`106`) / `SYS_FSTAT` (`108`)
Mengisi struktur `Stat` berukuran 24 byte:

```rust
#[repr(C)]
pub struct Stat {
    pub st_type: u32,     // ST_TYPE_FILE=1, DIR=2, CHAR=3, FIFO=4
    pub st_size: u32,     // file size or pipe buffered byte count
    pub st_mode: u32,     // 0o644 file, 0o755 dir, 0o600 char/fifo
    pub st_fd: u32,       // descriptor for fstat, 0 for stat
    pub st_offset: u32,   // open-file offset for fstat, 0 for stat
    pub st_reserved: u32,
}
```

`stat` menyelesaikan path relatif terhadap cwd task pemanggil. `fstat` melaporkan descriptor konsol sebagai `ST_TYPE_CHAR`, pipe sebagai `ST_TYPE_FIFO` dengan panjang buffer saat ini, dan file VFS dengan `st_size` serta `st_offset` bersama.

### `SYS_GETDENTS` (`141`)
Membaca entri direktori untuk `path` (diselesaikan terhadap cwd task pemanggil) ke dalam array struktur `Dirent` (`d_type`, `d_size`, `d_name_len`, `d_name[64]`), hingga `max_entries`, dan mengembalikan jumlah entri yang ditulis. Digunakan oleh tab completion `/bin/nsh` untuk `/bin` dan direktori saat ini.

### `SYS_GETCWD` (`183`)
Menulis cwd task berakhiran NUL ke dalam `buf` dan mengembalikan jumlah byte yang ditulis termasuk terminator NUL. Jika `size` terlalu kecil, mengembalikan `-ERANGE` tanpa menulis.

### `SYS_POLL_EVENT` (`240`)
Melakukan block (yield sambil mem-poll `net::poll()` dan rendering hover/kursor mouse framebuffer) hingga event keyboard atau klik mouse tiba, lalu menuliskan `ShellEvent` (`kind`, `code`, `data_len`, `data[256]`) ke memori user dan mengembalikan `kind`:
- `EVT_KEY` (`1`): keycode ekstensi yang sesuai dengan `hal/keyboard.h`.
- `EVT_RUN_CMD` (`2`): aksi chip Rich-Canvas untuk mengeksekusi string perintah.
- `EVT_FILL_CMD` (`3`): aksi chip Rich-Canvas untuk mengisi buffer line editor.
- `EVT_CLICK_CELL` (`4`): koordinat sel konsol klik kiri yang dipaketkan sebagai `cx | (cy << 16)`.

### `SYS_CONSOLE_CTL` (`241`)
Operasi kontrol konsol untuk paritas visual 1:1 antara `/bin/nsh` Ring 3 dan konsol Ring 0 (bekerja baik di mode teks VGA maupun mode framebuffer VBE):
- `CON_CLEAR` (`1`), `CON_GET_DIMS` (`2`), `CON_GET_CURSOR` (`3`), `CON_SET_CURSOR` (`4`), `CON_SET_COLOR` (`5`), `CON_PUTCHAR_AT` (`6`), `CON_PUTCHAR` (`7`), `CON_IS_RICH` (`8`).

### `SYS_KERNEL_EXEC` (`242`)
Mengeksekusi satu perintah ter-hosting kernel yang telah di-parse (`argc`, `packed_argv` dipisahkan NUL, `packed_len`; maks 64 argumen / 4096 byte) melalui `commands::execute_direct_argv`. Menyinkronkan `cwd` antara task pemanggil dan VFS sebelum/sesudah eksekusi, menguras FD 0 yang di-redirect/di-pipe ke dalam `PIPE_STDIN`, dan menangkap stdout ke FD 1 saat FD 1 di-redirect atau di-pipe (`PipeWrite`/`VfsFile`).

## Pengaturan Trap Gate

`syscall::init()` mendaftarkan `syscall_dispatcher` pada vektor 128. Entri IDT menggunakan interrupt gate DPL=3 sehingga Ring 3 dapat mengeksekusi `int 0x80` tanpa `#GP`; stub ISR/IRQ meratakan stack kernel ke 16 byte sebelum memanggil kode Rust untuk memenuhi ABI kompilator.
