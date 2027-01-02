# The plugin for music programs

**Labor Scope In** puts the channels of the Scope on a track of your music program, over the USB cable. Your audio
interface stays the one you use: the plugin needs no audio driver of its own.

It is a CLAP plugin, for Windows, macOS and Linux. Bitwig Studio, REAPER, FL Studio and others can use those. Ableton Live
cannot.

It needs [version 2 of the firmware](../README.md#which-firmware-can-do-what), as the original does not send every sample.

## Use it

1. [Install the program](install.md). The plugin comes with it.
2. Connect the Scope.
3. Put **Labor Scope In** on an audio track, as an audio effect. If your program does not list it, let it look for new plugins.
4. Choose the **Channel**:

   | Channel | What you hear |
   |---|---|
   | 1, 2 or 3 | That one, left and right |
   | 1 + 2 stereo | Channel 1 left and channel 2 right |

For more channels at the same time, put the plugin on more tracks. They share the one connection to the Scope.

**To record it,** make a second audio track that takes the first one as its input, and record there. The sound starts in the
plugin, so the input of its own track has nothing to record.

**Before you export a song,** record the sound of the Scope like that. An export is faster than real time, and the Scope is not.

**Channel 3 is the audio output of the Labor.** If your speakers play it and a microphone goes into the Labor, it can howl.

## The window next to it

The [window](window.md) or the [terminal view](terminal.md) can be open at the same time. You see the waves and change the
settings there, while the sound goes on.

The first program that connects shares the Scope with the others on your computer. If you close that one, another takes over,
and the sound stops for about a second. So **before you record, start the plugin first**, and then the window. Or leave the
window open.

This needs the same release of all programs: one from before this cannot share.

## What it tells

The plugin has no window of its own. Its second value, **Scope**, says how the connection is:

| Scope | What to do |
|---|---|
| Connected | |
| Not found | Is it on, and connected with a cable that also carries data? The plugin keeps looking |
| In use by another program | Close the program that uses the port, such as an older Labor Scope or a serial monitor. The plugin then takes over |
| No right to use the port | [Add yourself to a group](troubleshooting.md#cannot-open-the-port), on Linux |
| More than one Scope | Leave one connected |
| Needs firmware version 2 | |

The Scope is free again when you switch the plugin off or remove it. Turning down the track is not enough.

## How good it sounds

- **Level:** 10 V is full scale, as in a recording. A signal of 10 V from top to bottom is at -6 dB.
- **Noise:** the Scope measures in steps of 5 mV, and has 6 to 8 mV of noise itself. That is about 60 dB below full scale: fine
  for samples and lo-fi, but an audio interface is much better. More bits would not help, as the noise is larger than the steps.
- **Delay:** about 6 ms, and one block of your music program. It gets longer by itself if the sound would stop otherwise.
- **Pitch:** right. The plugin follows the clock of the Scope, which makes 48048 samples a second, and works at every sample
  rate.
- **Steady voltages** such as CV come through on channels 1 and 2, if your music program lets them.

While the plugin is on, the Scope does not remember changed settings for the next time you switch it on. It saves them once
you switch the plugin off. Loading or saving a **state** gives a short gap in the sound.

## Where it is

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\Programs\Common\CLAP` |
| macOS | `~/Library/Audio/Plug-Ins/CLAP` |
| Linux, with a package | `/usr/lib/clap` |
| Linux, with `install.sh` | `~/.clap` |

With the `.dmg` for macOS, drag `Labor Scope In.clap` to that folder yourself. In the Finder: Go, Go to Folder. If macOS refuses
it: `xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/"Labor Scope In.clap"`.

To remove only the plugin, delete `Labor Scope In.clap` there.

## Build it yourself

    cd rust/labor-scope-plugin
    cargo build --release

Then copy the library from `target/release` to the folder above, as `Labor Scope In.clap`. On a Mac it must be a folder:
`packaging/plugin.sh` makes that.
