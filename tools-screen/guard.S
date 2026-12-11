  .syntax unified
  .thumb
  .section .text.guard,"ax"
  .global rot_guard
  .thumb_func
rot_guard:                @ replaces "bl auto_rotate" in the UI task; r0 = accel xyz
  ldr  r1, =0x20000086    @ Tools screen page byte (0xA1 = Level page open)
  ldrb r1, [r1]
  cmp  r1, #0xA1
  it   eq
  bxeq lr                 @ Level page open: skip auto-rotation
  ldr  r1, =0x0800d569    @ otherwise run the stock auto-rotation routine
  bx   r1
  .ltorg
