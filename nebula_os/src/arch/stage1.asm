; NebulaBoot Stage 1 - Boot Sector (512 bytes)
; Loaded at 0x7C00 by BIOS/El Torito no-emulation boot
; Switches to long mode and jumps to STAGE 2 at 0x7E00

[bits 16]
[org 0x7C00]

stage1_start:

    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti

    ; Print boot message
    mov si, msg_stage1
    call print_string

    ; Switch to protected mode
    cli
    lgdt [gdt_descriptor]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    jmp 0x08:protected_mode

print_string:
    lodsb
    test al, al
    jz .done
    mov ah, 0x0E
    int 0x10
    jmp print_string
.done:
    ret

; ============================================================================
; 32-bit Protected Mode
; ============================================================================

[bits 32]
protected_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, 0x90000
    cld
    cli

    ; Identity paging setup
    mov eax, 0x20000        ; PML4 table
    mov ebx, 0x21000        ; PDP table
    mov ecx, 0x22000        ; PD table

    mov dword [eax], ebx
    or dword [eax], 0b111
    mov dword [ebx], ecx
    or dword [ebx], 0b111
    mov dword [ecx], 0
    or dword [ecx], 0b10000111

    xor eax, eax
    mov ecx, 511
    mov edx, ebx
    add edx, 8
.clear_pdp:
    mov dword [edx], 0
    add edx, 8
    dec ecx
    jnz .clear_pdp

    xor eax, eax
    mov ecx, 511
    mov edx, ecx
    add edx, ecx
    add edx, 8
.clear_pd:
    mov dword [edx], 0
    add edx, 8
    dec ecx
    jnz .clear_pd

    lgdt [gdt64.pointer]

    mov eax, cr4
    or eax, 1 << 5
    mov cr4, eax

    mov eax, 0x20000
    mov cr3, eax

    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 << 8
    wrmsr

    mov eax, cr0
    or eax, 1 << 31
    mov cr0, eax

    ; Jump to 64-bit mode at STAGE 2 entry (0x7E00)
    jmp 0x08:.long_mode

[bits 64]
.long_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov rsp, 0x90000

    ; STAGE 2 is loaded right after this boot sector at 0x7E00
    jmp 0x7E00

; ============================================================================
; GDT for 32-bit protected mode
; ============================================================================

gdt_start:
    dq 0
gdt_code:
    dw 0xFFFF
    dw 0
    db 0
    db 10011010b
    db 11001111b
    db 0
gdt_data:
    dw 0xFFFF
    dw 0
    db 0
    db 10010010b
    db 11001111b
    db 0
gdt_end:

gdt_descriptor:
    dw gdt_end - gdt_start - 1
    dd gdt_start

; ============================================================================
; GDT64 for 64-bit long mode
; ============================================================================

gdt64:
    dq 0
    dq 0x0020980000000000   ; Code segment (64-bit)
    dq 0x0000920000000000   ; Data segment (64-bit)
gdt64.end:

gdt64.pointer:
    dw gdt64.end - gdt64 - 1
    dq gdt64

; ============================================================================
; Data
; ============================================================================

msg_stage1: db 'NebulaBoot v0.1 - Stage 1...', 0

; Pad boot sector to 510 bytes and add 0xAA55 signature
times 510 - ($ - $$) db 0
dw 0xAA55
