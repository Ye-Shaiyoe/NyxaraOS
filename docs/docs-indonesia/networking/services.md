# Layanan Jaringan & Layer Aplikasi

Nyxara OS menyediakan serangkaian layanan jaringan dan utilitas diagnostik bagi pengguna, termasuk penyewaan IP dinamis (DHCP), resolusi nama domain (DNS), klien HTTP (`curl`), server web tersemat (`httpd`), dan transmisi payload bebas melalui Netcat (`nc`).

## 1. Dynamic Host Configuration Protocol (DHCP)

Klien DHCP (`rust/src/net/dhcp.rs`) mengimplementasikan siklus hidup 4 langkah DORA melalui port UDP 67 (Server) dan 68 (Klien).

### Siklus Hidup DORA
1. **Discover**: Klien menyiarkan (broadcast) paket DHCP Discover ke `255.255.255.255:67` dengan alamat MAC dan ID transaksi (`xid`).
2. **Offer**: Server DHCP membalas dengan usulan alamat IP (`yiaddr`), pengenal server, dan opsi gateway.
3. **Request**: Klien menyiarkan DHCP Request untuk secara resmi meminta alamat IP yang ditawarkan.
4. **Acknowledge (ACK)**: Server mengonfirmasi durasi sewa (lease) dan konfigurasi jaringan.

### Opsi DHCP yang Didukung
- Magic Cookie: `99, 130, 83, 99` (`0x63825363`).
- **Opsi 1**: Subnet Mask.
- **Opsi 3**: Default Router / Gateway.
- **Opsi 6**: Domain Name Server (DNS).
- **Opsi 51**: IP Address Lease Time (detik).
- **Opsi 53**: DHCP Message Type (1=Discover, 2=Offer, 3=Request, 5=Ack).

Dijalankan melalui perintah shell: `dhcp`.

## 2. Resolver Domain Name System (DNS)

Klien DNS (`rust/src/net/dns.rs`) menerjemahkan nama domain yang mudah dibaca manusia menjadi alamat IPv4 32-bit melalui port UDP 53.

### Pembuatan Kueri
1. Membuat Header DNS 12-byte dengan Recursion Desired (`RD = 1`).
2. Mengodekan nama kueri sebagai label berawalan panjang (mis. `example.com` $\rightarrow$ `\x07example\x03com\x00`).
3. Menambahkan Query Type `A` (`0x0001`) dan Query Class `IN` (`0x0001`).
4. Mengirimkan datagram ke nameserver yang dikonfigurasi (dari `/etc/resolv.conf`).

### Penguraian Respons
- Menguraikan resource record jawaban, termasuk menangani kompresi pointer DNS (awalan `0xC0`).
- Mengekstrak dan mengembalikan alamat IPv4 4-byte Type A valid yang pertama.
- Dijalankan melalui perintah shell: `dns <hostname>` atau `nslookup <hostname>`.

## 3. Klien HTTP (`curl` / `fetch`)

Diimplementasikan di `rust/src/net/http.rs`:
- Menguraikan skema URL (`http://<host>[:port]/path`).
- Memanggil resolver DNS secara otomatis jika host berupa nama domain.
- Membuka koneksi TCP ke port target (default 80).
- Mengirimkan permintaan HTTP/1.1 yang sesuai RFC:
  ```http
  GET /path HTTP/1.1
  Host: example.com
  User-Agent: Nyxara/2.0 (x86; no_std)
  Connection: close
  Accept: */*
  ```
- Mengumpulkan segmen respons, memisahkan baris status, header, dan body, lalu mencetak output ke konsol.
- Dijalankan melalui perintah shell: `curl <url>`.

## 4. Server Web Tersemat (`httpd`)

Nyxara menyertakan server HTTP bawaan yang mendengarkan pada port 80 (atau port yang ditentukan pengguna):
- Menerima permintaan koneksi TCP masuk dari peramban web atau alat eksternal.
- Menguraikan permintaan HTTP `GET` yang masuk.
- Merender secara dinamis respons dasbor sistem yang berisi:
  - Uptime sistem dan timestamp RTC saat ini.
  - Penggunaan memori fisik (frame PMM kosong vs terpakai).
  - Statistik heap kernel.
  - Penghitung paket antarmuka jaringan.
- Mengirimkan header HTTP (`HTTP/1.1 200 OK`, `Content-Type: text/html`) diikuti HTML, lalu memulai penutupan koneksi TCP secara teratur (graceful teardown).
- Dijalankan melalui perintah shell: `httpd [port]`.

## 5. Utilitas Jaringan Mentah (`nc` / Netcat)

Memungkinkan transmisi socket secara bebas:
- `nc <ip> <port>`: Membuka koneksi TCP, mengirimkan payload teks, dan mencetak balasan server.
- `nc -u <ip> <port>`: Mengirimkan datagram UDP mentah ke host target.
