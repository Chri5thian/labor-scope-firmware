# Labor Scope on the computer

See, measure and record the three channels of a
[Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/), the oscilloscope add-on for the Erica Synths x Moritz Klein
EDU DIY Labor. For Windows, macOS and Linux, free and open source.

![The window: three signals, their values, and the knobs of the Scope](../window.png)

## Start here

1. [Install it](../docs/install.md). For now there is [a beta](../docs/install.md#the-beta).
2. Try it without a Scope: `labor-scope --demo` opens the window with made-up signals.
3. Connect the Scope with a USB cable, and open [the window](../docs/window.md).

You do not have to change anything on your Scope. With its original firmware you get the live picture, the measurements and
separate pictures in a file. [Version 2 of the firmware](../README.md#which-firmware-can-do-what) adds the other
screens, settings that stay the same on both sides, and recordings of every sample.

## Ways to use it

| | |
|---|---|
| [The window](../docs/window.md) | Everything with the mouse: seven screens, the knobs, and recordings that you can look through |
| [The terminal view](../docs/terminal.md) | The same screens drawn with text, for a computer without a desktop too |
| [The command line](../docs/command-line.md) | One task at a time, also in scripts |
| [The plugin](../docs/plugin.md) | The channels as sound in Bitwig and other music programs |
| [An AI assistant](../docs/assistants.md) | Claude and others measure with the Scope, and help you with the Labor |
| [Python](../docs/python.md) | Your own measurements, with numpy |
| [Rust](../docs/rust.md) | Your own programs, with every sample |

![The terminal view with a spectrum](../terminal.png)

Something wrong? Look at [when something does not work](../docs/troubleshooting.md), which also says how to
[report a problem](../docs/troubleshooting.md#report-a-problem).

This is not made, checked or supported by Erica Synths or Moritz Klein. Their names belong to them. Use it at your
own risk.
