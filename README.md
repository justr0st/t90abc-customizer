# T90ABC Customizer

An offline, single-file tool for customizing the stock firmware of the **ALIENTEK T90** soldering iron
(stock firmware **v1.1.7**, built 2026-11-30, often called **V217**), and for flashing it, all in the browser. No install, no internet needed.

> **Unofficial.** Not affiliated with ALIENTEK. Modified firmware is used at your own risk.
> Only tested in an emulator and on one iron. Read [Safety and recovery](#safety-and-recovery) first.

![Tools screen, rendered in the emulator](docs/img/tools_screen_emulated.png)

## What it can change

| Option | What it does |
|---|---|
| Real temperature readout | Stock firmware snaps the readout to the setpoint within 3 °C. Choose stock, exact, or a ±1/2/3/5 °C snap. |
| Readout smoothing | How quickly the shown temperature follows the measured one. |
| Boot and timeouts | Logo pause after boot, and how long the setpoint screen and the menus stay open. |
| Temperature range | Lowest and highest setpoint, and the preset editor step. |
| Less overshoot | Stops the tip shooting past the setpoint after a big temperature step (in simulation about 1 °C instead of 8 °C on a T90B, just as fast). Helps the T90A too; leave it off on a T90C, where it did not help and held the temperature slightly less steadily. |
| Keep heating while adjusting | Stock switches the heater off while the setpoint screen is open; this keeps it on. |
| Extra heater protection | Stops heating with *Check tip* when the temperature sensor is stuck, sounds an alarm with *MOS Err* when the heater is stuck on, and shows *NTC Err* instead of restarting over and over when the handle sensor is out of range. See [below](#extra-heater-protection). |
| Version text | The text on the version page, e.g. `My {model} V{version}`. |
| Boot logo | Replace the 160×40 boot logo with your own image. |
| Colors | The four UI colors, with a live preview. |
| Auto-rotation | Fix irons whose accelerometer axes are swapped (screen flips at the wrong angle). |
| Tools screen | Replaces *16.Ver Info* with *16.Tools*: Version page, a **plumb level** for vertical work such as heat-set inserts (the dot moves like a bubble: lean the top right and it goes left; hold A to zero; auto-rotation is frozen while it is open; the heater stays on, with the tip temperature and setpoint shown, and the normal sleep timer still applies), and a live **debug** page (tip/set temperature, ADC, cold junction, input V/A, PWM, tip resistance, fault flags, accelerometer). |
| Settings file | Export your choices to JSON and import them later. |
| Flash | Flash the result (or any `.atk` file) straight from the page over USB. |

Every option can be set back to stock: loading a modified file and choosing all-stock gives a
byte-identical copy of the original V217 file.

## Extra heater protection

The heater options are all off by default. They were tested by running the firmware's real control code
in an emulator against a simple model of a tip, **not yet on an iron**. Extra protection adds three things:

- **Check tip**: the heater has been at full power for 6 s (12 s once the tip reads 100 °C or more), the tip
  is at least 50 °C below the setpoint, and the reading has not moved by more than 3 °C. Stock would keep
  heating at full power. Take the tip out and put it back to clear it. Holding the tip on something very
  large with a weak power supply could in theory set it off too.
- **MOS Err** with a repeating alarm: the tip has read 500 °C or more for a second. By then the firmware
  is already asking for no heat, so the heater switch is stuck on and software can't turn it off:
  **unplug the iron**.
- **NTC Err**: the handle sensor reads above 80 °C or below −40 °C. Stock restarts the iron, again and again
  while it lasts. Now the heater stays off until you unplug the iron and plug it back in.

It is not a safety device: don't leave the iron heating unattended. The code takes the place of the
firmware's debug log, which is only sent to an internal pin, so that log is off while the option is on.

## Desktop app

There is also a standalone Windows app with the same options, `t90abc.exe` (no browser needed,
plus a command line for scripts). Get it from the GitHub releases, or see [rust/README.md](rust/README.md).

## Quick start (Windows)

1. Get the stock firmware `t90.atk` from ALIENTEK: **v1.1.7** (build date 2026-11-30) (it is not included here).
   See [Which firmware version?](#which-firmware-version)
2. Open `dist/T90ABC_Customizer.html` in **Chrome or Edge** (flashing needs WebHID, which Firefox lacks).
3. Load `t90.atk`. The tool checks it is genuine V217 (or a file it made) and shows the current settings.
4. Pick your options and press **Save modified .atk**, or flash directly. See [Flashing](#flashing).

## Flashing

1. Unplug the iron from USB.
2. Press and hold button **B**, the button nearest the screen.
3. Keep holding B and plug the iron into the computer with a USB-C **data** cable (a charge-only cable won't work).
4. Keep holding B for about 4 seconds, until the screen shows update mode, then let go.
5. Press **Flash modified firmware** (or **Flash an .atk file…**). In the browser, pick the T90 bootloader
   (`ATK-T90`) in the device picker; the desktop app finds the iron by itself.
6. Wait for "Done" and don't unplug while it writes. The iron restarts into the new firmware.

You can also flash the saved `.atk` with ALIENTEK's official `ATK_T90.exe`.

## Which firmware version?

This tool works with ALIENTEK's firmware **v1.1.7**, whose `.atk` header carries the build date
**2026-11-30**. It is also called **V217**, which is how its version page reads on most irons: the
firmware puts the board revision in the first digit, so an iron with the V2 board shows `V:2.1.7`
and an older board shows `V:1.1.7`. It is the same file either way. This tool, its settings files
and the notes in `docs/` use the name V217.

When you open a file, the app shows the version and build date it reads from the file, even for
files it does not support. Anything other than v1.1.7 (stock, or changed by this tool) is refused
rather than patched.

## Safety and recovery

- The USB bootloader lives below the application area and is never written by this tool or the flasher,
  so a bad or interrupted flash can always be fixed: enter update mode again (steps 1 to 4 of [Flashing](#flashing)) and flash
  the stock `t90.atk` again.
- The tool refuses files that are not V217, checks every value against safe limits, and refuses to send
  anything whose vector table does not look like T90 firmware.
- Your iron's settings page (0x0801F000) is not touched.
- If an option behaves oddly, reflash stock first and check it happens there too.

## Repository layout

```
dist/T90ABC_Customizer.html   the built tool, ready to open
src/customizer.template.html  tool source (UI + core logic)
src/patch-data.json           patch sites, stock bytes for reverting, Tools screen code
tools-screen/                 C/asm source of the injected Tools screen
protect/                      C/asm source of the extra heater protection
scripts/build_html.py         template + patch data -> dist/
scripts/pack_tools_screen.py  compiled Tools screen -> patch data
scripts/pack_heater.py        heater options + compiled protection -> patch data
tests/                        Node tests (core + flash protocol) and Cortex-M4 emulator tests
docs/FIRMWARE_NOTES.md        reverse-engineering notes: file format, USB protocol, addresses
rust/                         the desktop app (Rust, egui); shares src/patch-data.json
```

## Building from source

Requirements: Python 3, Node.js 18+, and for the Tools screen and the heater protection `arm-none-eabi-gcc` (+ `make`).
For the emulator tests: `pip install unicorn pillow`.

```sh
# Only if you changed tools-screen/*:
cd tools-screen && make && cd ..
python scripts/pack_tools_screen.py path/to/t90.atk
# Only if you changed protect/*:
cd protect && make && cd ..
python scripts/pack_heater.py path/to/t90.atk

# Rebuild the tool
python scripts/build_html.py

# Tests (need your own stock V217 file)
export T90_ATK=path/to/t90.atk          # PowerShell: $env:T90_ATK="path\to\t90.atk"
node tests/core.test.js                 # also writes build/*.bin for the emulator tests
node tests/flash.test.js                # flash protocol against a simulated bootloader
python tests/emu_tools_screen.py        # runs the patched UI in an emulator, saves screenshots to build/
python tests/emu_heater.py              # runs the heater control code against a simulated tip
```

## Credits

- Hardware details: [Ralim/IronOS issue #2195](https://github.com/Ralim/IronOS/issues/2195).
- USB bootloader protocol: [vshuraeff/atk-flash](https://github.com/vshuraeff/atk-flash) (MIT).
- Earlier firmware analysis: [iamvaleriofantozzi/T90B](https://github.com/iamvaleriofantozzi/T90B).

## License

MIT for the code in this repository, see [LICENSE](LICENSE). `src/patch-data.json` contains small
excerpts of the stock firmware (original bytes and the stock logo) needed to revert changes.
