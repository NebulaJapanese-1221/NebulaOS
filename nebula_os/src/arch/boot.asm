; NebulaBoot - 2-Stage Bootloader for NebulaOS
; ============================================================
; STAGE 1: Boot Sector (512 bytes)
; Loads STAGE 2 from disk sector 2 onwards into memory at 0x7E00
; Then jumps to STAGE 2 entry point
; ============================================================

[bits 16]
[org 0x7C00]

; ============================================================================
; STAGE 1 - Boot Sector
; ============================================================================

stage1_start:

    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti

    ; Print loading message
    mov si, msg_stage1_loading
    call print_string

    ; Load STAGE 2 from sector 2 to 0x7E00
    mov ax, 0x07E0
    mov es, ax
    xor bx, bx
    mov ah, 0x02            ; Read sectors
    mov al, 64              ; Read up to 64 sectors for stage 2
    mov ch, 0               ; Cylinder 0
    mov cl, 2               ; Sector 2 (after boot sector)
    mov dh, 0               ; Head 0
    mov dl, 0               ; Drive 0
    int 0x13
    jc disk_error

    ; Jump to STAGE 2
    jmp 0x07E0:0x0000

print_string:
    lodsb
    test al, al
    jz .done
    mov ah, 0x0E
    int 0x10
    jmp print_string
.done:
    ret

disk_error:
    mov si, msg_disk_error
    call print_string
    cli
    hlt
    jmp $

; ============================================================================
; STAGE 1 Data
; ============================================================================

msg_stage1_loading: db 'NebulaBoot Stage 1...', 0
msg_disk_error: db 'Disk read error!', 0

; Pad boot sector to 510 bytes and add 0xAA55 signature
times 510 - ($ - $$) db 0
dw 0xAA55

; ============================================================================
; STAGE 2 follows after padding (loaded at 0x7E00)
; ============================================================================

[bits 16]
[org 0x7E00]

stage2_start:

    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x9000
    sti

    ; Print boot menu
    call show_menu

    ; Wait for key press
.wait_key:
    mov ah, 0x00
    int 0x16

    ; Parse key selection
    cmp al, '1'
    je .boot_nebulaos
    cmp al, '2'
    je .boot_nebulaos
    cmp al, '3'
    je .reboot_system
    cmp al, 13              ; Enter key
    je .boot_nebulaos
    jmp .wait_key           ; Invalid, wait again

.boot_nebulaos:
    ; Clear screen
    mov ax, 0x0003
    int 0x10

    ; Switch to protected mode
    cli
    lgdt [gdt_descriptor]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    jmp 0x08:protected_mode

.reboot_system:
    cli
    mov al, 0xFE
    out 0x64, al
    cli
    hlt
    jmp $

; ============================================================================
; STAGE 2 Menu Functions
; ============================================================================

show_menu:
    mov si, msg_stage2_title
    call print_string
    mov si, msg_menu_option1
    call print_string
    mov si, msg_menu_option2
    call print_string
    mov si, msg_menu_option3
    call print_string
    mov si, msg_menu_prompt
    call print_string
    ret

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

    ; Jump to 64-bit mode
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

    ; Kernel entry point is right after stage 2
    extern __stage2_end
    jmp __stage2_end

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
; STAGE 2 Data
; ============================================================================

msg_stage2_title:  db 13, 10, '=== NebulaBoot v0.1 - Stage 2 ===', 13, 10, 0
msg_menu_option1: db '1. Boot NebulaOS (Normal)', 13, 10, 0
msg_menu_option2: db '2. Boot NebulaOS (Safe Mode)', 13, 10, 0
msg_menu_option3: db '3. Reboot System', 13, 10, 0
msg_menu_prompt:  db 'Select option: ', 0
