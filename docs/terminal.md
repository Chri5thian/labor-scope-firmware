# The terminal view

The same screens as [the window](window.md), drawn with text. For those who like to work in a terminal, or have a
computer without a desktop.

![The terminal view with the spectrum of three channels](../terminal.png)

    labor-scope watch --demo      # with made-up signals, without a Scope
    labor-scope watch             # with a connected Scope

No program yet? [Install it](install.md). On a Linux without a desktop take the command with `curl` there: it installs the
version without the window. In the packed file that one is called `labor-scope-terminal`.

Close it with Q. Make the terminal at least 90 columns wide to see all settings at once, and 18 rows high
for the table with values. In a smaller one the chosen setting is in a line at the bottom.

## Screens

Tab goes to the next screen and Shift+Tab to the previous one. F1 to F7 open one at once:

| Key | Screen | What it shows |
|---|---|---|
| F1 | Scope | the signals, with lowest, highest, mean, peak to peak, RMS and frequency |
| F2 | Lissajous | one channel against another |
| F3 | Spectrum | which frequencies are in the signals, and the strongest one |
| F4 | Voltmeter | mean or RMS voltage, with the lowest and highest |
| F5 | Tuner | the note, and how many cents it is off |
| F6 | State | the 8 places where the Scope keeps its settings |
| F7 | Settings | brightness, dimming, screen saver, fine time and when the trigger is off |

The Scope opens the same screen, and when you open another one on the Scope, the terminal goes along. This
needs version 2. With the original firmware, and with an early version 2, there is only the first screen.

## Keys

The bottom line shows the keys of the screen that is open. Beside State and Settings, the live picture goes on.

| Key | What it does |
|---|---|
| up, down | choose a setting |
| left, right | change it, also on the Scope |
| space | stop or run the Scope, on Scope, Lissajous and Spectrum |
| 1, 2, 3 | show or hide a channel, on Scope, Spectrum and Voltmeter. On Tuner: choose the channel |
| X | on Voltmeter: start the lowest and highest again |
| R | start or end a recording |
| Q, Esc, Ctrl+C | close |

On the screen State:

| Key | What it does |
|---|---|
| up, down, or 1 to 8 | choose a state |
| Enter, or L | take the settings from it |
| S | save the settings in it. If there is something in it, press Y to replace that |

You cannot save or load a state during a recording.

## Recording

R records every sample of all channels to `recording 1.wav`, `recording 2.wav` and so on, in the folder where
you started the program. The top line shows how long it runs. If you close the view meanwhile, the recording
is finished first. Another folder:

    labor-scope watch --folder recordings

[What is in the file](command-line.md#the-files) is on the page of the command line.

## With the original firmware

It does not send its settings, and they cannot be changed here. Say how the Scope is set when you start, or
the volts and times are wrong:

    labor-scope watch --range 5V,1V,1V --offset 0 --time 10 --width 256

Space then only holds the picture in the terminal: the Scope goes on. R does not work. Use
[`labor-scope record`](command-line.md#record) instead.
