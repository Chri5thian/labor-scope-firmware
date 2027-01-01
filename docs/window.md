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
| State | The 8 places where the Scope keeps its settings, beside the signals |
| Settings | Brightness, dimming, screen saver, fine time, trigger off, and the versions of the Scope, beside the signals |

A few things to know:

- With version 2 the picture on the tab Scope goes on whatever the Scope shows, also its menu. With the original
  firmware new pictures only come while the Scope has its own scope screen open.
- The tuner needs a signal that goes below -1 V. If all of it is above zero, set Coupling to AC.
- **State:** Load takes the settings back, and Save keeps them. If there is something in that state, the
  window asks first. A state keeps how the screens from Scope to Tuner are set, and which one was open. What
  the Settings screen has is not in it. You cannot save or load a state during a recording.
- Calibrating and the factory reset are only on the Scope itself: hold its knob for the menu, and choose
  Settings.

## How fast and how precise the Scope measures

The Scope measures each channel 48048 times a second. That is always so, whatever Time is set to: one sample
every 21 microseconds. The three channels take turns, so they are about 7 microseconds apart.

Each sample has 12 bits. That gives 4096 steps for the whole input, from about -10 to +10 V, so one step is about
5 mV (4.9 mV, measured on a real Scope). A few things about that:

- **Range does not make the steps smaller.** The Scope always measures all of -10 to +10 V, and Range only
  enlarges the picture. At 100 mV per square you can see the separate steps.
- A mean over many samples can be finer than one step. That is why the voltmeter shows millivolts. How right
  those are depends on the calibration.
- The Scope sends and keeps the samples as whole millivolts, in 16 bits. A `.wav` file has 32 bits for each. Neither
  adds precision: the 12 bits of the Scope decide.

Nothing is made up between the samples in a recording. Each screen shows them in its own way:

| Where | What you see |
|---|---|
| Scope | Each column has as many samples as Time has milliseconds: 1 at 1 ms, and 2000 at 2000 ms. It shows the lowest and the highest of them, so short peaks stay visible. The corner of the picture says how many there are |
| Lissajous | Every sample, up to 250 ms. With a longer time each point is the average of a few |
| Spectrum | A value every 48048 / Block Hz: every 188 Hz at 256, 47 Hz at 1024 and 12 Hz at 4096. Between those goes a line, as on the Scope. For more detail at low frequencies choose a larger Block |
| Recording | Every sample (version 2). Zoomed in, each sample is a step with a dot |

What that means for your signal:

- Up to about 5 kHz a wave has 10 samples or more, and you can see its shape well. Above that it gets
  coarse: at 12 kHz there are only 4.
- Above 24 kHz the Scope cannot show a signal. It can then show up as a lower frequency that is not there.

One thing the Scope does itself: it moves a picture that waited for the trigger by less than a column, so that it
stands still.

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
   tabs and the settings of the Scope only show with "Live". The recording has the whole width, with "Record"
   and the channels below it.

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
| O | split or overlay, where there is a picture of the signals |
| 1, 2, 3 | show or hide a channel, on the tabs Scope, Spectrum, State and Settings and in a recording |
| V | live or the recording |
| +, -, left, right, A | zoom, move and show all of a recording |
| Esc | let go of the selection |
| Tab, Shift+Tab | go to the next or previous knob or button |
