# Entry Point Kernel dan Stub Assembly

Assembly glue 32-bit pada `boot/kernel_entry.asm` berfungsi sebagai jembatan antara bootloader MBR 16-bit, Hardware Abstraction Layer C, dan subsistem interrupt perangkat keras CPU x86.

## Entry Point (`_start`)

Eksekusi tiba di `_start` pada alamat fisik `0x00010000` tepat setelah far jump MBR ke dalam Protected Mode:

```assembly
[BITS 32]
global _start

_start:
    mov ax, 0x10                    ; Segmen Data Kernel (0x10)
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    mov esp, 0x00140000             ; Inisialisasi Puncak Kernel Stack (stack 64 KB)

    ; Bersihkan bagian data yang belum diinisialisasi (.bss)
    mov edi, bss_start
    mov ecx, bss_end
    sub ecx, edi
    xor eax, eax
    cld
    rep stosb

    mov esp, 0x00140000             ; Jangkar ulang stack pointer setelah membersihkan BSS
```

### 1. Mengaktifkan FPU & SSE
Untuk mendukung operasi floating-point, akselerasi perangkat keras, dan code-generation kompiler modern tanpa menyebabkan fault Invalid Opcode (`#UD`) atau Device Not Available (`#NM`):

```assembly
    mov eax, cr0
    and eax, ~(1 << 2)              ; Bersihkan EM (Emulation)
    or eax, (1 << 1)                ; Atur MP (Monitor Coprocessor)
    mov cr0, eax

    mov eax, cr4
    or eax, (3 << 9)                ; Atur OSFXSR (bit 9) dan OSXMMEXCPT (bit 10)
    mov cr4, eax

    fninit                          ; Reset dan inisialisasi state FPU x87
```

### 2. Memanggil C Kernel Main
```assembly
    push 0x9000                     ; Push pointer ke struktur boot_info
    call kmain                      ; Alihkan kontrol ke kernel/kmain.c
    add esp, 4

.hang:
    cli
    hlt
    jmp .hang
```

## Fungsi Pembantu Assembly

### `load_gdt_asm`
Menerima pointer ke deskriptor GDT, menjalankan `lgdt`, dan melakukan far jump untuk memuat ulang `CS` dengan segment selector `0x08`:

```assembly
load_gdt_asm:
    mov eax, [esp + 4]
    lgdt [eax]
    jmp 0x08:.reload_cs
.reload_cs:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    ret
```

### `load_idt_asm`
Menerima pointer ke deskriptor IDT dan menjalankan instruksi `lidt`:
```assembly
load_idt_asm:
    mov eax, [esp + 4]
    lidt [eax]
    ret
```

### `tss_flush_asm`
Memuat Task Register (TR) dengan selector `0x28` (deskriptor TSS dalam GDT):
```assembly
tss_flush_asm:
    mov ax, 0x28
    ltr ax
    ret
```

## Trampoline Interrupt & Exception

x86 mendorong jumlah data yang berbeda ke stack bergantung pada apakah sebuah exception menghasilkan kode error perangkat keras:
- **Exception tanpa Kode Error** (0–7, 9, 15–20, 28–31): Melakukan push kode error dummy `0` untuk meratakan stack frame.
- **Exception dengan Kode Error** (8, 10–14, 21, 29, 30): CPU secara otomatis melakukan push kode error.

### Stub ISR Umum (`isr_common_stub`)
```assembly
isr_common_stub:
    pusha                           ; Push EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI
    mov ax, ds
    push eax                        ; Simpan segmen data

    mov ax, 0x10                    ; Muat segmen data kernel
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax

    push esp                        ; Kirim pointer ke struct Registers sebagai argumen
    call isr_handler
    add esp, 4

    pop eax                         ; Pulihkan segmen data asli
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax

    popa                            ; Pulihkan general-purpose register
    add esp, 8                      ; Bersihkan kode error dan nomor interrupt
    iret                            ; Kembali dari interrupt
```

### Trampoline IRQ Perangkat Keras (`irq_common_stub`)
Untuk IRQ 0 hingga 15, stub mendorong `0` (kode error dummy) dan nomor vektor yang telah di-remap (`32` hingga `47`), menyimpan konteks CPU, memanggil C `irq_handler`, serta menangani pensinyalan End-of-Interrupt (EOI) ke PIC 8259.

### Trampoline Syscall (`isr128`)
`isr128` mengaitkan vektor 128 (`0x80`). Ketika thread pengguna atau kernel mengeksekusi `int 0x80`, CPU beralih ke mode supervisor, menyusun frame `Registers`, dan memanggil dispatcher system call Rust yang telah terdaftar.
