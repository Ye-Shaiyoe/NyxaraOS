; ==============================================================================
; Nyxara OS - Universal MBR Bootloader (LBA 64-sector chunk loader -> 0x200000)
; 16-bit Real Mode -> 32-bit Protected Mode Loader
; ==============================================================================

[BITS 16]
[ORG 0x7C00]

KERNEL_LOAD_ADDR equ 0x200000    ; Physical 2 MB (avoids 640K/EBDA/VGA/BIOS hole)
STAGING_SEG      equ 0x2000      ; 0x2000:0x0000 -> Physical 0x20000 (128 KB)
STAGING_ADDR     equ 0x20000
TOTAL_SECTORS    equ 2800        ; Up to 1400 KB (fits inside 1.44 MB image)
CHUNK_SECTORS    equ 64          ; 64 sectors = 32 KB per BIOS int 0x13 call

start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti

    mov [boot_drive], dl

    mov si, msg_boot
    call print_string_16

    call enable_a20
    call load_kernel_chunks
    call init_vbe

    cli
    lgdt [gdt_descriptor]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    jmp CODE_SEG:protected_mode_entry

print_string_16:
    pusha
.loop:
    lodsb
    test al, al
    jz .done
    mov ah, 0x0E
    xor bx, bx
    int 0x10
    jmp .loop
.done:
    popa
    ret

; ------------------------------------------------------------------------------
; LBA Chunk Loader: Reads 64-sector chunks to 0x20000 then copies to 0x200000+
; via temporary unreal mode (flat 4 GB DS/ES) so BIOS int 0x13 never overwrites
; EBDA/VGA/ROM and kernels > 550 KB load cleanly.
; ------------------------------------------------------------------------------
load_kernel_chunks:
    pusha
    mov word [sectors_remaining], TOTAL_SECTORS
    mov dword [dap_lba_low], 1
    mov dword [copy_dest], KERNEL_LOAD_ADDR
    lgdt [gdt_descriptor]

.chunk_loop:
    mov ax, [sectors_remaining]
    test ax, ax
    jle .load_done
    cmp ax, CHUNK_SECTORS
    jbe .count_ok
    mov ax, CHUNK_SECTORS
.count_ok:
    mov [dap_num_sectors], ax
    mov word [dap_segment], STAGING_SEG
    mov word [dap_offset], 0

    mov ah, 0x42
    mov dl, [boot_drive]
    mov si, disk_address_packet
    int 0x13
    jc .disk_error

    ; Copy chunk from 0x20000 to [copy_dest] using unreal mode DS/ES
    cli
    mov eax, cr0
    or al, 1
    mov cr0, eax
    mov bx, DATA_SEG
    mov ds, bx
    mov es, bx
    and al, 0xFE
    mov cr0, eax

    movzx ecx, word [dap_num_sectors]
    shl ecx, 7                  ; dwords = sectors * 128
    mov esi, STAGING_ADDR
    mov edi, [copy_dest]
    cld
    a32 rep movsd

    xor ax, ax
    mov ds, ax
    mov es, ax
    sti

    mov ax, [dap_num_sectors]
    sub [sectors_remaining], ax
    movzx eax, ax
    add [dap_lba_low], eax
    shl eax, 9                  ; bytes = sectors * 512
    add [copy_dest], eax
    jmp .chunk_loop

.disk_error:
    mov si, msg_disk_err
    call print_string_16
    hlt
    jmp $

.load_done:
    popa
    ret

; VBE Linear Framebuffer Setup
BOOT_INFO_ADDR equ 0x9000

init_vbe:
    pusha
    mov dword [BOOT_INFO_ADDR], 0
    mov byte [BOOT_INFO_ADDR + 15], 0

    mov cx, 0x143               ; 800x600x32
    call .try_mode
    jnc .done
    mov cx, 0x144               ; 1024x768x32 fallback
    call .try_mode
    jnc .done
    mov cx, 0x118               ; 1024x768x24/32 fallback
    call .try_mode
.done:
    popa
    ret

.try_mode:
    mov ax, 0x4F01
    mov di, 0x7E00
    int 0x10
    cmp ax, 0x004F
    jne .fail
    test byte [0x7E00], 0x80
    jz .fail

    mov bx, cx
    or bx, 0x4000
    mov ax, 0x4F02
    int 0x10
    cmp ax, 0x004F
    jne .fail

    mov dword [BOOT_INFO_ADDR], 0x414B5259
    mov eax, [0x7E00 + 40]
    mov [BOOT_INFO_ADDR + 4], eax
    mov ax, [0x7E00 + 18]
    mov [BOOT_INFO_ADDR + 8], ax
    mov ax, [0x7E00 + 20]
    mov [BOOT_INFO_ADDR + 10], ax
    mov ax, [0x7E00 + 16]
    mov [BOOT_INFO_ADDR + 12], ax
    mov al, [0x7E00 + 25]
    mov [BOOT_INFO_ADDR + 14], al
    mov byte [BOOT_INFO_ADDR + 15], 1
    clc
    ret
.fail:
    stc
    ret

enable_a20:
    in al, 0x92
    test al, 2
    jnz .done
    or al, 2
    and al, 0xFE
    out 0x92, al
.done:
    ret

gdt_start:
    dd 0x0, 0x0
gdt_code:
    dw 0xFFFF, 0x0000
    db 0x00, 10011010b, 11001111b, 0x00
gdt_data:
    dw 0xFFFF, 0x0000
    db 0x00, 10010010b, 11001111b, 0x00
gdt_end:

gdt_descriptor:
    dw gdt_end - gdt_start - 1
    dd gdt_start

CODE_SEG equ gdt_code - gdt_start
DATA_SEG equ gdt_data - gdt_start

[BITS 32]
protected_mode_entry:
    mov ax, DATA_SEG
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, 0x90000
    jmp KERNEL_LOAD_ADDR

align 4
disk_address_packet:
    db 0x10, 0x00
dap_num_sectors:
    dw CHUNK_SECTORS
dap_offset:
    dw 0x0000
dap_segment:
    dw STAGING_SEG
dap_lba_low:
    dd 1
dap_lba_high:
    dd 0

boot_drive:        db 0
sectors_remaining: dw 0
copy_dest:         dd 0

msg_boot:     db "[Nyxara] Booting Nyxara OS...", 13, 10, 0
msg_disk_err: db "[ERROR] Disk read error!", 13, 10, 0

times 510-($-$$) db 0
dw 0xAA55
