# Labor Scope in Rust

A rewrite of the firmware (v1.0) of the Labor Scope, the oscilloscope add-on for the
Erica Synths x Moritz Klein EDU DIY Labor. Unofficial and unfinished.

![A Labor Scope on the EDU DIY Labor, with a sine wave on its screen](labor-scope.jpg)

This firmware on a [Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/), board v4.0.

**This unofficial version is developed and tested on hardware version 4 (board v4.0, EDUSCP4).** It works
there from RAM and from the flash. It has not been tried on older boards.

There are two lines. The Scope shows its version under Settings; the original is 1.0.

- **Version 2** (this branch) goes further than the original: the computer shows and controls all its
  screens, in sync with the Scope, and it sends every sample. An early version 2, which calls itself
  v5.0, runs on a real Scope, with the settings of the scope screen in sync. The other screens on the
  computer have only been tested there and in an emulator so far.
- **Version 1** stays close to the original. 1.01 (tag `v1.01`) works on a real Scope. 1.02 (branch
  `version-1`) also repairs the Scope Width, see below. The tag `exact-copy` does the same as the
  original, bugs included, but for the differences listed below.

- `rust/scope-core`: all behaviour, without hardware. Every screen and menu, the measurements, the
  settings, the files, and the program around them.
- `rust/scope-firmware`: the drivers for the chip. It builds in two variants, see below.
- `rust/littlefs-rust-core`: the file system, with four faults of the published version repaired.
- `rust/scope-protocol`: the messages between the Scope and the computer.
- `rust/labor-scope`: a program for the computer, for Windows, Linux and macOS: a window, a view in
  the terminal, a command line and an MCP server.
- `rust/labor-scope-python`: the same for Python, see its [README](rust/labor-scope-python/README.md).

## On the computer

![The window with the scope screen: three channels, their values and the knobs](window.png)

![The terminal view with the spectrum of three channels](terminal.png)

Both pictures show the made-up signals of `--demo`.

`rust/labor-scope` shows and records the three channels on a computer over USB. It works with the
original firmware: nothing on the Scope changes. With that, it has been tested on a real Scope with a
1.5 kHz sine on channel 1 so far, at Range 5 V, Time 1 ms and Scope Width x1: the volts and the frequency
are the same as on the Scope. It reads 60 to 120 pictures per second there. At Time 500 ms a
recording of a 3.3 Hz sine was one unbroken wave for 40 seconds. The ranges from 5 V to 1 V, an
offset, channel 2, Time 1 to 20 ms and Width x1 to x4 were also right. Channel 3 has no input of its
own: it is the audio output of the Labor, so its height follows the volume there.

    cd rust/labor-scope
    cargo run --release -- --demo                 # the window, with made-up signals
    cargo run --release                           # the window, with a connected Scope
    cargo run --release -- watch                  # live in the terminal, with settings and recording
    cargo run --release -- measure --json         # one measurement
    cargo run --release -- record take.csv        # record until Ctrl+C, or to a .wav file
    cargo run --release -- mcp                    # MCP server, for AI assistants

And with version 2 on the Scope:

    cargo run --release -- settings               # all settings of the Scope
    cargo run --release -- set time=5 range2=1V   # change them
    cargo run --release -- screen tuner           # open another screen on the Scope
    cargo run --release -- voltmeter              # also: spectrum, tuner, and lissajous figure.csv
    cargo run --release -- state save 1           # keep the settings in one of the 8 states, or load them

The Scope only sends new pictures while its own Scope screen is open. `--no-default-features` builds the
program without the window.

### Downloads

GitHub builds the programs with every push: open the newest green run under Actions, and take the file for
your system under Artifacts (this needs a GitHub account). A version with a tag is also under Releases, once
it is published there.

- Windows: start `labor-scope.exe`. Windows may warn that it does not know the program.
- macOS: the program is not signed, so macOS refuses it at first. Once, in its folder:
  `xattr -d com.apple.quarantine labor-scope`. It is for both Apple silicon and Intel.
- Linux: `labor-scope` needs a desktop with the libraries `libxcb1`, `libxkbcommon0` and
  `libxkbcommon-x11-0`. `labor-scope-terminal` does not need them and has everything but the window.

### Build it yourself

On a Mac the window needs Xcode with its Metal toolchain: the command line tools alone cannot compile its
graphics.
On Linux the window needs the development files of Wayland, xkbcommon (with its X11 part), XCB and
fontconfig; `.github/workflows/ci.yml` has the names for Ubuntu. If the port may not be opened, add
yourself to the group that owns it, mostly `dialout`, and log in again. The program has not run on a Mac
with a Scope yet.

### With firmware version 2

- The window, the terminal view, the command line, the MCP server and Python have all screens of the Scope:
  Scope, Lissajous, Spectrum, Voltmeter, Tuner, State and Settings. Calibrating and the factory reset are
  only on the Scope itself.
- A setting that changes on the computer changes on the Scope at once, and the other way round. The window
  and the terminal view also open the same screen as the Scope.
- A recording has every sample of all three channels, 48048 a second, in volts at the inputs: range,
  offset and coupling do not change it, and it works on every screen of the Scope. A `.wav` file holds
  volts / 10, so that 10 V is full scale, and at most 2 hours. Samples that are missing after all are
  counted, and filled up in a `.wav` file.
- The Scope holds its picture while it is read, so the channels always belong together.
- The Scope saves what its Settings screen has, such as the Scope Width, 2 seconds after the last change on
  the computer. During a recording it waits until the end.

### With the original firmware, and version 1

- The Scope does not send its settings. Give the same Range, Offset and Time as on the Scope, or
  the volts and times are wrong. If it is stopped: as they were when it stopped. The Width shows in
  the picture, unless the Scope used a larger one since it was switched on.
- Switch the Scope off and on after choosing a larger Scope Width. The original only reserves memory for
  the old Width at power-on, so until then the left part shows a later part of the signal. Version 1.02
  does not need this.
- The Scope does not hold its picture while it is read, and at fast Time settings it makes new ones
  faster than it sends them. The channels are then from different moments. At Time 1 ms and up to
  Width x2 each channel is still one picture, otherwise it can show parts of two. The program says
  so, and the last column of a recording (`torn`) marks them. Stop the Scope for a clean one.
- At slow Time settings (500 ms and up, or as set by "Trig Off T") the Scope draws column by
  column over its last picture. A recording then has each picture once, when it is full.
- A mean, RMS or frequency is left out when the Time setting is too slow for the signal.
- It sends separate pictures with gaps between them, so a recording is a CSV file with pictures,
  not continuous sound. One picture can also be saved as a WAV file.

### For AI assistants

`labor-scope mcp` lets an assistant read, change and record everything above. It also gives it a guide to
the Labor and the Scope, so that it can help somebody who is new to them: where everything is, the parts of
the kit, how the lower board connects, circuits to start with, and what can go wrong. It has been checked
against the manuals and the schematic, but not by building the circuits. Ask for the prompt
`help-me-with-the-labor`, or just ask your question.

### In the terminal view

Tab or F1 to F7 opens a screen, the arrow keys choose and change a setting, space stops and R records. The
bottom line shows the other keys.

### In the window

Turn a knob by dragging, scrolling or with the arrow keys. Click it with the right mouse button to
reset it or to type a value. Click a channel to show or hide it. Keys:
R record, S save the picture, H hold, O overlay, 1 to 3 channels.

With firmware version 2, R records all channels without gaps, to a `.wav` file and to the screen, for
at most 20 minutes. Look through it with the wheel (zoom), by dragging or with shift and the wheel
(move), and with the keys +, -, left, right and A (all). Shift and drag selects a part. The table then
measures that part, and S saves it as `.wav`, or Shift+S as `.csv`. V switches between live and the
recording.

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
Without them the firmware does not build; the programs for the computer do. You need your own backup
of a Scope with firmware v1.0:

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

The other folders in `rust` have their own tests, also with `cargo test`. GitHub tests and builds the
programs for the computer on Windows, Linux and macOS with every push (`.github/workflows/ci.yml`). It
cannot do that for the firmware, as the files above are missing there.

The tests of `scope-core` replay the recordings. Every result and every pixel must be the same as the
original's, and every byte that it writes to the flash.

## Known differences from the original

New in version 2:

- It answers extra requests over USB, for the settings, the screens, the states and every sample. What the
  computer changes of the Settings screen is saved after 2 seconds. During a recording the
  display may be drawn a little less often. The requests of the original still work as before.
- A larger Scope Width is right at once. The original shows a later part of the signal at the left
  until the next start. (Also in 1.02.)
- It finds a request behind stray bytes of another program. The original then ignores every request until
  the cable is plugged in again.

In all versions:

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
- USB: a request that came in pieces cannot block the port, a configuration
  above 1 is refused, and a reply can wait behind the one before it.
- The serial port takes more than 255 bytes in one pass of the main loop.
- The code for a second flash chip is left out. The Scope has none.

## License

MIT, see [LICENSE](LICENSE). `rust/littlefs-rust-core` has its own license, BSD-3-Clause. Neither
covers the fonts, pictures and firmware of Erica Synths, which are not in this repository.
