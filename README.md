# Labor Scope in Rust

A rewrite of the firmware (v1.0) of the Labor Scope, the oscilloscope add-on for the
Erica Synths x Moritz Klein EDU DIY Labor. Unofficial and unfinished.

**There is no hardware code yet, so this cannot be put on a Scope.**

Done in `rust/scope-core`: input calibration and AC coupling, scope capture and trigger,
voltmeter, tuner frequency, the scope screen with its menu, the data for the X/Y view, all drawing functions, the start screen
and the save/load screens.

To do: the other screens and menus, the spectrum, settings storage, USB, and the drivers for
the inputs, knob and display.

## Files that are not in this repository

Fonts, pictures and test recordings come from Erica Synths' firmware, so they are not included.
Without them the code does not build. You need your own backup of a Scope with firmware v1.0:

    python -I rust/extract_assets.py dump/labor_scope_backup.bin rust/scope-core/assets

The recordings in `rust/scope-core/tests/vectors` are made with `analysis/ghidra/EmuVec.java`,
which runs the original functions in Ghidra's emulator.

## Test

    cd rust/scope-core
    cargo test --release

This replays the recordings. Every result and every pixel must be the same as the original's.

## Known differences from the original

- Scope screen, stopped and zoomed out as far as possible: the original reads past its
  measurements and draws a random spike from its clock on channels 2 and 3. This version does not.
- More than 127 knob steps between two pictures wrap around in the original. Here they do not.
