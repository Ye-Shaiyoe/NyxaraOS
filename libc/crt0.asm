[BITS 32]

section .text
global _start
extern __libc_start

_start:
    xor ebp, ebp
    cld
    mov eax, [esp]
    lea edx, [esp + 4]
    lea ecx, [edx + eax * 4 + 4]
    and esp, 0xFFFFFFF0
    sub esp, 4
    push ecx
    push edx
    push eax
    call __libc_start
.hang:
    jmp .hang
