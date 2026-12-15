MEMORY {
  CAVE  (rx) : ORIGIN = 0x0801E8A0, LENGTH = 0x0801EFF0 - 0x0801E8A0
  CAVE2 (rx) : ORIGIN = 0x0801677C, LENGTH = 0x080168C8 - 0x0801677C   /* stock Ver Info handler, unused once replaced */
}
SECTIONS {
  .text2 : { KEEP(*(.text.guard)) *(.text.page_version) *(.text.fmt10) *(.text.text6) } > CAVE2
  .text : { *(.text.tools_screen) *(.text*) *(.rodata*) } > CAVE
  /DISCARD/ : { *(.data*) *(.bss*) *(.ARM.*) *(.comment) }
}
ENTRY(tools_screen)
