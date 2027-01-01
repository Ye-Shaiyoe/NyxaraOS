# File Descriptor, Open File, dan Pipe

Lapisan descriptor Nyxara di `rust/src/fd.rs` mendukung `open`, `close`, `read`, `write`, `lseek`, `dup2`, `pipe`, dan `fstat`, serta terintegrasi dengan `fork`/`execve` di `rust/src/process.rs`.

## Konstanta

| Konstanta | Nilai | Arti |
|---|---|---|
| `MAX_FDS` | `16` | Slot descriptor per task (`0..15`) |
| `PATH_MAX` | `128` | Panjang maksimum path absolut tersimpan termasuk NUL |
| `MAX_OPEN_FILES` | `64` | Deskripsi open-file global |
| `MAX_PIPES` | `8` | Objek pipe global |
| `PIPE_BUF_SIZE` | `1024` | Kapasitas ring buffer per pipe |
| `O_RDONLY` / `O_WRONLY` / `O_RDWR` | `0` / `1` / `2` | Mode akses pada `flags & O_ACCMODE` |
| `O_CREAT` | `0x40` | Buat file yang belum ada saat dibuka |
| `O_TRUNC` | `0x200` | Kosongkan (truncate) file yang sudah ada saat writable |
| `O_APPEND` | `0x400` | Penulisan dilakukan di akhir file |
| `SEEK_SET` / `SEEK_CUR` / `SEEK_END` | `0` / `1` / `2` | Titik asal `lseek` |

## Struktur Data

- **`FdKind`** — `ConsoleIn`, `ConsoleOut`, `VfsFile`, `PipeRead(id)`, atau `PipeWrite(id)`.
- **`FileDesc`** (`Path` MAX 128, `kind`, `flags`, `offset`) — snapshot dari sebuah deskripsi yang terbuka. `get_path()`/`set_path()` mengelola path absolut berakhiran NUL. Offset dimiliki oleh deskripsi bersama, bukan oleh masing-masing slot descriptor.
- **`OpenFile`** — entri pool global dengan `used`, `refs: u16`, dan `FileDesc desc`. `refs` menghitung referensi descriptor di seluruh task.
- **`Pipe`** — entri ring buffer global dengan `used`, `buf`, `read_pos`, `write_pos`, `len`, serta jumlah `readers` dan `writers` dari deskripsi ujung pipe yang terbuka.
- **`FdTable`** — `slots: [i16; 16]` per task; `-1` berarti kosong, selain itu merupakan indeks ke dalam `OPEN_FILES`.

## Semantik

- **Stdio**: `FdTable::init_stdio()` mengalokasikan deskripsi eksplisit `ConsoleIn`, `ConsoleOut`, dan `ConsoleOut` kedua untuk slot `0`, `1`, dan `2`. Dengan demikian descriptor stdio adalah entri bereferensi normal dan dapat dialihkan (redirect) dengan `dup2` atau diwarisi oleh `fork`.
- **Open**: `open_file()` memilih slot kosong terendah, mengalokasikan `OpenFile` global dengan reference counting pada offset 0, dan mengembalikan descriptor-nya. `sys_open` menangani efek VFS `O_CREAT`/`O_TRUNC` sebelum mengalokasikan deskripsi.
- **Close / exit**: `close()` mengosongkan slot dan mengurangi satu referensi; `close_all()` melepaskan setiap slot saat task keluar. Referensi terakhir mengembalikan `OpenFile` ke pool dan mengurangi jumlah reader/writer pipe.
- **fork**: `fork_clone()` mempertahankan (retain) setiap deskripsi terbuka pada tabel induk, sehingga induk dan anak berbagi offset, flag, dan masa hidup pipe. `execve` mempertahankan tabel descriptor pemanggil.
- **dup2**: `dup2()` mempertahankan deskripsi target dan menetapkannya ke `newfd`, sambil melepaskan deskripsi sebelumnya pada `newfd`. Kedua descriptor berbagi offset dan flag.
- **pipe**: `pipe()` mengalokasikan sebuah pipe beserta deskripsi read/write dan menyimpannya pada dua descriptor kosong terendah. Kernel `SYS_PIPE` mengembalikan `0` dan menuliskan pasangan fd ke array user. Data menggunakan ring buffer 1024 byte; operasi baca melakukan block/yield selama kosong dan masih ada writer, pembacaan mengembalikan `0` saat EOF, dan penulisan mengembalikan `-EPIPE` jika tidak ada reader.
- **read/write/lseek**: Operasi baca/tulis VFS bekerja pada `offset` bersama (potongan 512 byte untuk `read`; `write` memperbarui offset atau menggunakan akhir file untuk `O_APPEND`). `lseek` hanya memperbarui offset `VfsFile` dan mengembalikan `-ESPIPE` untuk konsol/pipe. `read_file`/`write` mengakses path absolut yang tersimpan pada deskripsi, sehingga perubahan cwd task tidak memengaruhi file yang sudah terbuka.
- **Keamanan interupsi**: Mutasi pool global dan pipe berjalan di dalam critical section dengan IRQ dinonaktifkan; operasi `FdTable` yang dipanggil syscall juga dibungkus dengan `process::with_irq_disabled`.

## Ringkasan API

| Fungsi | Deskripsi |
|---|---|
| `FdTable::init_stdio` | Memasang konsol stdin/stdout/stderr pada slot 0-2 |
| `FdTable::open_file(path, flags)` | Mengalokasikan descriptor kosong dan deskripsi terbuka |
| `FdTable::close(fd)` | Menutup satu referensi descriptor |
| `FdTable::fork_clone()` | Mengkloning tabel dan mempertahankan semua deskripsi terbuka |
| `FdTable::dup2(oldfd, newfd)` | Menduplikasi descriptor dengan berbagi deskripsi |
| `FdTable::pipe()` | Membuat pipe dan mengembalikan `(read_fd, write_fd)` |
| `FdTable::info(fd)` | Mengambil snapshot deskripsi untuk penanganan syscall |
| `FdTable::advance_offset` / `set_offset` | Memperbarui offset VFS bersama |
| `FdTable::close_all()` | Melepaskan seluruh descriptor saat keluar |
| `fd::pipe_read_attempt` / `pipe_write_attempt` | Operasi ring buffer pipe non-blocking |
| `fd::pipe_has_readers` / `pipe_has_writers` | Pemeriksaan status ujung pipe |

## Batasan Saat Ini

- Belum ada `poll`/`select`, flag non-blocking, `FD_CLOEXEC`, atau file locking.
- Tabel descriptor tetap pada 16 slot; panjang path dibatasi 127 byte.
- Pipe berupa ring buffer berukuran tetap (masing-masing 1 KB); pembacaan mengonsumsi paling banyak 512 byte per percobaan syscall, dan penulisan besar melakukan loop dengan yield.
