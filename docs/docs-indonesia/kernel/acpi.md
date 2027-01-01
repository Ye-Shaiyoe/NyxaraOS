# Subsistem ACPI & Penemuan Topologi Perangkat Keras

Subsistem Advanced Configuration and Power Interface (ACPI) berada di `kernel/acpi.c` dan `kernel/acpi.h`. Subsistem ini bertanggung jawab untuk menemukan topologi platform bare-metal, mendeteksi tata letak CPU multi-core melalui Multiple APIC Description Table (MADT), dan menyediakan manajemen daya tingkat perangkat keras (reboot dan shutdown), sebagai fondasi bagi perangkat keras laptop target seperti ThinkPad T480.

## Alur Kerja Penemuan

```
+-------------------------------------------------------------+
| EBDA (0x80000..0x9FFFF) or BIOS ROM Area (0x000E0000..0x000FFFFF) |
|                     Scan for "RSD PTR "                     |
+-------------------------------------------------------------+
                               |
                               v
+-------------------------------------------------------------+
|                 Validate 20-byte Checksum                   |
|                   Extract RSDT Pointer                      |
+-------------------------------------------------------------+
                               |
                               v
+-------------------------------------------------------------+
|                 Iterate SDT Tables in RSDT                  |
|    +-------------------------+   +-------------------------+|
|    |    "FACP" (FADT)        |   |    "APIC" (MADT)        ||
|    | - Reset Register        |   | - Local APIC Address    ||
|    | - PM1a/PM1b Control Blk |   | - CPU Cores & APIC IDs  ||
|    | - ACPI Reboot / S5 Off  |   | - I/O APIC Address/GSI  ||
|    +-------------------------+   +-------------------------+|
+-------------------------------------------------------------+
```

## Kontrak Struktur

### 1. Root System Description Pointer (`acpi_rsdp_t`)
Struktur RSDP ditemukan dengan memindai EBDA (alamat diambil dari BDA `0x040E`) dan jendela memori `0x000E0000` hingga `0x000FFFFF` pada batas kelipatan 16 byte.

```c
typedef struct {
    char     signature[8]; // "RSD PTR "
    uint8_t  checksum;
    char     oem_id[6];
    uint8_t  revision;
    uint32_t rsdt_addr;
    uint32_t length;
    uint64_t xsdt_addr;
    uint8_t  extended_checksum;
    uint8_t  reserved[3];
} __attribute__((packed)) acpi_rsdp_t;
```

### 2. Multiple APIC Description Table (`acpi_madt_t`)
MADT mengidentifikasi arsitektur interupsi modern yang menggantikan PIC 8259 legacy:
* Alamat fisik Local APIC (default `0xFEE00000`).
* Flag kompatibilitas dual-8259 legacy (`flags & 1`).
* Entri dengan panjang bervariasi:
  * **Type 0 (`acpi_madt_lapic_t`)**: Processor Local APIC. Mengidentifikasi core CPU yang aktif dan APIC ID perangkat kerasnya.
  * **Type 1 (`acpi_madt_ioapic_t`)**: Alamat pengendali I/O APIC (default `0xFEC00000`) dan basis GSI.
  * **Type 2 (`acpi_madt_iso_t`)**: Interrupt Source Overrides (misalnya memetakan timer ISA IRQ0 ke pin APIC).

### 3. Fixed ACPI Description Table (`acpi_fadt_t`)
FADT menyediakan register reset sistem dan blok manajemen daya:
* `reset_reg` (Generic Address Structure) & `reset_value`: Memicu reboot perangkat keras secara instan tanpa melewati pengendali BIOS/8042.
* `pm1a_cnt_blk` & `pm1b_cnt_blk`: Mengontrol transisi sleep sistem ACPI (S5 soft-off).

## API Kernel

| Fungsi | Deskripsi |
|---|---|
| `int acpi_init(void)` | Mencari RSDP, memvalidasi checksum RSDT, dan mengurai tabel FADT/MADT |
| `const acpi_info_t* acpi_get_info(void)` | Mengembalikan struktur status ACPI sistem |
| `uint32_t acpi_get_lapic_addr(void)` | Mengembalikan alamat basis fisik Local APIC |
| `uint32_t acpi_get_ioapic_addr(void)` | Mengembalikan alamat basis fisik I/O APIC |
| `uint32_t acpi_get_cpu_count(void)` | Mengembalikan jumlah core CPU logis yang aktif |
| `bool acpi_has_legacy_pic(void)` | Menunjukkan apakah PIC 8259 legacy tersedia pada board |
| `void acpi_reboot(void)` | Menjalankan reboot sistem melalui register reset ACPI (fallback: 8042/triple fault) |
| `void acpi_poweroff(void)` | Menjalankan transisi sleep S5 ACPI / mematikan daya |
