@ Addresses of the stock V217 firmware routines that tools.c calls (Thumb functions).
  .syntax unified
  .thumb
  .global fill_rect
  .thumb_set fill_rect, 0x080118d0
  .global draw_text
  .thumb_set draw_text, 0x08011d10
  .global draw_textc
  .thumb_set draw_textc, 0x08011e0c
  .global fw_sprintf
  .thumb_set fw_sprintf, 0x0800ae74
  .global key_a
  .thumb_set key_a, 0x08011500
  .global key_b
  .thumb_set key_b, 0x08011510
  .global keymode_a
  .thumb_set keymode_a, 0x080114d0
  .global keymode_b
  .thumb_set keymode_b, 0x080114e4
  .global set_state
  .thumb_set set_state, 0x08015ea4
  .global accel_read
  .thumb_set accel_read, 0x08013604
  .global set_rot
  .thumb_set set_rot, 0x08011d04
  .global heater_on
  .thumb_set heater_on, 0x0800f5f4
  .global set_target
  .thumb_set set_target, 0x0800f698
  .global set_mode
  .thumb_set set_mode, 0x0800f628
