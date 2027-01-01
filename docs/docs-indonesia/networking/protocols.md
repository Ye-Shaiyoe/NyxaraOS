# Protokol Jaringan (L2 hingga L4)

Nyxara OS menyertakan implementasi protokol bawaan (native) yang mencakup Link Layer (Ethernet II), Address Resolution Protocol (ARP), Internet Protocol (IPv4), Internet Control Message Protocol (ICMP), User Datagram Protocol (UDP), dan Transmission Control Protocol (TCP).

## 1. Framing Ethernet II (`ethernet.rs`)

Frame Ethernet membungkus seluruh lalu lintas jaringan pada link-layer:

```
+-------------------+-------------------+-------------------+-------------------------+
| Dest MAC (6 B)    | Source MAC (6 B)  | EtherType (2 B)   | Payload (46 - 1500 B)   |
+-------------------+-------------------+-------------------+-------------------------+
```

- **Broadcast MAC**: `FF:FF:FF:FF:FF:FF`.
- **EtherType yang Didukung**:
  - `0x0806`: Address Resolution Protocol (ARP).
  - `0x0800`: Internet Protocol Version 4 (IPv4).

## 2. Address Resolution Protocol (`arp.rs`)

ARP memetakan alamat IPv4 32-bit ke alamat Ethernet MAC 48-bit.

### Tata Letak Header ARP
- **Hardware Type**: `0x0001` (Ethernet).
- **Protocol Type**: `0x0800` (IPv4).
- **Hardware & Protocol Length**: `6` (MAC) dan `4` (IPv4).
- **Opcode**: `1` untuk ARP Request, `2` untuk ARP Reply.

### Cache ARP Dinamis
- Menyimpan tabel entri `(Ipv4Address, MacAddress, timestamp)`.
- `arp::resolve(ip, timeout_ms)`: Memeriksa cache terlebih dahulu. Jika belum ada, menyiarkan (broadcast) ARP Request (`Who has X.X.X.X? Tell Y.Y.Y.Y`) dan melakukan polling hingga ARP Reply diterima atau waktu tunggu (timeout) habis.
- Dapat diperiksa di shell menggunakan `arp -a` dan dikosongkan melalui `arp -c`.

## 3. Internet Protocol Version 4 (`ipv4.rs`)

IPv4 menyediakan pengalamatan paket, perutean (routing), dan validasi checksum header.

### Field Header
```
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|Version|  IHL  |Type of Service|          Total Length         |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|         Identification        |Flags|      Fragment Offset    |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|  Time to Live |    Protocol   |        Header Checksum        |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                       Source IPv4 Address                     |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                    Destination IPv4 Address                   |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

- **Checksum**: Penjumlahan komplemen satu 16-bit standar atas kata (word) 16-bit.
- **Perutean Subnet (`route_destination`)**:
  - Membandingkan `(target_ip & netmask) == (host_ip & netmask)`.
  - Jika target berada pada subnet lokal: dirutekan langsung ke `target_ip`.
  - Jika target berada di luar subnet: dirutekan ke `gateway_ip`.

## 4. Internet Control Message Protocol (`icmp.rs`)

Menyediakan diagnostik keterjangkauan jaringan yang digunakan oleh utilitas `ping`:
- **Echo Request**: Type `8`, Code `0`. Berisi Identifier, Sequence Number, dan payload.
- **Echo Reply**: Type `0`, Code `0`. Mencocokkan Identifier dan Sequence Number.
- **Perhitungan RTT**: Mengukur waktu tempuh pulang-pergi (round-trip) dalam milidetik melalui `timer_get_uptime_ms()`.

## 5. User Datagram Protocol (`udp.rs`)

Protokol transpor ringan tanpa koneksi (connectionless) yang menyediakan multiplexing port:
- **Header**: Source Port (16-bit), Destination Port (16-bit), Length (16-bit), Checksum (16-bit).
- **Checksum Pseudo-Header**: Menghitung checksum atas Source IP, Dest IP, Protocol (`17`), UDP Length, serta Header/Payload UDP.
- Digunakan oleh DHCP (Port 67/68) dan DNS (Port 53).

## 6. Transmission Control Protocol (`tcp.rs`)

Nyxara memiliki mesin TCP mandiri yang mengimplementasikan streaming andal berbasis koneksi (connection-oriented).

### Bitmask Flag
- `TCP_FIN` (`0x01`): Pemutusan koneksi (teardown).
- `TCP_SYN` (`0x02`): Sinkronisasi nomor urut (sequence number).
- `TCP_RST` (`0x04`): Reset koneksi.
- `TCP_PSH` (`0x08`): Dorong (push) data ke aplikasi.
- `TCP_ACK` (`0x10`): Field acknowledgment valid.

### Siklus Hidup State Machine
```
[Closed] ---> Send SYN ---> [SynSent]
                                |
                    Receive SYN-ACK, Send ACK
                                |
                                v
                        [Established]  <== Data Transfer
                                |
                 Send FIN / Receive FIN-ACK
                                |
                                v
                           [FinWait1]
                                |
                            [TimeWait] ---> [Closed]
```

- **3-Way Handshake**: Mengelola Initial Sequence Number (ISN) acak, menegosiasikan parameter koneksi, dan memvalidasi ACK dari server.
- **Pertukaran Data Andal**: Melacak penghitung `seq` dan `ack` secara otomatis, serta mengirimkan acknowledgment atas segmen data yang masuk.
- **Socket Aktif dan Pasif**: Mendukung koneksi klien keluar (`curl`) maupun socket pendengar (listening socket) masuk (`httpd`).
