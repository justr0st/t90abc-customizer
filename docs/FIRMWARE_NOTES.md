# Firmware notes (ALIENTEK T90, stock V217)

"V217" is ALIENTEK firmware **v1.1.7** (header build date 2026-11-30) as its version page shows it on a V2-board iron.

- The version is stored as 117. At boot, `ldrh r0,[r0,#4]; cmp r0,#0x75` (bytes `80 88 75 28`, at 0x08013882)
  compares it with the version in the saved settings and resets the settings when they differ.
  The defaults table at 0x080171EC holds it too (+4). The app reads the version from that `cmp`.
- The version page (stock handler at 0x0801677C) prints `%1d.%1d.%1d` as: 2 if the hardware version
  in the config page is 13 (V2 board), else 1; then the tens digit and the ones digit of 117.
  So a V2 board shows `V:2.1.7`, any other board `V:1.1.7`.

Everything here was worked out from the stock V217 image. Addresses are absolute flash addresses
unless marked as payload offsets (payload offset = address − 0x08005000).

## .atk file format

| Bytes | Meaning |
|---|---|
| 0–5 | Magic `08 02 0A 01 A0 20` (byte 5, 0x20, is the transfer chunk size) |
| 6–9 | Payload size, u32 little-endian (V217: 0x1989C) |
| 10–12 | Year − 2000, month, day (V217 header: 2026-11-30) |
| 13… | Payload, every byte XOR 0xFF |

There is no checksum. The tool protects you instead with a CRC32 of the stock image with every
patchable byte masked out, so it refuses anything that is not V217 (stock or modified by this tool).

## Hardware

- MCU: Nation N32L403 (Cortex-M4F), 24 KB SRAM at 0x20000000, 128 KB flash.
- Bootloader below 0x08005000; application linked at 0x08005000; stock image ends at 0x0801E89C.
- Settings/config page at 0x0801F000. Offset +8 holds the hardware version: 13 = "V2" board,
  10 = accelerometer X/Y axes swapped (this is why auto-rotation can look rotated by 90° on some irons).
- Accelerometer: QMA6100P on I²C, read by FUN_08013604(int16 xyz[3]) in the UI task.

## USB bootloader (HID)

VID 0x19F5, PID 0x3245. Enter update mode by holding **B** (the button nearest the screen) while plugging in USB, and for about 4 s after.

64-byte reports: `[addr, fn, seq, len, data…, chk]`. Host address 0xAF, device 0xDF; all frame
bytes sum to 0 mod 256.

| fn | Name | Data |
|---|---|---|
| 0x10 | INFO | – |
| 0x11 | FWINFO | the 13-byte .atk header |
| 0x12 | START | – (device may answer 2 = busy before 0 = OK) |
| 0x13 | DATA | 32-byte chunks of the (still XOR-ed) payload, seq wraps at 255 |
| 0x14 | END | – |
| 0x15 | BOOT | – (starts the application) |

Result byte 0 = OK. Protocol cross-checked against vshuraeff/atk-flash (MIT).

## Temperature display

- Status struct at 0x200002FC (pointer at 0x20000098): +0 input mV, +4 raw ADC, +8 cold-junction °C
  (short), +0xC tip mΩ, +0x10 mA, +0x1C fault flags, +0x20 model index, +0x24 displayed temperature,
  +0x28 duty %, +0x29 motion, +0x2A sleep state.
- CTRL2 struct (pointer at 0x2000009C): +4 raw ADC (float), +8 measured temperature (float), +0xB8 target (float).
- FUN_0800D22C(meas, prev, set) computes the shown value: smoothing `(6·meas + 10·prev) >> 4`, then a
  3 °C soft deadband (FUN_0800E4B0) that snaps the readout to the setpoint. Called from the control state
  machine at 0x08013ACE, result stored to status+0x24.
- Snap patch (±1 °C) at 0x0800D24E: `41 1c 02 29 00 d8 34 46` = `adds r1,r0,#1; cmp r1,#2; bhi; mov r4,r6`.

## UI

- State table at 0x080173C4: 16 Thumb pointers (slot 2 is NULL, slot 8 = Ver Info at 0x0801677C).
  Set state with FUN_08015EA4; dispatcher FUN_08015EB0.
- Keys: FUN_08011500 (A) / FUN_08011510 (B) return 1 = short, 2 = long press.
- Framebuffer at 0x2000111C, 160×40 RGB565, column-major. Rotation byte 0x20000123, set with FUN_08011D04.
- Drawing: fill rect 0x080118D0, text 0x08011D10, centered text 0x08011E0C, sprintf 0x0800AE74.
  Fonts 6×8 at 0x08017C74, 8×16 at 0x08018720.
- Auto-rotation: FUN_0800D568, called with `bl` at 0x08011FD8 inside the UI loop.
- Rotation patch ("Swapped" option): 0x080112C8 `bne` → `beq` (`01 d1` → `01 d0`).
- Colors: four RGB565 constants loaded with `movw` (0xFC63 orange, 0x04DC blue, 0x2945 dark grey,
  0xC638 light grey) plus a table at 0x0801741C. Sites are listed in `src/patch-data.json`.

## Tools screen injection

- Code cave 1: 0x0801E8A0–0x0801EFF0 (free flash after the stock image, below the config page).
- Code cave 2: 0x0801677C–0x080168C8, the stock Ver Info handler, which is replaced.
- Patches: UI slot 8 pointer → `tools_screen`; menu label "16.Ver Info" → "16.Tools";
  `bl` at 0x08011FD8 → `rot_guard`, which skips auto-rotation while the Level page is open.
- RAM state (taken from the old Ver Info screen's unused bytes): 0x20000086 page (0xA0 | page),
  0x20000087 frozen rotation, 0x20000088/0x2000008A level zero offsets (int16).
- Keys on the Tools screen: A short = next page, A long = zero the level, B = back to the menu.
- Firmware routines are called with plain `bl`: their addresses are `.thumb_set` in `tools-screen/fw.S`.
  `fmt10` and `text6` live in cave 2 next to `page_version`; cave 1 has only a few bytes left.
- Level page axes: with the tip down the screen's x axis points up along the iron and y runs across it.
  A (t1) is the sideways lean (+ = top to the right, seen from the front of the screen), B (t2) the lean
  toward (+) or away from the viewer. Auto-rotation (FUN_0800D568) picks rotation 0 when the long axis
  reads positive, so if the frozen rotation is the other one, both directions are turned over.

## Heater and sleep

- Heater enable: FUN_0800F5F4(on) sets CTRL2+2 and resets both controllers. The control loop (0x08013B06)
  only heats while CTRL2+2 is set and no fault flag is raised.
- Mode, status+0x2A, set with FUN_0800F628: 1 = heating, 3 = standby (sleep temperature, settings+0x0C),
  4/5 = off, 0 = not started. Setpoint: FUN_0800F698(temp) -> CTRL2+0xB8; the saved setpoint is at
  `*(int*)(*(0x20000034)+4)`.
- Sleep timer (handler code at 0x080129EA): in mode 1 it reloads status+0x30 from
  settings+0x10 while status+0x29 (motion, set in the UI loop at 0x08011F86) is set, otherwise counts down
  and switches to mode 3, later 4. It runs whatever screen is open.
- The menu (UI state 4) turns the heater off on entry unless the mode is 3. The Level page turns it on again
  while the mode is 1 (waking it from standby when the page is opened), and the next page turns it off.

## Heater options

All three are on/off regions in `src/patch-data.json`: `stock_b64` holds the original bytes, `on_b64` the patched ones.

- **Less overshoot** (`settle`): float at 0x0800D214, 120.0 → 20.0. FUN_0800D100 passes it to the tip
  controller (FUN_0801328C) as the distance from the setpoint at which the integral part starts to work;
  it reaches full strength at 10.0, so keep it above that. Used by all three tip types.
- **Keep heating while adjusting** (`setheat`): 0x08015F62 `movs r0,#0` → `movs r0,#1`, the argument of
  heater_on (FUN_0800F5F4) when the setpoint screen opens.
- **Extra heater protection** (`protect`), source in `protect/`:
  - The debug log (EasyLogger on PA2, 921600 baud) is switched off: FUN_0800FC30 (one line) and FUN_0800FA50
    (hex dump) return at once. The new code sits in the body of FUN_0800FC30, up to 0x0800FF64, and its state
    in the log's line buffer at 0x200044B8, which only those two functions used.
  - `bl` at 0x08012BCA (read the current, in the 20 ms control task FUN_08012BBC) → `heater_guard`, which ends by
    calling the original. The task checks the fault flags right after it and switches the heater off.
  - 0x080129AE (handle sensor out of range, in the 1 s task): branch to the function's exit instead of a
    system reset. The fault bit is already set there, and nothing clears it until power-off.
  - The "Short-Circ" text pointers (0x080172E8 + language × 0x1C + 0x10, five languages) → "Check tip".

Fault flags (status+0x1C): 0x01 no tip, 0x02 voltage low, 0x04 NTC, 0x08 accelerometer, 0x10 short circuit,
0x20 MOS, 0x40 tip resistance. Stock never sets 0x10: FUN_0800515C only logs when the current stays above 8 A.
Taking the tip out clears 0x10 and 0x40. Stock sets 0x20 only when there is voltage on the heater with no tip in.
