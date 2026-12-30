ENTRY(stage2_start)

SECTIONS
{
    /* Stage 2 starts right after boot sector (0x7E00) */
    . = 0x7E00;

    __stage2_start = .;

    .text : ALIGN(1)
    {
        *(.text)
        *(.text.*)
    }

    .rodata : ALIGN(1)
    {
        *(.rodata)
        *(.rodata.*)
    }

    .data : ALIGN(1)
    {
        *(.data)
        *(.data.*)
    }

    .bss : ALIGN(1)
    {
        *(.bss)
        *(COMMON)
    }

    __stage2_end = .;

    /DISCARD/ : {
        *(.eh_frame)
        *(.comment)
    }
}
