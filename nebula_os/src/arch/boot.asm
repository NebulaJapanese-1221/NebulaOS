; NebulaOS Assembly Bootstrap
; Sets up segments, stack, and jumps to Rust kernel_main

[bits 32]
section .multiboot2_header
header_start:
    ; Multiboot2 magic number
    dd 0xE85250D6
    ; Architecture (0 = i386, works for x86_64 with most bootloaders)
    dd 0
    ; Header length
    dd header_end - header_start
    ; Checksum
    dd 0x100000000 - (0xE85250D6 + 0 + (header_end - header_start))

    ; Required end tag
    dw 0    ; type = 0 (end tag)
    dw 0    ; flags = 0
    dd 8    ; size = 8

header_end:

section .text
global start
start:
    ; Set up segments
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    ; Set up stack (16KB stack below 1MB)
    mov esp, 0x90000

    ; Clear direction flag
    cld

    ; Disable interrupts
    cli

    ; Call Rust kernel_main
    ; The multiboot2 info pointer is in EBX
    push ebx
    call kernel_main

    ; If kernel_main returns, halt
    hlt
    jmp $

section .bss
align 4
stack_bottom:
    resb 16384  ; 16KB stack
stack_top:
