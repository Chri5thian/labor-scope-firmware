MEMORY {
    /* The chip has 2 MB. The last 256 KB hold the files. */
    FLASH : ORIGIN = 0x10000000, LENGTH = 2048K - 256K
    RAM : ORIGIN = 0x20000000, LENGTH = 520K
}

SECTIONS {
    /* Tells the chip's own program that this is a program for it. */
    .start_block : ALIGN(4) {
        KEEP(*(.start_block));
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ALIGN(ADDR(.start_block) + SIZEOF(.start_block), 8);
