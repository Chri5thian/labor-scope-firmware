# Labor Scope in Rust

A rewrite of the firmware (v1.0) of the Labor Scope, the oscilloscope add-on for the
Erica Synths x Moritz Klein EDU DIY Labor. Unofficial and unfinished.

**There is no hardware code yet, so this cannot be put on a Scope.**

Done in `rust/scope-core`: input calibration and AC coupling, scope capture and trigger, all
screens with their menus, the settings, the calibration wizard and all drawing functions. Also the
program around them (`app.rs`): power-on, the main loop, what goes in the files, and the USB and
serial protocols.

To do: the file system in flash, and the drivers for the inputs, knob, lights, display, USB and
serial port.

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
    cargo run --release -- watch                  # live in the terminal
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

## Files that are not in this repository

Fonts, pictures and test recordings come from Erica Synths' firmware, so they are not included.
Without them the code does not build. You need your own backup of a Scope with firmware v1.0:

    python -I rust/extract_assets.py dump/labor_scope_backup.bin rust/scope-core/assets

The recordings in `rust/scope-core/tests/vectors` are made with `analysis/ghidra/EmuVec.java`,
which runs the original functions in Ghidra's emulator. `EmuApp.java` runs the original's whole
main program, from power-on.

## Test

    cd rust/scope-core
    cargo test --release

This replays the recordings. Every result and every pixel must be the same as the original's.

## Known differences from the original

- Scope screen, zoomed out or scrolled as far as possible: the original can read past its
  measurements and then draws random spikes from other variables. This version does not.
- Scope screen, stopped at a fine Time setting above 10 and then set to a preset: the original reads
  past its table of times. This version uses the slowest preset.
- Settings or state file with values that no menu can set: the original uses them to read past its
  tables. This version takes the last value of the table.
- The original hangs when the brightness changes while a picture is still on its way to the display.
  The program for the chip has to wait instead.
