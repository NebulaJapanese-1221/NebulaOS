; Multiboot2 entry point. GRUB enters in 32-bit protected mode.

[bits 32]

section .multiboot2_header align=8
header_start:
    dd 0xE85250D6
    dd 0
    dd header_end - header_start
    dd -(0xE85250D6 + (header_end - header_start))

    ; Ask GRUB for any RGB framebuffer mode at 32 bits per pixel.
    dw 5
    dw 0
    dd 20
    dd 0
    dd 0
    dd 32
    dd 0

    dw 0
    dw 0
    dd 8
header_end:

section .text
global _start
extern kernel_main

_start:
    cli
    mov esi, ebx
    lgdt [gdt32.pointer]
    jmp 0x08:.protected_mode

.protected_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov esp, 0x90000
    cld

    ; Clear the PML4, PDPT, and four page directories.
    mov edi, 0x20000
    xor eax, eax
    mov ecx, 6144
    rep stosd

    mov dword [0x20000], 0x21003
    mov dword [0x21000], 0x22003
    mov dword [0x21008], 0x23003
    mov dword [0x21010], 0x24003
    mov dword [0x21018], 0x25003

    ; Identity-map the first 4 GiB using 2 MiB pages.
    mov edi, 0x22000
    mov eax, 0x83
    mov ecx, 2048
.map_pages:
    mov dword [edi], eax
    add edi, 8
    add eax, 0x200000
    loop .map_pages

    mov eax, cr4
    or eax, (1 << 5) | (1 << 9) | (1 << 10)
    mov cr4, eax

    mov eax, 0x20000
    mov cr3, eax

    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 << 8
    wrmsr

    mov eax, cr0
    and eax, ~(1 << 2 | 1 << 3)
    or eax, (1 << 31) | (1 << 1) | (1 << 5)
    mov cr0, eax

    jmp 0x18:.long_mode

[bits 64]
.long_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov rsp, 0x90000
    xor rbp, rbp
    mov edi, esi
    call kernel_main

.halt:
    cli
    hlt
    jmp .halt

gdt32:
    dq 0
    dq 0x00CF9A000000FFFF
    dq 0x00CF92000000FFFF
    dq 0x00AF9A000000FFFF
gdt32.end:

gdt32.pointer:
    dw gdt32.end - gdt32 - 1
    dd gdt32
