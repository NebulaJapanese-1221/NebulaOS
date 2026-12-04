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
global boot_pml4
boot_pml4:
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
extern kernel_exception_dispatch
global exception_stub_table
global exception_tss_descriptor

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
    mov [boot_pml4], eax
    mov dword [boot_pml4 + 4], 0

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

    mov eax, boot_pml4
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
exception_tss_descriptor:
    dq 0
    dq 0
gdt64_end:
gdt64_pointer:
    dw gdt64_end - gdt64 - 1
    dd gdt64

%macro EXCEPTION_NO_ERROR 1
global exception_stub_%1
exception_stub_%1:
    push qword 0
    push qword %1
    jmp exception_common
%endmacro

%macro EXCEPTION_ERROR 1
global exception_stub_%1
exception_stub_%1:
    push qword %1
    jmp exception_common
%endmacro

bits 64
EXCEPTION_NO_ERROR 0
EXCEPTION_NO_ERROR 1
EXCEPTION_NO_ERROR 2
EXCEPTION_NO_ERROR 3
EXCEPTION_NO_ERROR 4
EXCEPTION_NO_ERROR 5
EXCEPTION_NO_ERROR 6
EXCEPTION_NO_ERROR 7
EXCEPTION_ERROR 8
EXCEPTION_NO_ERROR 9
EXCEPTION_ERROR 10
EXCEPTION_ERROR 11
EXCEPTION_ERROR 12
EXCEPTION_ERROR 13
EXCEPTION_ERROR 14
EXCEPTION_NO_ERROR 15
EXCEPTION_NO_ERROR 16
EXCEPTION_ERROR 17
EXCEPTION_NO_ERROR 18
EXCEPTION_NO_ERROR 19
EXCEPTION_NO_ERROR 20
EXCEPTION_ERROR 21
EXCEPTION_NO_ERROR 22
EXCEPTION_NO_ERROR 23
EXCEPTION_NO_ERROR 24
EXCEPTION_NO_ERROR 25
EXCEPTION_NO_ERROR 26
EXCEPTION_NO_ERROR 27
EXCEPTION_NO_ERROR 28
EXCEPTION_ERROR 29
EXCEPTION_ERROR 30
EXCEPTION_NO_ERROR 31

exception_common:
    cld
    push rax
    push rbx
    push rcx
    push rdx
    push rbp
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15

    mov rdi, [rsp + 120]
    mov rsi, [rsp + 128]
    mov rdx, [rsp + 136]
    xor rcx, rcx
    cmp rdi, 14
    jne exception_no_page_fault
    mov rcx, cr2
exception_no_page_fault:
    and rsp, -16
    call kernel_exception_dispatch
exception_halt_loop:
    cli
    hlt
    jmp exception_halt_loop

exception_stub_table:
%assign vector 0
%rep 32
    dq exception_stub_%+vector
%assign vector vector + 1
%endrep
