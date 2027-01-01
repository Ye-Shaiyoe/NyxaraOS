# Editor Teks Layar Penuh (`mway`)

Nyxara OS dilengkapi editor teks modal layar penuh terintegrasi bernama **`mway`** (`rust/src/editor.rs`). Editor ini menyediakan penyuntingan file interaktif di dalam konsol tanpa memerlukan dependensi eksternal atau utilitas userland.

## Membuka Editor

Dari shell Nyxara, jalankan:
```bash
mway <filename>
```
- Jika file sudah ada di Virtual File System (VFS), isinya akan dimuat ke dalam buffer editor.
- Jika file belum ada, buffer kosong baru akan dibuat dengan nama file tersebut.

## Tata Letak Tampilan

Editor membagi layar terminal standar 80x25 menjadi dua zona berbeda:

```
+------------------------------------------------------------------------------+
| Row 0..22: Text Editing Canvas (80 columns x 23 lines visible)               |
|            - Supports horizontal line wrapping / truncation                  |
|            - Vertical scrolling as cursor reaches screen top/bottom          |
|                                                                              |
+------------------------------------------------------------------------------+
| Row 23:    Separator Line                                                    |
+------------------------------------------------------------------------------+
| Row 24:    Status Bar (White text on Blue background)                        |
|            mway: [filename] [*] | Ln 1, Col 1 | ^S Save  ^Q Exit             |
+------------------------------------------------------------------------------+
```

## Arsitektur Buffer

Buffer editor direpresentasikan di `rust/src/editor.rs` sebagai:

```rust
pub struct Editor {
    lines: Vec<Vec<u8>>,      // Koleksi dinamis vektor byte ASCII
    cursor_row: usize,        // Indeks baris aktif di buffer (berbasis 0)
    cursor_col: usize,        // Offset karakter aktif di dalam baris saat ini
    scroll_row: usize,        // Indeks baris paling atas yang terlihat
    filename: String,         // Path file VFS target
    modified: bool,           // Menandai perubahan buffer yang belum disimpan
}
```

## Pintasan Keyboard & Navigasi

| Tombol / Kombinasi | Aksi | Deskripsi |
|---|---|---|
| **`Up / Down Arrow`** | Navigasi Baris | Memindahkan kursor secara vertikal, secara otomatis menyesuaikan posisi kolom |
| **`Left / Right Arrow`** | Navigasi Karakter | Memindahkan kursor secara horizontal di dalam baris |
| **`Home` / `Ctrl + A`** | Awal Baris | Memindahkan kursor ke karakter pertama pada baris saat ini |
| **`End` / `Ctrl + E`** | Akhir Baris | Memindahkan kursor ke akhir baris saat ini |
| **`Page Up`** | Page Up | Menggulir tampilan editor ke atas sebanyak 20 baris |
| **`Page Down`** | Page Down | Menggulir tampilan editor ke bawah sebanyak 20 baris |
| **`Enter` / `Return`** | Pisah Baris | Menyisipkan baris baru, membagi baris saat ini pada posisi kursor menjadi dua |
| **`Backspace`** | Hapus Mundur | Menghapus karakter sebelum kursor; menggabungkan baris jika berada di kolom 0 |
| **`Delete`** | Hapus Maju | Menghapus karakter di bawah kursor; menggabungkan baris berikutnya jika di akhir baris |
| **`Tab`** | Sisipkan Tab | Menyisipkan 4 spasi pada baris saat ini |
| **`Ctrl + K`** | Hapus hingga Akhir | Menghapus teks dari posisi kursor hingga akhir baris saat ini |
| **`Ctrl + S`** | **Simpan File** | Menyimpan buffer aktif ke VFS (`vfs::write_file`) dan menghapus flag modified |
| **`Ctrl + Q`** | **Keluar Editor** | Kembali ke prompt shell Nyxara |

## Persistensi VFS

Saat `Ctrl+S` ditekan:
1. Editor menggabungkan seluruh baris di `self.lines`, dipisahkan oleh byte baris baru Unix standar (`\n`).
2. Memanggil `crate::vfs::write_file(&self.filename, &content)`.
3. Mengatur `self.modified = false` dan memperbarui bilah status dengan `[Saved]`.
