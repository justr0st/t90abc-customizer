# T90ABC Customizer (Rust desktop app)

For ALIENTEK's stock T90 firmware **v1.1.7** (build date 2026-11-30), also called V217, the name the code uses.
When you open a file it shows the version and build date it reads from it.
The same tool as `dist/T90ABC_Customizer.html`, as one Windows `.exe` with no browser needed.
It has every option of the HTML version, reads and writes the same settings files, and produces
byte-identical `.atk` files (checked by `core/tests/crosscheck.rs`).

![The app with changed settings listed on the right](../docs/img/app_settings.png)

![The flash page](../docs/img/app_flash.png)

## Use it

- **Window:** run `t90abc.exe`. Open (or drop) your stock `t90.atk`, pick your options, then
  **Save modified .atk** or **Flash modified firmware**. You can also drop a settings `.json`
  or a logo image on the window. `t90abc.exe t90.atk` opens straight into a file.
  Settings are grouped in the sidebar. The panel on the right always shows a preview of the iron's
  screen and every value that differs from stock; click one to go to it. Each setting can go back to
  stock on its own, and **Reset all** can be undone. Narrow windows get a bar at the bottom instead.
- **Flashing:** put the iron in update mode as in the main README's [Flashing](../README.md#flashing)
  steps (hold **B**, the button nearest the screen, while plugging in USB). The app finds the iron
  by itself (USB `19F5:3245`), with no device picker, and the flash page ticks off the steps once it
  sees it. Windows needs no driver: it is a standard HID
  device.
- **Command line** (same exe):

  ```
  t90abc inspect t90.atk                         # check a file, print its settings as JSON
  t90abc export-settings t90_mod.atk -o my.json  # save a file's settings
  t90abc patch t90.atk -s my.json -o t90_mod.atk # apply a settings file
  t90abc flash t90_mod.atk                       # flash an iron in update mode
  ```

The safety checks are the same as the HTML version: only V217 (stock or changed by this tool) is
accepted, every value is checked against safe limits, every built file is re-inspected before it
is saved or flashed, and nothing is sent to the iron unless the vector table looks like T90
firmware. The bootloader is never written.

## Layout

```
core/   t90-core library: .atk format, V217 check, patches, settings files, flash protocol.
        No UI or USB code. Embeds ../src/patch-data.json at compile time.
app/    t90abc binary: egui window (gui.rs: state and actions, gui/view.rs: looks), command line,
        hidapi transport, logo conversion. Font: IBM Plex Sans (SIL OFL, see assets/fonts/OFL.txt).
```

The patch data is shared with the HTML tool, so a new patch site is added once in
`src/patch-data.json` (or by the `scripts/pack_*.py` scripts) and both tools pick it up.

## Build

Needs Rust (stable) from https://rustup.rs. On Linux also `libudev-dev` for hidapi.

```sh
cd rust
cargo build --release        # target/release/t90abc.exe
```

The release exe is a single file (about 13 MB), with the C runtime linked statically.
GitHub Actions builds it on every push, and attaches it to the GitHub release when you push a
`v*` tag.

## Tests

```sh
cd rust
cargo test                                   # tests that need no firmware
T90_ATK=path/to/t90.atk cargo test           # PowerShell: $env:T90_ATK="path\to\t90.atk"; cargo test
```

With `T90_ATK` set to your stock V217 file, this also runs the ports of `tests/core.test.js` and
`tests/flash.test.js` (flash protocol against a simulated bootloader), and, when Node.js is
installed and `dist/` is built, a cross-check that the Rust and HTML tools produce identical
`.atk` and settings files for the same settings.
