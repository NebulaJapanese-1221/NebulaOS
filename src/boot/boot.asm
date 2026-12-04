section .multiboot align=8
header_start:
    dd 0xE85250D6
    dd 0
    dd header_end - header_start
    dd -(0xE85250D6 + (header_end - header_start))
    dw 5
    dw 0
    dd 20
    dd 800
    dd 600
    dd 32
    align 8
    dw 0
    dw 0
    dd 8
header_end:

section .bss align=4096
align 16
stack_bottom:
    resb 16384
stack_top:

align 4096
pml4:
    resb 4096
page_directory_pointer:
    resb 4096
page_directories:
    resb 16384

align 4
boot_magic:
    resd 1
boot_info:
    resd 1

section .text.boot
bits 32
global _start
extern kernel_main

_start:
    cli
    mov [boot_magic], eax
    mov [boot_info], ebx
    mov esp, stack_top

    mov edi, page_directory_pointer
    mov eax, page_directories
    mov ecx, 4
.map_directory:
    mov [edi], eax
    or dword [edi], 0x3
    mov dword [edi + 4], 0
    add eax, 4096
    add edi, 8
    loop .map_directory

    mov eax, page_directory_pointer
    or eax, 0x3
    mov [pml4], eax
    mov dword [pml4 + 4], 0

    mov edi, page_directories
    mov ecx, 2048
    mov eax, 0x83
.map_page:
    mov [edi], eax
    mov dword [edi + 4], 0
    add eax, 0x200000
    add edi, 8
    loop .map_page

    mov eax, cr4
    or eax, 1 << 5
    mov cr4, eax

    mov eax, pml4
    mov cr3, eax

    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 << 8
    wrmsr

    mov eax, cr0
    or eax, 1 << 31
    mov cr0, eax

    lgdt [gdt64_pointer]
    jmp 0x08:long_mode_start

bits 64
long_mode_start:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    xor eax, eax
    mov fs, ax
    mov gs, ax

    mov rsp, stack_top
    and rsp, -16
    mov edi, dword [rel boot_magic]
    mov esi, dword [rel boot_info]
    call kernel_main

.halt:
    cli
    hlt
    jmp .halt

align 8
gdt64:
    dq 0
    dq 0x00AF9A000000FFFF
    dq 0x00CF92000000FFFF
gdt64_end:
gdt64_pointer:
    dw gdt64_end - gdt64 - 1
    dd gdt64
