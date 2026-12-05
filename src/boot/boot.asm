; NebulaOS - A hobby operating system
; Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
;
; This program is free software: you can redistribute it and/or modify
; it under the terms of the GNU General Public License as published by
; the Free Software Foundation, either version 3 of the License, or
; (at your option) any later version.
;
; This program is distributed in the hope that it will be useful,
; but WITHOUT ANY WARRANTY; without even the implied warranty of
; MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
; GNU General Public License for more details.
;
; You should have received a copy of the GNU General Public License
; along with this program.  If not, see <https://www.gnu.org/licenses/>.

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
global boot_stack_top
boot_stack_top:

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
extern kernel_syscall_dispatch
global exception_stub_table
global exception_tss_descriptor
global irq_stub_table
extern kernel_irq_dispatch

_start:
    cli
    mov [boot_magic], eax
    mov [boot_info], ebx
    mov esp, boot_stack_top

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

    mov rsp, boot_stack_top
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
    dq 0x00AFFA000000FFFF
    dq 0x00AFF2000000FFFF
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
    mov r8, rsp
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

%macro IRQ_STUB 1
global irq_stub_%1
irq_stub_%1:
    push qword 0
    push qword (32 + %1)
    jmp irq_common
%endmacro

IRQ_STUB 0
IRQ_STUB 1
IRQ_STUB 2
IRQ_STUB 3
IRQ_STUB 4
IRQ_STUB 5
IRQ_STUB 6
IRQ_STUB 7
IRQ_STUB 8
IRQ_STUB 9
IRQ_STUB 10
IRQ_STUB 11
IRQ_STUB 12
IRQ_STUB 13
IRQ_STUB 14
IRQ_STUB 15

irq_common:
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
    mov r12, rsp
    and rsp, -16
    call kernel_irq_dispatch
    mov rsp, r12
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rdx
    pop rcx
    pop rbx
    pop rax
    add rsp, 16
    iretq

irq_stub_table:
%assign irq 0
%rep 16
    dq irq_stub_%+irq
%assign irq irq + 1
%endrep

global enter_user_mode
enter_user_mode:
    mov ax, 0x33
    mov ds, ax
    mov es, ax
    push qword 0x33
    push rsi
    push qword 0x202
    push qword 0x2B
    push rdi
    iretq

global syscall_entry
syscall_entry:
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
    mov rdi, rsp
    mov r12, rsp
    and rsp, -16
    call kernel_syscall_dispatch
    mov rsp, r12
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rdx
    pop rcx
    pop rbx
    pop rax
    iretq
