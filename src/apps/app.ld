ENTRY(app_main)
SECTIONS {
 . = 0x2000000;
 .text : { *(.text.app_main) *(.text .text.*) }
 .rodata : { *(.rodata .rodata.*) }
 .data : { *(.data .data.*) *(.got .got.*) }
 .bss : { *(.bss .bss.*) *(COMMON) }
 /DISCARD/ : { *(.eh_frame*) *(.comment*) }
}
