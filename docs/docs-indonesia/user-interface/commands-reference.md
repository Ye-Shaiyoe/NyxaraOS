# Referensi Perintah Shell

Nyxara OS menyertakan lebih dari 55 perintah shell bawaan yang diimplementasikan di `rust/src/commands/` (`mod.rs`, `fs.rs`, `sys.rs`, `net.rs`, `utils.rs`, `filters.rs`) dan `rust/src/canvas.rs`. Perintah mendukung quoting (`'...'`, `"..."`, `\`), ekspansi variabel (`$VAR`, `${VAR}`, `$?`, `~`), alias, pipeline (`|`), pengalihan/redirection (`>`, `>>`, `<`), perangkaian perintah (`;`, `&&`, `||`), dan eksekusi ELF melalui `$PATH`.

---

### Diagnostik Sistem & Perangkat Keras

#### `help`
- **Sintaks**: `help`
- **Deskripsi**: Menampilkan daftar lengkap perintah bawaan yang tersedia beserta ringkasan penggunaan singkat.

#### `about` / `version`
- **Sintaks**: `about` atau `version`
- **Deskripsi**: Menampilkan metadata sistem operasi, spesifikasi arsitektur, dan distribusi bahasa (C, NASM, Rust).

#### `uname [-a]`
- **Sintaks**: `uname` atau `uname -a`
- **Deskripsi**: Mencetak nama OS (`NyxaraOS`), atau string kernel/arsitektur lengkap dengan `-a`.

#### `whoami` / `hostname` / `motd`
- **Sintaks**: `whoami`, `hostname`, `motd`
- **Deskripsi**:
  - `whoami`: Mencetak `$USER` (default `root`).
  - `hostname`: Mencetak `$HOSTNAME` (default `nyxara`).
  - `motd`: Mencetak isi `/motd` dari VFS.

#### `sysinfo`
- **Sintaks**: `sysinfo`
- **Deskripsi**: Memeriksa status perangkat keras tingkat rendah: mode CPU (32-bit Protected Mode), stack pointer saat ini (`ESP`), tick PIT (100 Hz), uptime, rentang interupsi IDT, dan status Serial COM1.

#### `free` / `meminfo`
- **Sintaks**: `free` atau `meminfo`
- **Deskripsi**: Melaporkan penggunaan Physical Memory Manager (PMM), penggunaan/kapasitas/puncak Kernel Heap, dan statistik paging Virtual Memory Manager (VMM) (`CR3`, halaman yang dipetakan, demand fault). Di mode Unified Rich-Canvas, merender bilah pengukur (gauge) PMM dan Kernel Heap secara inline dengan penanda penggunaan puncak serta chip `[Run VMM Self-Test]` yang dapat diklik.

#### `uptime`
- **Sintaks**: `uptime`
- **Deskripsi**: Mencetak waktu yang telah berlalu sejak boot dalam menit, detik, dan total milidetik.

#### `date` / `time`
- **Sintaks**: `date` / `time`
- **Deskripsi**: Meminta waktu dari CMOS Real-Time Clock (RTC) dan mencetak tanggal saat ini (`YYYY-MM-DD`) atau waktu 24 jam (`HH:MM:SS`).

#### `lalaufetch`
- **Sintaks**: `lalaufetch`
- **Deskripsi**: Ringkasan sistem bergaya fastfetch dengan logo galaksi bergradasi, metadata OS/kernel, uptime, penggunaan memori PMM, string vendor/brand CPUID, status paging, dan mode tampilan aktif.

---

### Proses, Userland & Memori Virtual

#### `ps`
- **Sintaks**: `ps`
- **Deskripsi**: Menampilkan daftar tugas kernel dan userland yang aktif (`PID`, `PPID`, `STATE`, `TICKS`, `NAME`). Di mode Rich-Canvas, merender kartu tugas berkode warna dengan bilah tick CPU relatif.

#### `yield` / `sleep <ticks>`
- **Sintaks**: `yield` atau `sleep <ticks>`
- **Deskripsi**:
  - `yield`: Menyerahkan CPU secara sukarela ke scheduler round-robin.
  - `sleep <ticks>`: Memblokir tugas saat ini selama jumlah tick PIT 100 Hz yang ditentukan.

#### `run <program> [args...]` / `hello` / `<command> [args...]`
- **Sintaks**: `run <name_or_path> [args...]` atau `hello` atau `<program_in_PATH> [args...]`
- **Deskripsi**: Menemukan biner ELF32 melalui `$PATH` (default `/bin`) atau path VFS eksplisit (relatif terhadap cwd tugas saat ini), menjalankannya dengan argumen yang diberikan sebagai `argv` dan variabel shell saat ini sebagai `envp`, menunggu hingga selesai, dan mengembalikan kode keluarnya. Perintah shell yang tidak dikenali juga akan dicari di `$PATH` beserta argumennya. Gunakan `run demo alpha beta` untuk menjalankan pengujian mandiri libc/COW/cwd/pipe/exec.

#### `sudo <command> [args...]`
- **Sintaks**: `sudo <command> [args...]`
- **Deskripsi**: Menjalankan `<command>` secara langsung dalam konteks shell kernel saat ini.

#### `vmm [info|test|map|fault]`
- **Sintaks**: `vmm [info|test|map <virt_hex> <phys_hex>|fault]`
- **Deskripsi**:
  - `vmm` / `vmm info`: Menampilkan `CR3`, rentang identity-mapped (`64 MB`), rentang demand-paging (`0xC0000000..0xC1000000`), dan jumlah fault.
  - `vmm test`: Menjalankan pemeriksaan otomatis identity-mapping, demand-paging (`0xC0002000`), dan map/unmap dinamis.
  - `vmm map <virt_hex> <phys_hex>`: Memetakan halaman virtual 4 KB ke frame fisik dengan izin tulis.
  - `vmm fault`: Sengaja membaca alamat `0xDEAD0000` yang belum dipetakan untuk menguji penanganan Page Fault ISR 14.

#### `syscall`
- **Sintaks**: `syscall`
- **Deskripsi**: Memanggil `int 0x80` dari konteks kernel untuk menguji `SYS_WRITE` dan `SYS_GETPID`.

#### `panic [message]` / `reboot` / `exit` / `quit`
- **Sintaks**: `panic [message]`, `reboot`, `exit`, `quit`
- **Deskripsi**:
  - `panic`: Memicu `panic!()` Rust untuk memverifikasi layar crash dan loop halt.
  - `reboot`: Mereset CPU melalui keyboard controller 8042 (`0xFE` ke port `0x64`) dengan fallback triple-fault.
  - `exit` / `quit`: Mencetak pemberitahuan bahwa shell kernel tidak dapat ditutup (`reboot` untuk memulai ulang).

---

### Manajemen File & Direktori (VFS / NyxFS)

#### `pwd` / `cd [dir|-]`
- **Sintaks**: `pwd` atau `cd [directory|-]`
- **Deskripsi**: Mencetak atau mengubah direktori kerja saat ini. `cd` tanpa argumen berpindah ke `$HOME` (`/`), dan `cd -` beralih kembali ke `$OLDPWD`.

#### `mkdir [-p] <directory>` / `rmdir <dir>`
- **Sintaks**: `mkdir [-p] <directory>` atau `rmdir <empty-directory>`
- **Deskripsi**: Membuat direktori (dengan `-p` untuk membuat direktori induk yang belum ada) atau menghapus direktori kosong.

#### `ls [path] [-p|-1]`
- **Sintaks**: `ls [path] [-p|-1]`
- **Deskripsi**: Menampilkan entri direktori atau metadata file. Di mode Unified Rich-Canvas, merender chip `[DIR]`, `[ELF]`, dan `[FILE]` yang dapat diklik (Klik kiri membuka/menjalankan; Klik kanan membuka `hex` atau `stat`). Gunakan `-p`, `-1`, atau teruskan ke pipe untuk output teks biasa.

#### `cp <src> <dst>` / `mv <src> <dst>` / `rm <file>` / `stat <path>`
- **Sintaks**: `cp <src> <dst>`, `mv <src> <dst>`, `rm <file>`, `stat <path>`
- **Deskripsi**: Menyalin, memindahkan/mengganti nama, menghapus file, atau mencetak path inode, tipe, dan ukuran dalam byte.

#### `cat [file...]` / `touch <file>` / `write <file> <text>`
- **Sintaks**: `cat [file...]`, `touch <file>`, `write <file> <text...>`
- **Deskripsi**:
  - `cat`: Menampilkan satu atau beberapa file VFS (atau stdin dari pipe jika tanpa argumen atau `-`).
  - `touch`: Membuat file kosong jika belum ada.
  - `write`: Membuat atau menimpa `<file>` dengan teks yang diberikan.

#### `mway <filename>`
- **Sintaks**: `mway <filename>`
- **Deskripsi**: Membuka editor teks visual layar penuh (`Ctrl+S` simpan, `Ctrl+Q` keluar).

---

### Lingkungan Shell, Skrip & Filter Teks

#### `env` / `export [VAR=VAL ...]` / `unset <VAR...>`
- **Sintaks**: `env`, `export [VAR[=VAL]...]`, `unset <VAR...>`
- **Deskripsi**: Menampilkan, mendefinisikan/memperbarui, atau menghapus variabel lingkungan shell (`PATH`, `HOME`, `PWD`, `OLDPWD`, `USER`, `HOSTNAME`, dll.).

#### `alias [NAME=CMD ...]` / `unalias <NAME...>`
- **Sintaks**: `alias [NAME=VALUE...]`, `unalias <NAME...>`
- **Deskripsi**: Mendefinisikan, menampilkan, atau menghapus alias perintah yang diekspansi sebelum eksekusi pipeline.

#### `true` / `false` / `test <expr>` / `[ <expr> ]`
- **Sintaks**: `true`, `false`, `test [!] <expr>`, `[ [!] <expr> ]`
- **Deskripsi**: Mengevaluasi status keluar (`0` untuk berhasil, `1` untuk gagal, `2` untuk kesalahan sintaks) untuk digunakan bersama `&&` / `||`. Mendukung pengujian file (`-e`, `-f`, `-d`, `-s`), pengujian string (`-z`, `-n`, `=`, `==`, `!=`), dan perbandingan bilangan bulat (`-eq`, `-ne`, `-lt`, `-le`, `-gt`, `-ge`).

#### `grep` / `head` / `tail` / `wc` / `sort` / `uniq` / `tee`
Semua filter membaca dari `[file]` atau stdin yang di-pipe (`|`, `<`):
- `grep [-i] [-v] [-n] [-c] <pattern> [file]`: Mencari baris (`-i` abaikan huruf besar/kecil, `-v` balik kecocokan, `-n` nomor baris, `-c` jumlah kecocokan).
- `head [-n N | -N] [file]`: Menampilkan `N` baris pertama (default `10`).
- `tail [-n N | -N] [file]`: Menampilkan `N` baris terakhir (default `10`).
- `wc [-l] [-w] [-c] [file]`: Menghitung baris (`-l`), kata (`-w`), dan byte (`-c`).
- `sort [-r] [-u] [file]`: Mengurutkan baris (`-r` terbalik, `-u` hapus duplikat).
- `uniq [-c] [-i] [file]`: Menggabungkan baris duplikat yang berdekatan (`-c` awalan jumlah, `-i` abaikan huruf besar/kecil).
- `tee [-a] <file>`: Menampilkan stdin dari pipe ke stdout sekaligus menulis (atau `-a` menambahkan) ke `<file>`.

---

### Perintah Jaringan

#### `ifconfig` / `netinfo`
- **Sintaks**: `ifconfig [eth0]` atau `ifconfig set <ip> <netmask> <gateway>`
- **Deskripsi**: Menampilkan statistik link/IP/MAC/lalu lintas `eth0` atau memperbarui konfigurasi jaringan statis (disimpan secara persisten ke `/etc/network.conf`).

#### `dhcp` / `dns <host>` / `nslookup <host>` / `ping <target>`
- **Sintaks**: `dhcp`, `dns <domain>`, `nslookup <domain>`, `ping <host_or_ip>`
- **Deskripsi**: Melakukan akuisisi sewa DHCP DORA, resolusi DNS pada port UDP 53, atau 4 paket ICMP Echo request dengan laporan RTT.

#### `arp [-a|-c]` / `netstat`
- **Sintaks**: `arp [-a|-c]`, `netstat`
- **Deskripsi**: Menampilkan/mengosongkan cache ARP (`-a`/`-c`) atau mencetak penghitung antarmuka, socket, dan protokol.

#### `curl <url>` / `fetch <url>` / `httpd [port]` / `nc [-u] <ip> <port>`
- **Sintaks**: `curl <url>`, `httpd [port]`, `nc [-u] <ip> <port>`
- **Deskripsi**: Mengambil konten HTTP melalui TCP, menjalankan server status HTTP tersemat (port default `80`), atau mengirimkan payload TCP/UDP (`-u`) mentah.

---

### Perangkat Keras & Driver Rust

Diimplementasikan di `rust/src/commands/drivers.rs` dan tersedia di shell fallback Ring 0 maupun `/bin/nsh` Ring 3 (melalui `SYS_KERNEL_EXEC`). Lihat [Driver Perangkat Rust](../drivers/README.md) untuk detail arsitektur.

#### `lspci`
- **Sintaks**: `lspci`
- **Deskripsi**: Menampilkan semua fungsi PCI yang ditemukan oleh `drivers::pci` beserta bus/slot/function, ID vendor:device, nama kelas, jalur IRQ, dan alamat dasar BAR0/BAR5.

#### `drivers`
- **Sintaks**: `drivers`
- **Deskripsi**: Menampilkan status inisialisasi (`[ACTIVE]` / `[ABSENT]`) untuk driver murni Rust `e1000`, `ahci`, dan `sb16` bersama backend jaringan yang sedang aktif (`e1000`, `rtl8139`, atau `none`).

#### `e1000`
- **Sintaks**: `e1000`
- **Deskripsi**: Menampilkan lokasi PCI Intel 8254x (`e1000`), basis MMIO BAR0, jalur IRQ, status link (`UP`/`DOWN`), alamat MAC, dan penghitung paket/byte RX/TX.

#### `ahci [info | read <drive_idx> <lba>]`
- **Sintaks**: `ahci`, `ahci info`, atau `ahci read <drive_idx> <lba>`
- **Deskripsi**: Menampilkan register controller AHCI (`ABAR`, versi, `CAP`, `PI`) dan drive SATA yang terdeteksi (port, string model, jumlah sektor, ukuran). Dengan `read`, melakukan pembacaan DMA 512-byte nyata (`READ DMA EXT`) dari indeks drive dan LBA yang ditentukan serta mencetak pratinjau hex 64-byte.

#### `sb16 [info | beep [freq_hz] [ms] | demo]`
- **Sintaks**: `sb16`, `sb16 info`, `sb16 beep [freq_hz] [ms]`, atau `sb16 demo`
- **Deskripsi**: Menampilkan versi DSP Sound Blaster 16, port I/O dasar, kanal IRQ/DMA, alamat buffer DMA `< 16 MiB`, dan jumlah IRQ. `beep` memutar nada gelombang segitiga yang dihasilkan (default: `440` Hz, `200` ms) melalui Kanal DMA 5 16-bit, dan `demo` memutar melodi 4 nada.

---

### Unified Rich-Canvas, Grafis & Utilitas

#### `canvas [subcommand]`
- **Sintaks**: `canvas [status|demo|on|off|palette|chart <k:v...>|hex <file> [off]|img <file.ppm>|clear]`
- **Deskripsi**: Mengendalikan dan mendemonstrasikan [Unified Rich-Canvas Terminal](rich-canvas.md) dengan pengukur TrueColor inline, diagram batang, sparkline gelombang, chip aksi yang dapat diklik, contoh warna, inspektor hex, dan rendering gambar Netpbm `P3`/`P6` PPM.

#### `hex <file> [offset]`
- **Sintaks**: `hex <file> [offset]`
- **Deskripsi**: Singkatan untuk `canvas hex <file> [offset]`. Merender kartu inspektor hex + ASCII 256-byte berkode warna dengan chip `[Prev]`, `[Next]`, dan `[Open in mway]` yang dapat diklik.

#### `mouse [test]` / `paint`
- **Sintaks**: `mouse [test]`, `paint`
- **Deskripsi**: Melaporkan koordinat/status tombol mouse PS/2, menjalankan uji penunjuk interaktif (`q`/`ESC` untuk keluar), atau membuka kanvas menggambar mouse.

#### `color <fg> <bg>` / `clear` / `echo [-n] <text>` / `calc <a op b>`
- **Sintaks**: `color <0..15> <0..15>`, `clear`, `echo [-n] <text...>`, `calc <num1> <+|-|*|/|%> <num2>`
- **Deskripsi**: Mengubah warna konsol, membersihkan layar, mencetak teks (tanpa baris baru di akhir dengan `-n`), atau mengevaluasi aritmetika bilangan bulat 32-bit.
