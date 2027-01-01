# The window

The window shows the three channels of the Scope live, measures them, and records them.

![The window with the scope screen](../window.png)

    labor-scope --demo      # with made-up signals, without a Scope
    labor-scope             # with a connected Scope

The first time it is easiest with `--demo`. On Windows both are also in the Start menu, as "Labor Scope (demo)" and
"Labor Scope". If you have no program yet: [install it](install.md).

The top of the window says `Connected`, `Demo signals` or `No Scope`. You may also connect the Scope after
you opened the window: it keeps looking.

## What works with which firmware

- **Version 2:** everything on this page.
- **Original firmware, and version 1:** the scope screen, the measurements, and recording separate pictures.
  These do not send their settings. Turn Range, Offset, Time and Width in the window to what the Scope has,
  or the volts and times are wrong. The knobs then only tell the window how the Scope is set: they do not
  change the Scope.
- **An early version 2, which calls itself v5.0:** the scope screen with all its settings, and recordings
  without gaps. The other tabs are grey.

## The screens

The tabs at the top are the screens of the Scope. With version 2 the Scope opens the same screen, and when you
open another one on the Scope, the window goes along.

| Tab | What it shows |
|---|---|
| Scope | The signals, with the lowest, highest and mean voltage, peak to peak, RMS and frequency |
| Lissajous | One channel to the right against another one up. The figure stands still when the two are in tune |
| Spectrum | Which frequencies are in the signal. Click in the picture to set the cursor, and read the level there |
| Voltmeter | Mean and RMS voltage, with the lowest and highest. "Reset min and max" starts those again |
| Tuner | The note, and how many cents it is too high or too low. Up to 5 cents off counts as in tune |
| State | The 8 places where the Scope keeps its settings |
| Settings | Brightness, dimming, screen saver, fine time, trigger off, Scope Width, and the versions of the Scope |

A few things to know:

- With version 2 the picture on the tab Scope goes on whatever the Scope shows, also its menu. With the original
  firmware new pictures only come while the Scope has its own scope screen open.
- The tuner needs a signal that goes below -1 V. If all of it is above zero, set Coupling to AC.
- **State:** Load takes the settings back, and Save keeps them. If there is something in that state, the
  window asks first. A state keeps how the screens from Scope to Tuner are set, and which one was open. What
  the Settings screen has is not in it. You cannot save or load a state during a recording.
- Calibrating and the factory reset are only on the Scope itself: hold its knob for the menu, and choose
  Settings.

## Knobs and switches

- **Turn a knob** by dragging it up or down, or with the wheel. With the keyboard: Tab goes to the knob, the
  arrow keys turn it, and Page Up and Page Down turn it in large steps.
- **Right click a knob** to reset it or to type a value, and press Enter.
- **Click a channel** to show or hide it in the window.
- **Hold** keeps the picture in the window, while the Scope goes on. **Run** and **Stop** are for the Scope
  itself (version 2).
- **Split** gives each channel its own part of the picture, **Overlay** draws them over each other.

## Saving a picture

On the tab Scope click "Save", or press S. It becomes a `.csv` file, for a spreadsheet, in the folder `Labor Scope` in your
Documents: `picture 1.csv`, `picture 2.csv` and so on. The window never replaces a file. Another folder:

    labor-scope window --folder C:\Users\me\Desktop\measurements

[What is in the files](command-line.md#the-files) is on the page of the command line.

## Recording

1. Click "Record", or press R. With version 2 the window now shows the recording as it grows.
2. Click "Stop", or press R again. The file is in the same folder: `recording 1.wav`.
3. Press V to go back to live, and again for the recording. Or click "Live" and "Recording" at the top. The
   tabs and the settings of the Scope only show with "Live".

With version 2 a recording has every sample of all channels, 48048 a second, whatever screen is open. The
longest in the window is 20 minutes; the [command line](command-line.md#record) can record longer. If you
close the window during a recording, it is finished first.

With the original firmware a recording is a `.csv` file with separate pictures, and it cannot be looked
through in the window. The knobs are locked meanwhile.

### Looking through a recording

| To do this | Use |
|---|---|
| Zoom | the wheel, or + and - |
| Move | drag, shift and the wheel, or the left and right arrow |
| See all of it | A |
| Select a part | shift and drag |
| Let go of the selection | click, or Esc |
| Save the part as `.wav` | S |
| Save the part as `.csv` | Shift+S |

The table measures what is in view, or the part that you selected. That part is also what gets saved, as
`part 1.wav`.

## All keys

| Key | What it does |
|---|---|
| R | start or stop a recording |
| S | save the picture, on the tab Scope, or the part of a recording |
| Shift+S | save the part of a recording as `.csv` |
| H | hold the picture, on the tab Scope |
| O | split or overlay |
| 1, 2, 3 | show or hide a channel |
| V | live or the recording |
| +, -, left, right, A | zoom, move and show all of a recording |
| Esc | let go of the selection |
| Tab, Shift+Tab | go to the next or previous knob or button |
