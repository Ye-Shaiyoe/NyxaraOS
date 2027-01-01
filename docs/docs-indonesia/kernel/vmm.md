# Virtual Memory Manager (VMM) & Paging x86

Virtual Memory Manager (`rust/src/vmm.rs`) mengimplementasikan paging x86 dua tingkat, ruang alamat per proses, fork copy-on-write, validasi memori user, dan demand paging melalui eksepsi CPU 14.

## Translasi Halaman Dua Tingkat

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

Struktur paging inti berada di atas 1 MB:
- `0x00100000` (`PAGE_DIR_PHYS`): page directory kernel (4 KB).
- `0x00101000` (`LFB_TABLE_PHYS`): page table linear framebuffer.
- `0x00110000` (`IDENT_TABLES_PHYS`): 16 page table identitas (64 MB).

## Peta Identitas Kernel & Demand Paging

- `0x00000000..0x03FFFFFF` dipetakan secara identitas khusus supervisor (`PAGE_PRESENT | PAGE_WRITABLE`, tanpa `PAGE_USER`) dengan halaman 0 dibiarkan tidak terpetakan sebagai null guard.
- Linear framebuffer VBE dipetakan tanpa cache (uncached) pada slot 4 MB-nya.
- `0xC0000000..0xC1000000` adalah zona demand-paging supervisor: fault non-present mengalokasikan dan menolkan sebuah frame lalu memetakannya sebagai writable.
- `CR0` mengaktifkan paging dan write-protect (`PG | WP`), sehingga penulisan supervisor ke pemetaan read-only akan memicu fault (penting untuk COW).

## Ruang Alamat Per Proses

Entri PD `16..768` (`0x04000000..0xC0000000`) adalah ruang user; entri kernel dibagi bersama di seluruh direktori. API:

- `map_page_in(pd, virt, phys, flags)` / `get_phys_addr_in(pd, virt)` — memetakan/menerjemahkan direktori sembarang; invalidasi TLB dilewati untuk direktori yang tidak aktif.
- `clone_kernel_directory()` — mengalokasikan direktori yang hanya berisi pemetaan kernel.
- `clone_directory_cow(src_pd)` — kloning fork: mengalokasikan page directory/table baru untuk rentang user, berbagi entri kernel, dan berbagi frame data user.
- `free_user_space(pd)` — melepaskan page table user dan menurunkan satu referensi PMM untuk setiap frame user yang dipetakan; pemanggil membebaskan frame direktori.
- `switch_directory(pd)` — memuat ulang CR3 saat direktori aktif berubah.

### Fork Copy-on-Write

`PAGE_COW` adalah bit perangkat lunak PTE 9 (`1 << 9`). Selama `clone_directory_cow()`:

1. Setiap frame halaman user yang ada (present) dipertahankan (`pmm::retain_frame`, menaikkan jumlah referensinya).
2. PTE user yang terpetakan writable diubah menjadi read-only (`PAGE_WRITABLE` dibersihkan) dan ditandai `PAGE_COW` baik pada page table sumber maupun kloning; page table baru bersifat privat per direktori.
3. CR3 dimuat ulang sehingga entri TLB writable yang usang untuk induk dibersihkan (flush).

Ketika penulisan Ring 3 mengalami fault pada halaman user yang ada (present) dan dicoba untuk ditulis, `page_fault_handler` memanggil `cow_break_page_in()`: fungsi mengalokasikan frame baru, menyalin halaman lama, memasang PTE writable tanpa `PAGE_COW`, menurunkan referensi frame lama (`pmm::free_frame`), menginvalidasi entri TLB, dan mengulang instruksi. Penulisan kernel melalui `translate_user_byte_in(pd, addr, true)` / `translate_user_byte(addr, true)` juga mendeteksi pemetaan COW dan memecahnya secara proaktif sehingga penulisan supervisor tidak pernah memicu fault COW user.

### Translasi dan Validasi Pointer User

- `translate_user_byte_in(pd, virt, writable)` memberlakukan rentang `USER_SPACE_START..USER_SPACE_END`, memastikan PDE dan PTE memiliki `PAGE_PRESENT | PAGE_USER`, memverifikasi kelayakan tulis (memecah COW saat `writable` bernilai true), dan mengembalikan alamat byte fisik.
- `translate_user_byte` menggunakan direktori aktif.
- `validate_user_buffer(ptr, len, writable)` memeriksa `[ptr, ptr + len)` terhadap overflow dan memvalidasi setiap halaman yang tercakup; validasi writable memecah pemetaan COW yang disentuhnya.

## Handler Page Fault (`page_fault_handler`)

Menangani:
1. Fault supervisor non-present di zona demand-paging dengan mengalokasikan/memetakan frame writable berisi nol.
2. Fault tulis user present pada halaman `PAGE_COW` dengan menyalin frame (`cow_break_page_in`) dan mengulang instruksi.
3. Fault **Ring 3 (user)** yang tidak tertangani melalui **isolasi fault**: mencatat ke log dan mencetak `[SEGFAULT] PID <pid> terminated (CR2=..., EIP=..., <reason>)` lalu menghentikan hanya proses yang bermasalah (`process::exit_current(139)`), menjaga kernel dan `/bin/nsh` tetap hidup.
4. Fault **Ring 0 (supervisor)** yang tidak tertangani: dump register diagnostik dan halt.

## Verifikasi Otomatis

Saat boot, `vmm::test_vmm()` memeriksa pemetaan identitas, null guard, alokasi/pembacaan ulang demand-page di `0xC0002000`, pemetaan/pelepasan manual, dan validasi pointer user. Counter runtime mengekspos `demand_page_fault_count()` dan `cow_fault_count()`. Perintah userland `run demo alpha beta` menguji global COW, nilai stack, dan penulisan syscall kernel ke buffer COW.
