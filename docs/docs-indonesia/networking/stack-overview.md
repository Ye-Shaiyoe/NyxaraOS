# Arsitektur Stack Jaringan

Nyxara OS mengimplementasikan stack jaringan TCP/IP lengkap tanpa dependensi yang ditulis dalam Rust freestanding (`rust/src/net/`). Stack ini mendukung backend perangkat keras ganda: driver **Intel E1000** murni Rust (`drivers/e1000.rs`, diprioritaskan saat terdeteksi) dan driver **Realtek RTL8139** berbasis C (`hal/rtl8139.c`, fallback).

## Model Berlapis

```
+-----------------------------------------------------------------+
|                       Application Layer                         |
|     DHCP Client | DNS Resolver | HTTP Client (curl) | httpd     |
+-----------------------------------------------------------------+
                                |
+-----------------------------------------------------------------+
|                       Transport Layer                           |
|       TCP (State Machine, 3-Way Handshake)    |     UDP         |
+-----------------------------------------------------------------+
                                |
+-----------------------------------------------------------------+
|                       Internet Layer                            |
|       IPv4 (Routing & Checksums)              |     ICMP        |
+-----------------------------------------------------------------+
                                |
+-----------------------------------------------------------------+
|                      Link / Driver Layer                        |
|       Ethernet II Framing                     |     ARP Cache   |
+-----------------------------------------------------------------+
                                |
+-----------------------------------------------------------------+
|   Hardware Layer (drivers/e1000.rs or hal/rtl8139.c via FFI)    |
+-----------------------------------------------------------------+
```

## Pemilihan Backend Perangkat Keras

`rust/src/net/mod.rs` memeriksa `drivers::e1000::is_active()` terlebih dahulu dan beralih ke `rtl8139_is_active()` saat tidak ada controller E1000 yang terdeteksi. Panggil `net::active_driver_name()` untuk mengetahui backend yang sedang aktif (`"e1000"`, `"rtl8139"`, atau `"none"`).

Untuk fallback RTL8139, subsistem jaringan Rust menggunakan binding C FFI eksplisit:

```rust
extern "C" {
    pub fn rtl8139_is_active() -> i32;
    pub fn rtl8139_get_mac(mac_out: *mut u8) -> i32;
    pub fn rtl8139_send_packet(data: *const u8, len: u32) -> i32;
    pub fn rtl8139_receive_packet(buf: *mut u8, max_len: u32) -> i32;
    pub fn rtl8139_get_stats(rx_pkts: *mut u32, tx_pkts: *mut u32,
                             rx_bytes: *mut u32, tx_bytes: *mut u32);
    pub fn timer_get_uptime_ms() -> u32;
}
```

## Konfigurasi Jaringan (`NetConfig`)

Pengaturan antarmuka untuk `eth0` dibungkus dalam `NetConfig`:

```rust
pub struct NetConfig {
    pub mac: MacAddress,          // Alamat fisik Ethernet 6-byte
    pub ip: Ipv4Address,          // Alamat host IPv4 4-byte
    pub netmask: Ipv4Address,     // Subnet mask (mis. 255.255.255.0)
    pub gateway: Ipv4Address,     // Gateway default (mis. 10.0.2.2)
    pub dns: Ipv4Address,         // Nameserver DNS (mis. 10.0.2.3)
    pub is_up: bool,              // Status link antarmuka
}
```

### Persistensi Konfigurasi di VFS
Saat boot, `net::init()` memeriksa keberadaan `/etc/network.conf` di dalam VFS:
- Jika ada, parameter (`IP`, `NETMASK`, `GATEWAY`, `DNS`) diuraikan dan diterapkan.
- Jika tidak ada, nilai default yang sesuai dengan QEMU User Networking standar (`10.0.2.15/24`, Gateway `10.0.2.2`, DNS `10.0.2.3`) dikonfigurasi dan ditulis ke `/etc/network.conf` serta `/etc/resolv.conf`.

## Loop Polling dan Dispatch Paket

Nyxara memproses paket masuk melalui `net::poll_incoming()`:

1. **Pengambilan dari Perangkat Keras**: `e1000::receive_packet()` (saat aktif) atau `rtl8139_receive_packet()` mengambil frame mentah dari ring buffer NIC yang aktif.
2. **Penguraian Frame**: `ethernet::parse_frame()` memvalidasi ukuran frame minimum (14 byte) dan mengekstrak `dst_mac`, `src_mac`, serta `ethertype`.
3. **Demultiplexing Protokol**:
   - `ETHERTYPE_ARP` (`0x0806`): Diteruskan ke `arp::handle_packet()`. Memperbarui cache tabel ARP lokal dan membalas permintaan ARP yang menargetkan `cfg.ip`.
   - `ETHERTYPE_IPV4` (`0x0800`): Diteruskan ke `ipv4::handle_packet()`. Memverifikasi checksum, memeriksa alamat tujuan, dan merutekan berdasarkan field protokol IP (`1` untuk ICMP, `6` untuk TCP, `17` untuk UDP).
