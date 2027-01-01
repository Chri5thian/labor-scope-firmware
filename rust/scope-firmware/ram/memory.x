MEMORY {
    /* All that is loaded is in RAM too. The names are those of cortex-m-rt. */
    FLASH : ORIGIN = 0x20000000, LENGTH = 450K
    /* The program uses up to 43 KB of stack, measured in the emulator. */
    RAM : ORIGIN = 0x20070800, LENGTH = 70K
}

SECTIONS {
    /* Tells the chip's own program that this is a program for it. */
    .start_block : ALIGN(4) {
        KEEP(*(.start_block));
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ALIGN(ADDR(.start_block) + SIZEOF(.start_block), 8);

/* Used where it is loaded: there is no room for a copy. */
SECTIONS {
    .app : ALIGN(8) {
        *(.app);
    } > FLASH
} INSERT AFTER .rodata;

ASSERT(ORIGIN(RAM) + LENGTH(RAM) - (ADDR(.uninit) + SIZEOF(.uninit)) >= 46K, "too little stack");
