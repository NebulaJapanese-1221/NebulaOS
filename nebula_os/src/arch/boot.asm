; NebulaOS Assembly Bootstrap
; Switches from 32-bit protected mode to 64-bit long mode
; then jumps to Rust kernel_main

[bits 32]
section .multiboot2_header align=4
header_start:
    dd 0xE85250D6   ; Multiboot2 magic number
    dd 1            ; Architecture: 1 = x86_64
    dd header_end - header_start   ; Header length
    dd 0x100000000 - (0xE85250D6 + 1 + (header_end - header_start))  ; Checksum

    ; Required end tag
    dw 0    ; type = 0 (end tag)
    dw 0    ; flags = 0
    dd 8    ; size = 8
header_end:

section .text
global _start
extern kernel_main

_start:
    ; Set up data segments
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    ; Set up stack (below 1MB)
    mov esp, 0x90000

    ; Clear direction flag
    cld

    ; Disable interrupts
    cli

    ;; ============================================
    ; Set up paging tables for identity mapping
    ;; ============================================

    ; PML4 table at 0x20000
    ; PDP table at 0x21000
    ; PD table at 0x22000

    mov eax, 0x20000
    mov ebx, 0x21000
    mov ecx, 0x22000

    ; PML4[0] = PDP address | present | writable
    mov dword [eax], ebx
    or dword [eax], 0b111

    ; PDP[0] = PD address | present | writable
    mov dword [ebx], ecx
    or dword [ebx], 0b111

    ; PD[0] = 0x00000000 | present | writable | huge page (2MB)
    mov dword [ecx], 0x00000000
    or dword [ecx], 0b10000111   ; Present + Writable + Huge Page (bit 7)

    ; Clear remaining PDP entries (indices 1-511)
    xor eax, eax
    mov ecx, 511
    mov edx, ebx
    add edx, 8
.clear_pdp:
    mov dword [edx], 0
    add edx, 8
    loop .clear_pdp

    ; Clear remaining PD entries (indices 1-511)
    xor eax, eax
    mov ecx, 511
    mov edx, ecx
    add edx, ecx
    add edx, 8
.clear_pd:
    mov dword [edx], 0
    add edx, 8
    loop .clear_pd

    ;; ============================================
    ; Switch to 64-bit long mode
    ;; ============================================

    ; Load GDT64
    lgdt [gdt64.pointer]

    ; Enable PAE
    mov eax, cr4
    or eax, 1 << 5
    mov cr4, eax

    ; Load PML4 into CR3
    mov eax, 0x20000
    mov cr3, eax

    ; Enable IA32_EFER.LME
    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 << 8
    wrmsr

    ; Enable paging
    mov eax, cr0
    or eax, 1 << 31
    mov cr0, eax

    ; Jump to 64-bit code
    jmp 0x08:.long_mode

[bits 64]
.long_mode:
    ; Set up 64-bit data segments
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    ; Set up stack
    mov rsp, 0x90000

    ; Call Rust kernel_main
    call kernel_main

    ; If kernel_main returns, halt
    cli
    hlt
    jmp $

;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;
; GDT64
;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;

section .rodata
gdt64:
    dq 0                           ; Null descriptor

    ; Code segment descriptor (64-bit code)
    dq 0x0020980000000000

    ; Data segment descriptor (64-bit data)
    dq 0x0000920000000000

gdt64.end:

gdt64.pointer:
    dw gdt64.end - gdt64 - 1
    dq gdt64
