  .syntax unified
  .thumb
@ The debug log function starts here; the protections replace it, so it returns at once.
  .section .text.head,"ax"
  .global log_off
  .thumb_func
log_off:
  bx   lr
  nop
@ Addresses of the stock V217 firmware routines that protect.c calls (Thumb functions).
  .global now_ms
  .thumb_set now_ms, 0x0801293c
  .global read_current
  .thumb_set read_current, 0x0800e208
  .global beep
  .thumb_set beep, 0x0800e5f0
