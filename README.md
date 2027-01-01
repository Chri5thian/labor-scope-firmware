# Labor Scope in Rust

A rewrite of the firmware (v1.0) of the Labor Scope, the oscilloscope add-on for the
Erica Synths x Moritz Klein EDU DIY Labor, with programs for the computer. Unofficial and unfinished.

![A Labor Scope on the EDU DIY Labor, with a sine wave on its screen](labor-scope.jpg)

This firmware on a [Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/), board v4.0.

You do not need to change anything on your Scope to start. The programs for the computer also work with
the original firmware, and without a Scope, with made-up signals.

## What is included

| Part | What it is for | Firmware on the Scope | How to use it |
|---|---|---|---|
| Window | See, measure and record the three channels with the mouse | Any. All screens: version 2 | [docs/window.md](docs/window.md) |
| Terminal view | The same live view in a terminal | Any. Screens, settings and recording: version 2 | [docs/terminal.md](docs/terminal.md) |
| Command line | One task at a time, also in scripts | Any for pictures. The rest: version 2 | [docs/command-line.md](docs/command-line.md) |
| MCP server | Lets an AI assistant measure with the Scope and help with the Labor | Any for pictures. The rest: version 2 | [docs/mcp.md](docs/mcp.md) |
| Python library | Your own measurements in Python | Any for pictures. The rest: version 2 | [rust/labor-scope-python](rust/labor-scope-python/README.md) |
| Firmware version 2 | Lets the computer show and control all screens, and get every sample | It replaces the original | [On the Scope](#on-the-scope) |
| Firmware version 1 | Stays close to the original | It replaces the original | [Two lines of firmware](#two-lines-of-firmware) |

The first four are one program, `labor-scope`, for Windows, Linux and macOS.

Something does not work? See [docs/troubleshooting.md](docs/troubleshooting.md).

## Quick start

1. **Get the program.** [Download it](#downloads), or [build it yourself](#build-it-yourself).
2. **Try it without a Scope.** Open a terminal in the folder of the program and type this. It opens the
   window with made-up signals.

   | System | Type |
   |---|---|
   | Windows | `.\labor-scope.exe --demo` |
   | Linux, macOS | `./labor-scope --demo` |

3. **Connect the Scope** to the computer with a USB cable, and switch it on. This shows whether the
   computer finds it. The name of the port is different on each computer.

   ```
   > labor-scope list
   COM7
   ```

4. **Open the window:** start `labor-scope` without anything behind it. On Windows a double click also does.
5. **With the original firmware:** open the scope screen on the Scope, and turn the knobs Range, Offset and
   Time in the window to what the Scope has. That firmware does not send its settings, so otherwise the
   volts and times are wrong.

The pages in `docs` write `labor-scope` for short. Type it as in step 2 if your system cannot find it.

## On the computer

![The window with the scope screen: three channels, their values and the knobs](window.png)

![The terminal view with the spectrum of three channels](terminal.png)

Both pictures show the made-up signals of `--demo`.

Channel 3 has no input of its own: it is the audio output of the Labor, so its height follows the volume
there.

### Which firmware can do what

| | Original, and version 1 | Version 2 |
|---|---|---|
| Live picture, measurements, one picture as a file | yes | yes |
| Settings go to the computer | no, set them there yourself | yes, in both directions |
| Lissajous, Spectrum, Voltmeter, Tuner, State and Settings on the computer | no | yes |
| Recording | separate pictures with gaps, as `.csv` | every sample, 48048 a second, as `.wav` or `.csv` |
| The channels in one picture belong together | not always, see [torn pictures](docs/troubleshooting.md#torn-pictures) | yes |

With version 2:

- A setting that changes on the computer changes on the Scope at once, and the other way round. The window
  and the terminal view also open the same screen as the Scope.
- Calibrating and the factory reset are only on the Scope itself.
- The Scope saves what its Settings screen has, such as the Scope Width, 2 seconds after the last change on
  the computer. During a recording it waits until the end.

[An early version 2](docs/troubleshooting.md#an-early-version-2), which calls itself v5.0, can do less.

### What has been tested

With the original firmware on a real Scope, with a 1.5 kHz sine on channel 1, at Range 5 V, Time 1 ms and
Scope Width x1: the volts and the frequency are the same as on the Scope. It reads 60 to 120 pictures per
second there. At Time 500 ms a recording of a 3.3 Hz sine was one unbroken wave for 40 seconds. The ranges
from 5 V to 1 V, an offset, channel 2, Time 1 to 20 ms and Width x1 to x4 were also right.

With version 2: the early one runs on a real Scope, with the settings of the scope screen in sync. The other
screens have only been tested on the computer itself and in an emulator so far. The program has not
run on a Mac with a Scope yet.

### Downloads

GitHub builds the programs with every push.

1. Open [Actions](https://github.com/Chri5thian/labor-scope-firmware/actions) and choose the newest green
   run. This needs a GitHub account.
2. Take the file for your system under Artifacts:

   | File | For |
   |---|---|
   | `program-windows-x64` | Windows |
   | `program-macos` | macOS, both Apple silicon and Intel |
   | `program-linux-x64`, `program-linux-arm64` | Linux |
   | `python-...` | the Python library |

3. Unpack it. A `program` has another packed file in it: unpack that too.
4. Start the program:
   - Windows: `labor-scope.exe`. Windows may warn that it does not know the program.
   - macOS: the program is not signed, so macOS refuses it at first. Once, in its folder:
     `xattr -d com.apple.quarantine labor-scope`.
   - Linux: `labor-scope` needs a desktop with the libraries `libxcb1`, `libxkbcommon0` and
     `libxkbcommon-x11-0`. `labor-scope-terminal` does not need them and has everything but the window.

A version with a tag is also under
[Releases](https://github.com/Chri5thian/labor-scope-firmware/releases), once it is published there.

### Build it yourself

With [Rust](https://rustup.rs):

    git clone https://github.com/Chri5thian/labor-scope-firmware
    cd labor-scope-firmware/rust/labor-scope
    cargo run --release -- --demo

What you type behind `--` goes to the program, such as `cargo run --release -- measure --demo`. The
finished program is in `target/release`.

- On a Mac the window needs Xcode with its Metal toolchain: the command line tools alone cannot compile its
  graphics.
- On Linux the window needs the development files of Wayland, xkbcommon (with its X11 part), XCB and
  fontconfig; `.github/workflows/ci.yml` has the names for Ubuntu.
- `cargo build --release --no-default-features` builds the program without the window.

## Two lines of firmware

**This unofficial version is developed and tested on hardware version 4 (board v4.0, EDUSCP4).** It works
there from RAM and from the flash. It has not been tried on older boards.

The Scope shows its version under Settings; the original is 1.0.

- **Version 2** (this branch) goes further than the original: the computer shows and controls all its
  screens, in sync with the Scope, and it sends every sample.
- **Version 1** stays close to the original. 1.01 (tag `v1.01`) works on a real Scope. 1.02 (branch
  `version-1`) also repairs the Scope Width, see [below](#known-differences-from-the-original). The tag
  `exact-copy` does the same as the original, bugs included, but for the differences listed there.

The firmware is not a download, as it holds fonts and pictures of Erica Synths. You
[build it yourself](#on-the-scope), with [files from your own Scope](#files-that-are-not-in-this-repository).

## The folders in `rust`

- `scope-core`: all behaviour, without hardware. Every screen and menu, the measurements, the
  settings, the files, and the program around them.
- `scope-meters`: what the Lissajous, Spectrum, Voltmeter and Tuner screens calculate, for the Scope and the
  computer.
- `scope-firmware`: the drivers for the chip. It builds in two variants, see below.
- `littlefs-rust-core`: the file system, with four faults of the published version repaired.
- `scope-protocol`: the messages between the Scope and the computer.
- `labor-scope`: the program for the computer.
- `labor-scope-python`: the same for Python.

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
