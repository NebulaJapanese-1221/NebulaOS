ENTRY(_start)

SECTIONS
{
    /* Multiboot2 header MUST be within the first 8KB of the file
       so that GRUB can find it during boot */
    . = 0x1000;

    .multiboot2_header : ALIGN(1)
    {
        *(.multiboot2_header)
    }

    /* Pad to 1M boundary for kernel code */
    . = 0x100000;

    .text : ALIGN(4K)
    {
        *(.text)
        *(.text.*)
    }

    .rodata : ALIGN(4K)
    {
        *(.rodata)
        *(.rodata.*)
    }

    .data : ALIGN(4K)
    {
        *(.data)
        *(.data.*)
    }

    .bss : ALIGN(4K)
    {
        *(.bss)
        *(COMMON)
    }

    /DISCARD/ : {
        *(.eh_frame)
        *(.comment)
    }
}
