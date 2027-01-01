# Subsistem Shell Interaktif (`/bin/nsh`)

Shell interaktif utama Nyxara adalah **`/bin/nsh`** (`userland/sh/main.rs`, `userland/sh/parser.rs`, `userland/sh/state.rs`), sebuah ELF Rust freestanding `#![no_std]` tanpa alokasi heap yang berjalan di **Ring 3** di dalam ruang alamat terisolasinya sendiri. Shell ini menggunakan kembali `rust/src/line_editor.rs` dan `userland/rust/nyxrt.rs` secara langsung, menjaga kesetaraan visual dan fitur 1:1 dengan shell fallback Ring 0 (`rust/src/shell.rs`, `rust/src/shell_lang.rs`, `rust/src/commands/`).

## Arsitektur

Saat boot, PID 1 kernel menjalankan `/bin/nsh` dan menjalankannya ulang jika keluar atau crash (hanya beralih ke `shell::run_shell()` jika `/bin/nsh` tidak ada di initrd). Di dalam `/bin/nsh`:

1. Menginisialisasi variabel lingkungan default (`PATH=/bin`, `HOME=/`, `USER=nyxara`, `HOSTNAME=NyxaraOS`, `SHELL=/bin/nsh`, `PWD=<cwd>`) dan memuat riwayat perintah persisten dari `/.nyxara_history`.
2. Merender prompt dinamis melalui `SYS_CONSOLE_CTL` + `write(1)`: `nyxara@NyxaraOS:<cwd> > ` (atau `[<status>] > ` dengan warna Light Red jika status keluar sebelumnya bukan nol).
3. Menunggu pada `SYS_POLL_EVENT` sementara kernel melakukan polling input keyboard PS/2, RX jaringan (`net::poll()`), dan—saat VBE Linear Framebuffer aktif—hover/klik mouse PS/2 serta rendering kursor.
4. Memperbarui `LineEditor` (`MAX_LINE_LEN = 256`) dan menggambar ulang sel yang berubah atau sorotan seleksi melalui `SYS_CONSOLE_CTL`.
5. Saat `Enter` ditekan, menyimpan baris tidak kosong ke `/.nyxara_history`, menguraikan perangkaian/pipeline/redirection di Ring 3, dan mendispatch:
   - **Builtin induk Ring 3** (`cd`, `pwd`, `env`, `export`, `unset`, `alias`, `unalias`, `whoami`, `hostname`, `uname`, `true`, `false`, `exit`, `quit`).
   - **ELF Ring 3 eksternal** (`/bin/*`, path apa pun yang mengandung `/`, `rhello`, `rstat`, `rhead`, `hello`, `demo`, `forktest`, program NyxC, `nsh -c "..."` bersarang) melalui `fork()` + `pipe()` + `dup2()` + `execve()` + `waitpid()`.
   - **Perintah yang di-host kernel** (perangkat keras, jaringan, NyxFS/VFS, widget Rich-Canvas, filter) melalui `SYS_KERNEL_EXEC`. Perintah yang di-pipe atau dialihkan tetap memanggil `fork()` dan menjembatani FD 0/1 dengan rapi antara Ring 0 ↔ Ring 3.

## Pintasan Penyuntingan Baris & Navigasi

| Pintasan / Tombol | Fungsi | Deskripsi |
|---|---|---|
| **`Enter` / `Return`** | Kirim | Menjalankan baris perintah dalam buffer aktif |
| **`Ctrl + C`** | Batal | Membuang baris input saat ini dan mencetak `^C` pada prompt baru |
| **`Ctrl + L`** | Bersihkan Layar | Membersihkan konsol lalu menggambar ulang prompt dan input aktif |
| **`Ctrl + R`** | Pencarian Mundur | Menelusuri mundur riwayat yang cocok dengan substring buffer saat ini |
| **`Tab`** | Lengkapi | Melengkapi perintah, alias, nama `$VAR`, program `/bin`, atau nama file VFS |
| **`Shift + Tab`** | Hapus Seleksi | Menghapus seleksi teks aktif tanpa menghapus karakter |
| **`Left` / `Right`** | Geser Kursor | Menggeser kursor satu karakter (menghapus seleksi) |
| **`Ctrl + Left` / `Ctrl + Right`** | Lompat Kata | Menggeser kursor mundur atau maju per kata |
| **`Home` / `Ctrl + A`** | Awal Baris | Memindahkan kursor ke offset 0 |
| **`End` / `Ctrl + E`** | Akhir Baris | Memindahkan kursor ke akhir baris |
| **`Shift + Left` / `Right` / `Home` / `End`** | Seleksi | Memperluas rentang seleksi teks (diganti atau dihapus saat diedit) |
| **`Backspace`** | Hapus Mundur | Menghapus seleksi aktif atau karakter sebelum kursor |
| **`Delete` / `Ctrl + D`** | Hapus Maju | Menghapus seleksi aktif atau karakter di bawah kursor |
| **`Ctrl + W` / `Alt + Backspace`** | Hapus Kata Mundur | Menghapus kata sebelum kursor |
| **`Alt + Delete`** | Hapus Kata Maju | Menghapus kata setelah kursor |
| **`Ctrl + K`** | Hapus hingga Akhir | Menghapus karakter dari kursor hingga akhir baris |
| **`Ctrl + U`** | Hapus Baris | Mengosongkan seluruh buffer baris saat ini |
| **`Up` / `Down`** | Riwayat | Menelusuri riwayat perintah sambil mempertahankan draf yang belum dikirim |
| **Klik Kiri Mouse** | Kanvas / Kursor | Mengaktifkan widget Rich-Canvas atau memindahkan kursor input ke sel yang diklik |

## Bahasa Shell (`userland/sh/parser.rs` & `rust/src/shell_lang.rs`)

Baik parser tanpa alokasi milik `/bin/nsh` (`userland/sh/parser.rs`) maupun parser fallback kernel (`rust/src/shell_lang.rs`) mendukung:
- **Quoting & Escape**: Kutip tunggal (`'...'`, literal), kutip ganda (`"..."`, mengekspansi `$VAR`/`$?`), dan escape backslash (`\`).
- **Ekspansi Variabel**: `$VAR`, `${VAR}`, dan `$?` (kode keluar terakhir).
- **Alias**: Ekspansi alias pada kata perintah pertama; penggunaan kutip melewati pencarian alias.
- **Pipeline & Redirection**:
  - `cmd1 | cmd2`: Di `/bin/nsh`, menggunakan `pipe()` + `fork()` + `dup2()` + `waitpid()` POSIX nyata antara ELF Ring 3 dan perintah yang di-host kernel (`SYS_KERNEL_EXEC` membaca FD 0 yang dialihkan/di-pipe dan menangkap stdout ke FD 1).
  - `>`, `>>`, `<`: Memotong (truncate) output, menambahkan (append) output, dan mengalihkan input file VFS melalui `open()` + `dup2()`.
- **Perangkaian Perintah**: `;` (selalu), `&&` (jalankan jika status keluar sebelumnya `== 0`), `||` (jalankan jika status keluar sebelumnya `!= 0`).
- **Resolusi ELF Eksternal**: Perintah yang mengandung `/` atau ditemukan di `$PATH` (default `/bin`) dijalankan sebagai proses ELF32 Ring 3 yang terisolasi.
- **Subshell Non-interaktif**: `/bin/nsh -c "<command>"` menjalankan string perintah dan keluar dengan statusnya.

## Riwayat Perintah Persisten

- **Kapasitas**: Menyimpan hingga 16 perintah (`HISTORY_CAPACITY`).
- **Persistensi VFS**: `/bin/nsh` memuat dari dan menyimpan ke path absolut `/.nyxara_history` melalui syscall `open`/`read`/`write`/`close` sehingga riwayat tetap terpadu meskipun berpindah direktori dengan `cd`.
- **Pencegahan Duplikat**: Melewati perintah kosong dan entri berurutan yang identik.
