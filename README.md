# Labor Scope in Rust

A rewrite of the firmware (v1.0) of the Labor Scope, the oscilloscope add-on for the
Erica Synths x Moritz Klein EDU DIY Labor. Unofficial and unfinished.

![A Labor Scope on the EDU DIY Labor, with a sine wave on its screen](labor-scope.jpg)

This firmware on a [Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/), board v4.0.

**This unofficial version is developed and tested on hardware version 4 (board v4.0, EDUSCP4).** It works
there from RAM and from the flash. It has not been tried on older boards.

The firmware version is now 1.01, and the Scope shows that under Settings. The original is 1.0. The tag
`exact-copy` does the same as the original, bugs included, but for the differences listed below.

- `rust/scope-core`: all behaviour, without hardware. Every screen and menu, the measurements, the
  settings, the files, and the program around them.
- `rust/scope-firmware`: the drivers for the chip. It builds in two variants, see below.
- `rust/littlefs-rust-core`: the file system, with four faults of the published version repaired.
- `rust/labor-scope`: a program for the computer.

## On the computer

`rust/labor-scope` shows and records the three channels on a computer over USB. It works with the
original firmware: nothing on the Scope changes. On a real Scope it has been tested with a 1.5 kHz
sine on channel 1 so far, at Range 5 V, Time 1 ms and Scope Width x1: the volts and the frequency
are the same as on the Scope. It reads 60 to 120 pictures per second there. At Time 500 ms a
recording of a 3.3 Hz sine was one unbroken wave for 40 seconds. The ranges from 5 V to 1 V, an
offset, channel 2, Time 1 to 20 ms and Width x1 to x4 were also right. Channel 3 has no input of its
own: it is the audio output of the Labor, so its height follows the volume there.

    cd rust/labor-scope
    cargo run --release -- --demo                 # the window, with made-up signals
    cargo run --release                           # the window, with a connected Scope
    cargo run --release -- watch                  # live in the terminal, with settings and recording
    cargo run --release -- measure --json         # one measurement
    cargo run --release -- record take.csv        # record until Ctrl+C
    cargo run --release -- mcp                    # MCP server, for AI assistants

- Open the Scope screen on the Labor Scope: only then does it send new pictures.
- The Scope does not send its settings. Give the same Range, Offset and Time as on the Scope, or
  the volts and times are wrong. If it is stopped: as they were when it stopped. The Width shows in
  the picture, unless the Scope used a larger one since it was switched on.
- Switch the Scope off and on after changing Scope Width from x1 to x4. Its firmware only reserves
  memory for the old Width at power-on, so until then the left quarter shows a later part of the
  signal.
- The Scope does not hold its picture while it is read, and at fast Time settings it makes new ones
  faster than it sends them. The channels are then from different moments. At Time 1 ms and up to
  Width x2 each channel is still one picture, otherwise it can show parts of two. The program says
  so, and the last column of a recording (`torn`) marks them. Stop the Scope for a clean one.
- At slow Time settings (500 ms and up, or as set by "Trig Off T") the Scope draws column by
  column over its last picture. A recording then has each picture once, when it is full.
- A mean, RMS or frequency is left out when the Time setting is too slow for the signal.
- It sends separate pictures with gaps between them, so a recording is a CSV file with pictures,
  not continuous sound. One picture can also be saved as a WAV file.
- `--no-default-features` builds it without the window.

In the window: turn a knob by dragging, scrolling or with the arrow keys, click a jack to show or
hide its channel. Keys: R record, S save the picture, H hold, O overlay, 1 to 3 channels.

With firmware version 5 a knob or switch changes the Scope at once, and the other way round. R then
records all channels without gaps, to a `.wav` file and to the screen, for at most 20 minutes. Look
through it with the wheel (zoom), by dragging or with shift and the wheel (move), and with the keys
+, -, left, right and A (all). Shift and drag selects a part. The table then measures that part, and
S saves it as `.wav`, or Shift+S as `.csv`. V switches between live and the recording.

## On the Scope

    cd rust/scope-firmware
    cargo ram                       # two programs that run from RAM only
    python -I uf2.py target/ram/thumbv8m.main-none-eabihf/release/first-test
    python -I uf2.py target/ram/thumbv8m.main-none-eabihf/release/scope-firmware

`uf2.py` only makes a file. The chip takes it as a USB drive, in BOOTSEL mode. The programs for RAM
have no code to change the flash: the original firmware and the files stay, and come back when the
Scope is switched off and on. Nothing is saved then.

1. `first-test` shows a picture and blinks the LEDs. After 5 seconds it also tells whether it can
   read the calibration.
2. `scope-firmware` is the whole program.

`cargo build --release` makes the variant for the flash. **It replaces the original firmware, and it
erases all files, with the calibration from the factory, if it cannot read them.** Make a backup of
the 2 MB first.

## Files that are not in this repository

Fonts, pictures and test recordings come from Erica Synths' firmware, so they are not included.
Without them the code does not build. You need your own backup of a Scope with firmware v1.0:

    python -I rust/extract_assets.py dump/labor_scope_backup.bin rust/scope-core/assets

The recordings in `rust/scope-core/tests/vectors` are made with `analysis/ghidra/EmuVec.java`,
which runs the original functions in Ghidra's emulator. `EmuApp.java` runs the original's whole
main program, from power-on. `EmuFirmware.java` and `firmware.py` play such a recording on the whole
program of `rust/scope-firmware`, with its interrupts and DMA.

## Test

    cd rust/scope-core
    cargo test --release
    cd ../usb-test
    cargo test

This replays the recordings. Every result and every pixel must be the same as the original's, and
every byte that it writes to the flash.

## Known differences from the original

- Brightness 0 also works after a restart. The original saves it, but leaves the display bright until
  the setting changes. Fixed after the tag `exact-copy`.
- Scope screen, zoomed out or scrolled as far as possible: the original can read past its
  measurements and then draws random spikes from other variables. This version does not.
- Scope screen, stopped at a fine Time setting above 10 and then set to a preset: the original reads
  past its table of times. This version uses the slowest preset.
- Settings or state file with values that no menu can set: the original uses them to read past its
  tables. This version takes the last value of the table.
- The original hangs when the brightness changes while a picture is still on its way to the display,
  and when a sample comes in at the very moment that it stops sampling to use a file. This version
  waits.
- Samples wait in a queue for the main loop. The original handles each one in its interrupt.
- It tries three times to read the files before it erases them all. The original tries once.
- A factory reset also stops the sampling, and the settings file is opened twice to save it.
- USB: a request that came in pieces or with extra bytes cannot block the port, a configuration
  above 1 is refused, and a reply can wait behind the one before it.
- The serial port takes more than 255 bytes in one pass of the main loop.
- The code for a second flash chip is left out. The Scope has none.

## License

MIT, see [LICENSE](LICENSE). `rust/littlefs-rust-core` has its own license, BSD-3-Clause. Neither
covers the fonts, pictures and firmware of Erica Synths, which are not in this repository.
