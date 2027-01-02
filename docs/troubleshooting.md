# When something does not work

First try the same with `--demo`, such as `labor-scope --demo`. If that works, the program is fine, and it is about the
connection or the Scope.

## The terminal does not know `labor-scope`

It says "not recognized" or "command not found".

- **Just installed?** Open a new terminal. A terminal that was open already does not know it yet.
- **On a Mac with the app:** the terminal does not look in Applications. Type the whole path, with the quotes:
  `"/Applications/Labor Scope.app/Contents/MacOS/labor-scope"`.
- **After `install.sh`:** it says so if its folder is not in your PATH, and which line to add.
- **Unpacked, not installed:** go to the folder of the program, and type `.\labor-scope.exe` on Windows or
  `./labor-scope` on Linux and macOS.

## The program does not start

- **Windows** may warn that it does not know the program. [Install](install.md#windows) tells what to choose.
- **macOS** refuses it at first, as it is not signed. For the app: System Settings, Privacy & Security, "Open Anyway". For
  the unpacked program, once, in its folder: `xattr -d com.apple.quarantine labor-scope`.
- **Linux:** the window needs a desktop with the libraries `libxcb1`, `libxkbcommon0` and `libxkbcommon-x11-0`. Without
  them use `labor-scope-terminal`, which is in the packed file: it has everything but the window.
- **"This version has no window."** You have the version for a computer without a desktop, and started it without a command.
  Try `watch`.
- **"The live view needs a terminal."** `watch` cannot send its output to a file or another program. Use
  [`measure`](command-line.md#measure) for that.

## No Labor Scope found

1. Is the Scope switched on, and connected to the computer with a USB cable?
2. Try another cable. Some cables only charge.
3. Type `labor-scope list`. It shows the port of each Scope that it finds.

If there is more than one Scope, the commands ask you to choose:

    labor-scope measure --port COM7

## Cannot open the port

**"Is another program using the Scope?"** Our own programs share the Scope, so this is another one. Close programs
that may use the port, such as a serial monitor or an older release of Labor Scope. A command or an assistant that measures
for a few seconds does keep the others waiting. And only one Scope at a time can be shared: a second one is for one program.

With the original firmware only one program at a time can use it. Then close the window or the terminal view too. The MCP
server only holds the port while it measures, so try again in that case.

**"The connection to the Scope has ended"?** The Scope is off or unplugged, or the program that shared it has closed. The
window, the terminal view and the plugin connect again by themselves. Start a command again.

**On Linux: "Your user may not use serial ports."** Add yourself to the group that owns the port. This is mostly
`dialout`, and `uucp` on some systems:

    sudo usermod -aG dialout $USER

Then log out and in again.

## No new pictures

The Scope only makes new pictures while its scope runs. Check these:

1. **Is the scope screen open on the Scope?** Only the original firmware, version 1 and an early version 2 need that.
   Version 2 goes on behind every other screen.
2. **Does it run?** If it is stopped, the picture stays the same. With version 2: `labor-scope set run=running`.
3. **Does it wait for the trigger?** In the modes Normal and Single it waits until the signal passes the level. Choose
   the mode Auto: `labor-scope set mode=auto`.
4. **Is the Time slow?** A picture of 512 columns takes more than 5 seconds at Time 500 ms, and more than 20 seconds at
   2000 ms.

Voltmeter, Spectrum, Tuner, Lissajous and recording (version 2) do not need the scope screen.

## The values are wrong

- **Original firmware:** it does not send its settings. Give the same Range, Offset and Time as on the Scope, in the window
  or as [options](command-line.md#options-for-every-command). If the Scope is stopped: as they were when it stopped.
- **`OVER`, or the top of the wave is flat:** the signal is larger than the Range allows. Choose a larger Range.
- **Channel 3 changes with the volume:** that is right. It is the audio output of the Labor and has no input of its own.
- **Channel 3 stays at 0 V with a steady voltage, such as a CV:** that is right too, also with the coupling on DC. The
  amplifier of the Labor is AC coupled: it only passes changes. So you see a short bump when you turn the CV, and a very slow
  square wave gets sloping tops. Connect the CV to IN1 or IN2, and set that channel to DC.
- **A `-` instead of a value:** the Time setting is too slow for the signal, or there are no two whole waves in the
  picture.
- **The tuner shows nothing:** the wave must go below -1 V and above 0 V. Try `labor-scope set coupling=ac`.

## Torn pictures

This is only with the original firmware and version 1. Version 2 holds its picture while it is read.

At fast Time settings the original makes pictures faster than it sends them. The channels are then from different
moments. At Time 1 ms and up to Width x2 each channel is still one picture, otherwise it can show parts of two. The
program says so, and the last column of a `.csv` file (`torn`) marks them.

For a clean picture, stop the Scope, and do not turn its other settings after that.

## The left part shows a later part of the signal

This is only with the original firmware and version 1.01, after you chose a larger Scope Width. The original only
reserves memory for the old Width at power-on. Switch the Scope off and on. Versions 1.02 and 2 do not need this.

The Width shows in the picture itself, so the computer knows it, unless the Scope used a larger one since it was
switched on. Then say it yourself, with `--width` or in the window.

## Samples are missing in a recording

The program says so at the end. There are two reasons:

- **The computer was too busy.** Close other programs.
- **The Scope was busy with a file.** It cannot sample meanwhile, as when you save or load a state on it. An early version 2
  also does this when you change something in its Settings screen. Leave it alone during a recording.

Of the first kind the program knows how many there are. A `.wav` file has them filled up, so the time stays right. Of the
second kind it does not know that, so the time after it is a little too early.

## This Scope has its original firmware

That message means that the command needs [version 2](../README.md#two-lines-of-firmware). `measure`, `save`, `record` to
a `.csv` file, the window and the terminal view work without it.

## An early version 2

The first version 2 on a real Scope still calls itself v5.0. The program says "This Scope has an early version 2, which
calls itself v5.0." It is the same line as version 2, but older. With it:

| Works | Does not work |
|---|---|
| the picture and the measurements | the other tabs and screens |
| all settings of the scope screen, in both directions | `screen`, `state`, `voltmeter`, `spectrum`, `tuner`, `lissajous` |
| recording every sample | the settings of the other screens |

For the rest you need the [newest version 2](../README.md#on-the-scope) on the Scope.

## Report a problem

Open [an issue](https://github.com/Chri5thian/labor-scope-firmware/issues/new) (this needs a GitHub account) and write:

- what you did, what you expected, and what happened instead;
- your system, such as Windows 11;
- what `labor-scope --version` says;
- the version that the Scope shows under Settings, or that it also happens with `--demo`.

Everybody can read it, so leave out what is private.
