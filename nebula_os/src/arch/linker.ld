ENTRY(start)

SECTIONS
{
    /* Multiboot2 header must be at the very start of the image */
    . = 1M;
    
    .multiboot2_header : {
        *(.multiboot2_header)
    }
    
    .text : {
        *(.text)
    }
    
    .rodata : {
        *(.rodata)
    }
    
    .data : {
        *(.data)
    }
    
    .bss : {
        *(.bss)
        *(COMMON)
    }
    
    /DISCARD/ : {
        *(.eh_frame)
        *(.comment)
    }
}
