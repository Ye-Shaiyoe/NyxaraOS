# Global Descriptor Table (GDT) & Manajemen Interupsi

Nyxara OS menetapkan model memori datar standar melalui Global Descriptor Table (GDT) serta mengonfigurasi perutean exception CPU dan interupsi perangkat keras secara lengkap melalui Interrupt Descriptor Table (IDT) dan 8259 Programmable Interrupt Controller (PIC).

## Global Descriptor Table (GDT)

Konfigurasi GDT berada di `hal/gdt.c` dan `hal/gdt.h`. Tabel ini mendefinisikan 6 deskriptor segmen:

| Indeks | Selektor | Deskripsi | Base | Limit | Access Byte | Flags |
|---|---|---|---|---|---|---|
| 0 | `0x00` | Null Descriptor | `0x00000000` | `0x00000000` | `0x00` | `0x00` |
| 1 | `0x08` | Kernel Code (Ring 0) | `0x00000000` | `0xFFFFFFFF` | `0x9A` (Present, Ring 0, Code, Exec/Read) | `0xCF` (4KB gran, 32-bit) |
| 2 | `0x10` | Kernel Data (Ring 0) | `0x00000000` | `0xFFFFFFFF` | `0x92` (Present, Ring 0, Data, Read/Write) | `0xCF` (4KB gran, 32-bit) |
| 3 | `0x18` | User Code (Ring 3) | `0x00000000` | `0xFFFFFFFF` | `0xFA` (Present, Ring 3, Code, Exec/Read) | `0xCF` (4KB gran, 32-bit) |
| 4 | `0x20` | User Data (Ring 3) | `0x00000000` | `0xFFFFFFFF` | `0xF2` (Present, Ring 3, Data, Read/Write) | `0xCF` (4KB gran, 32-bit) |
| 5 | `0x28` | Task State Segment (TSS) | `&tss_entry` | `sizeof(tss) - 1` | `0x89` (Present, Ring 0, available 32-bit TSS) | `0x00` (Byte gran) |

### Task State Segment (TSS)
TSS menyimpan pointer stack kernel (`esp0` dan `ss0 = 0x10`) yang diperlukan untuk transisi privilese perangkat keras. Saat ini `gdt_init()` menginisialisasi `esp0` ke `0x00140000`; penjadwal (scheduler) belum memperbaruinya ke stack kernel per-task. Lihat [Proses, Penjadwalan, dan Ring 3](../kernel/processes.md) untuk prototipe saat ini dan keterbatasannya.

## Pemetaan Ulang PIC 8259

Secara default, BIOS IBM PC lawas menetapkan IRQ 0–7 ke vektor interupsi 8–15. Di Protected Mode, vektor 8–15 bertabrakan dengan exception perangkat keras CPU (misalnya, Vektor 8 adalah Double Fault, Vektor 13 adalah General Protection Fault).

`idt_init()` memetakan ulang PIC 8259 Master dan Slave:
- **Master PIC**: Dipetakan ulang dari `0x08..0x0F` ke vektor **32..39** (`0x20..0x27`).
- **Slave PIC**: Dipetakan ulang dari `0x70..0x77` ke vektor **40..47** (`0x28..0x2F`).

```c
// ICW1: Start initialization in cascade mode
outb(0x20, 0x11);
outb(0xA0, 0x11);

// ICW2: Vector offsets
outb(0x21, 0x20); // Master offset 32
outb(0xA1, 0x28); // Slave offset 40

// ICW3: Cascading wiring (Master IRQ 2 connected to Slave)
outb(0x21, 0x04);
outb(0xA1, 0x02);

// ICW4: 8086/88 mode
outb(0x21, 0x01);
outb(0xA1, 0x01);
```

## Interrupt Descriptor Table (IDT)

IDT terdiri dari 256 deskriptor berukuran 8 byte yang memetakan vektor CPU ke handler assembly:

```c
typedef struct {
    uint16_t base_low;   // Lower 16 bits of handler address
    uint16_t selector;   // Kernel code segment selector (0x08)
    uint8_t  always0;    // Reserved byte (always 0)
    uint8_t  flags;      // Type and attributes (P, DPL, Gate Type)
    uint16_t base_high;  // Upper 16 bits of handler address
} __attribute__((packed)) idt_entry_t;
```

### Konfigurasi Gate
- **Vektor 0–31 (Exception CPU)**: Dipasang dengan flag `0x8E` (Present, Ring 0, 32-bit Interrupt Gate).
- **Vektor 32–47 (IRQ Perangkat Keras)**: Dipasang dengan flag `0x8E`.
- **Vektor 128 (`0x80`, Syscall POSIX)**: Dipasang dengan flag `0xEE` (Present, Ring 3 DPL, 32-bit Trap Gate), memungkinkan aplikasi userland memicu system call tanpa pelanggaran privilese.

## Interrupt Service Routines (ISR & IRQ)

Dispatcher C di `hal/isr.c` menangani exception dan interupsi perangkat keras:

```c
typedef struct {
    uint32_t ds;
    uint32_t edi, esi, ebp, esp, ebx, edx, ecx, eax;
    uint32_t int_no, err_code;
    uint32_t eip, cs, eflags, useresp, ss;
} registers_t;
```

1. **Handler Exception CPU (`isr_handler`)**
   - Menangkap fault (Divide by Zero, Invalid Opcode, General Protection Fault, Page Fault).
   - Mencetak isi register (`EIP`, `EFLAGS`, `CS`, `EAX`..`EDI`, `CR2` untuk page fault) ke layar maupun port debug serial.
   - Menghentikan CPU jika crash di mode kernel tidak dapat dipulihkan.

2. **Dispatcher IRQ Perangkat Keras (`irq_handler`)**
   - Meneruskan interupsi ke fungsi callback khusus yang terdaftar (misalnya Timer, Keyboard, Mouse, Jaringan).
   - Mengirim End-of-Interrupt (EOI) ke Slave PIC (`outb(0xA0, 0x20)`) jika `int_no >= 40`.
   - Mengirim EOI ke Master PIC (`outb(0x20, 0x20)`).
