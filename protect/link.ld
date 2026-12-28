MEMORY { LOG (rx) : ORIGIN = 0x0800FC30, LENGTH = 0x0800FF64 - 0x0800FC30 }   /* body of the stock debug log function */
SECTIONS {
  .text : { KEEP(*(.text.head)) KEEP(*(.text.guard)) *(.text*) KEEP(*(.rodata.msg)) *(.rodata*) } > LOG
  /DISCARD/ : { *(.data*) *(.bss*) *(.ARM.*) *(.comment) }
}
ENTRY(log_off)
