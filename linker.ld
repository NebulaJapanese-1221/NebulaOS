/* Linker script for NebulaOS kernel */

ENTRY(_start)

SECTIONS
{
    . = 1M;
    
    .text :
    {
        *(.text .text.*)
        *(.rodata .rodata.*)
    }
    
    .data :
    {
        *(.data .data.*)
    }
    
    .bss :
    {
        *(.bss .bss.*)
        *(COMMON)
    }
    
    /DISCARD/ :
    {
        *(.eh_frame .eh_frame.*)
        *(.comment)
        *(.note.GNU-stack)
    }
}