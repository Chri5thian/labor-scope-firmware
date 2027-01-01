# The Python library

Reads and records the three channels of a Labor Scope over USB from a Python program, and changes its
settings.

You do not need a Scope to try it: with `Scope(demo=True)` the library makes up signals. All examples on
this page work that way.

- [What it can do](#what-it-can-do)
- [Install](#install)
- [First steps without a Scope](#first-steps-without-a-scope)
- [With a Scope](#with-a-scope)
- [Programs to start from](#programs-to-start-from)
- [Settings](#settings)
- [The picture of the scope screen](#the-picture-of-the-scope-screen)
- [Recording](#recording)
- [Live samples](#live-samples)
- [Missing samples and gaps](#missing-samples-and-gaps)
- [WAV and CSV files](#wav-and-csv-files)
- [Working with numpy](#working-with-numpy)
- [Original firmware](#original-firmware)
- [Common problems](#common-problems)
- [Reference](#reference): every class, method, unit and error

## What it can do

The firmware is the program inside the Scope. Under Settings the Scope shows which version it has. Version 2
is the one of this project, see [Which firmware can do what](../README.md#which-firmware-can-do-what).

| | Original firmware (1.0) and version 1 | Version 2 |
|---|---|---|
| Find connected Scopes: `find()` | yes | yes |
| Read the picture of the scope screen: `read()` | yes, but you have to [say how the Scope is set](#original-firmware) | yes |
| Read all settings: `settings` | no, it is `None` | yes |
| Change settings and open other screens: `set()` | no | yes |
| Save and load the 8 states: `save_state()`, `load_state()` | no | yes |
| Record every sample, 48048 a second: `record()`, `record_to()` | no | yes |
| Get the samples live: `stream()` | no | yes |

An early version 2 calls itself v5.0 on the Scope. With that one the scope screen and recording work, but not
the other screens and the states.

The library can open the voltmeter, the tuner, the spectrum and the Lissajous figure on the Scope and change
their settings, but it does not read the numbers on those screens. Calculate them from a recording, as in
[Working with numpy](#working-with-numpy).

## Install

### 1. Install Python

You need Python 3.10 or later. Get it from [python.org](https://www.python.org/downloads/) or, on Linux, from
your system. Check it in a terminal (on Windows: PowerShell):

| Windows | macOS and Linux |
|---|---|
| `py --version` | `python3 --version` |

On Debian and Ubuntu also install `python3-venv`.

### 2. Make a place for your own programs

Make a new folder, for example `scope-programs`, and open a terminal in it. This makes a Python of its own in that
folder, so that nothing else on your computer changes:

| Windows | macOS and Linux |
|---|---|
| `py -m venv .venv` | `python3 -m venv .venv` |

**From here on this page just says `python`. Type `.venv\Scripts\python` on Windows and `.venv/bin/python` on
macOS and Linux instead.**

### 3. Install the library

There are two ways. Both also install numpy, which the library needs.

**With a file that GitHub has built.** You need a GitHub account, and nothing else.

1. Sign in on GitHub, open [Actions](https://github.com/Chri5thian/labor-scope-firmware/actions), and then the newest
   run with a green mark.
2. At the bottom, under Artifacts, take the one for your computer:

   | Your computer | Artifact |
   |---|---|
   | Windows | `python-windows-latest` |
   | Linux on an Intel or AMD processor | `python-ubuntu-22.04` |
   | Linux on an ARM processor | `python-ubuntu-22.04-arm` |
   | Mac with Apple silicon (M1 and later) | `python-macos-latest` |

3. Unpack the ZIP file. It has one file that ends in `.whl`.
4. Install that, with your own path: `python -m pip install path/to/the-file.whl`

One file works for all versions of Python from 3.10 on. Those for Linux are made on Ubuntu 22.04. If one does not install
or start on an older Linux or on a Mac with an Intel processor, build it yourself. Once there is a release, the same
files are also on the [releases](https://github.com/Chri5thian/labor-scope-firmware/releases) page.

**Or build it yourself.** This takes a few minutes the first time.

1. Install the build tools of your system:
   - Windows: the "Desktop development with C++" part of the Visual Studio Build Tools. The installer of Rust offers to
     install them.
   - macOS: `xcode-select --install`
   - Debian and Ubuntu: `sudo apt install build-essential`
2. Install [Rust](https://rustup.rs). If you have it already: `rustup update`. Open a new terminal, and check it with
   `cargo --version`.
3. Get the source: on the [page of this project](https://github.com/Chri5thian/labor-scope-firmware), the green button
   Code, then Download ZIP. Unpack it. Or use git.
4. Back in your own folder, install the library from `rust/labor-scope-python` in that source, with your own path:
   `python -m pip install path/to/rust/labor-scope-python`

To get a newer version later, get the file or the source again and repeat the `pip install` line.

### 4. Check it

    python -c "from labor_scope import Scope; print(Scope(demo=True).read().measure()[0])"

This measures a made-up sine wave:

```text
Measurement(min=-4.026, max=4.027, peak_to_peak=8.053, mean=-0.006, rms=2.885, frequency=440.000, clipped=False)
```

The voltages can differ a little each time.

## First steps without a Scope

Save this as `first.py` in your folder:

```python
from labor_scope import Scope

with Scope(demo=True) as scope:
    take = scope.record(2.0)

print(take.volts.shape)
for channel in take.measure():
    print(channel)
```

Run it with `python first.py`. After two seconds you see:

```text
(3, 96096)
Measurement(min=-4.999, max=4.999, peak_to_peak=9.998, mean=0.000, rms=3.142, frequency=440.000, clipped=False)
Measurement(min=-4.000, max=3.999, peak_to_peak=7.999, mean=0.002, rms=2.309, frequency=220.000, clipped=False)
Measurement(min=1.000, max=2.999, peak_to_peak=1.999, mean=2.000, rms=2.121, frequency=None, clipped=False)
```

What happens here:

- `with Scope(demo=True) as scope:` opens the made-up Scope. At the end of the `with` block the connection
  closes by itself, also after an error.
- `scope.record(2.0)` waits two seconds and gives back every sample. A sample is one reading of the voltage.
- `take.volts` has a row for each of the 3 channels, with 96096 samples in it.
- `take.measure()` measures each channel. Volts and hertz. The third has no frequency (`None`), because its wave is
  too slow for two seconds.

The made-up signals are a sine of 440 Hz on channel 1 that slowly gets louder and softer, a sawtooth of 220 Hz
from -4 to 4 V on channel 2, and a slow wave from 1 to 3 V on channel 3. A made-up recording always starts at
the same point, so it is the same every time.

The demo does what version 2 does, so it also has all settings and states. It is a little simpler: for example,
it never misses a sample, takes any whole number as the time, and ignores the trigger and AC coupling.

Python counts from 0. So `take.volts[0]` and `take.measure()[0]` are channel 1. The settings count from 1 as on
the Scope: `range1` is channel 1.

## With a Scope

1. Connect the Scope to the computer with a USB cable and switch it on.
2. Close other programs that use the Scope. Only one at a time can.
3. See whether the computer finds it:

   ```python
   from labor_scope import find

   print(find())
   ```

   This shows the name of its port: on Windows such as `['COM7']`, on Linux such as `['/dev/ttyACM0']`, on a Mac
   a name that starts with `/dev/cu.`. An empty list `[]` means that there is none, see
   [Common problems](#common-problems).
4. Leave out `demo=True`:

   ```python
   from labor_scope import Scope

   with Scope() as scope:
       print(scope.settings is not None)  # True: version 2, False: the original firmware or version 1
       print(scope.read().measure()[0])
   ```

With more than one Scope, say which one: `Scope("COM7")`.

On the Scope, channel 1 is the input IN1 and channel 2 is IN2. Channel 3 has no input. It is the audio output of
the Labor, so its height follows the volume knob there. Only connect signals of the Labor between -10 and
+10 V, so not its 12 V supplies.

To use the same program with and without a Scope, as the examples below do:

```python
import sys

from labor_scope import Scope

scope = Scope(demo="--demo" in sys.argv)
```

## Programs to start from

They are in [examples](../rust/labor-scope-python/examples). Copy one to your folder and change what you like. Each
works with `--demo`, and without it with a Scope that has version 2.

| Program | What it does | Also needs |
|---|---|---|
| [plot.py](../rust/labor-scope-python/examples/plot.py) | records 0.02 seconds and draws the three channels | matplotlib |
| [log_voltage.py](../rust/labor-scope-python/examples/log_voltage.py) | writes the mean voltage of each channel to a file, every second until Ctrl+C | |
| [spectrum.py](../rust/labor-scope-python/examples/spectrum.py) | prints the strongest frequencies of a channel | |

    python -m pip install matplotlib
    python plot.py --demo
    python log_voltage.py --demo
    python spectrum.py 2 --demo

The last one shows the tones in the sawtooth on channel 2:

```text
   220.0 Hz  2.546 V
   440.0 Hz  1.273 V
   660.0 Hz  0.849 V
   880.0 Hz  0.637 V
  1100.0 Hz  0.509 V
```

## Settings

*Needs version 2.*

`scope.settings` has all settings as they are now, by name. Both names and values are text:

```python
from labor_scope import Scope

scope = Scope(demo=True)
print(scope.settings["time"], scope.settings["range1"])
for name, value in scope.settings.items():
    print(name, "=", value)
```

```text
1ms 5V
run = running
time = 1ms
width = 512
...
```

`scope.set()` changes one or more. They change on the Scope at once:

```python
now = scope.set(time=5, range2="500mV", offset=-1.2)
print(now["time"], now["range1"], now["range2"], now["offset1"], now["offset3"])
```

```text
5ms 5V 500mV -1.2V -1.2V
```

How to write them:

- **Names.** In `set()` write an underscore where the name has a hyphen, as Python does not allow a hyphen
  there: `scope.set(lissajous_time=500)`. In `settings` the name keeps its hyphen:
  `scope.settings["lissajous-time"]`.
- **Channels.** Names that end in 1 also exist with 2 and 3. Without a number, as `offset` above, it is for all
  three.
- **Volts.** `0.5`, `"0.5V"` and `"500mV"` are the same.
- **Time.** `5`, `"5ms"`, and `"2s"`. A whole number: `5` is right, `5.0` is not.
- **On and off.** `"on"` and `"off"`, not `True` and `False`.

What happens with a wrong value:

- A name or word that does not exist is a `ValueError`, and then nothing changes at all. The text of the error says what you
  can choose from.
- A number that is too large or too small becomes the nearest one that is possible, without an error:
  `scope.set(time=9999)` gives `2000ms`. So look at what `set()` gives back.

To put everything back after a change, give the old settings back:

```python
before = scope.settings
scope.set(time=50, show="1+2")
scope.set(**before)
```

### All settings

The scope screen:

| Name | Values | What it is |
|---|---|---|
| `run` | `running`, `stopped` | stopped keeps the picture as it is |
| `time` | 1 to 2000 | milliseconds per grid line |
| `width` | 128, 256, 512 | columns in a picture. On the Scope this is Scope Width x1, x2 and x4 |
| `channel` | 1, 2, 3 | the channel that the knob of the Scope changes |
| `show` | `one`, `1+2`, `1+3`, `2+3` | which channels are on the screen. `one` is that of `channel` |
| `mode` | `auto`, `normal`, `single` | `auto` always draws, `normal` waits for the trigger, `single` takes one picture and stops |
| `edge` | `rising`, `falling`, `both` | the trigger: in which direction the signal passes the level |
| `level` | -20 to 20 V | the trigger: at which voltage |
| `source` | 1, 2, 3 | the trigger: on which channel |
| `position` | 0 to `width` | columns before the trigger |
| `scroll` | -192 to 192 at width 512, -64 to 64 at 256, 0 at 128 | which part of the width the screen of the Scope shows, in columns from the middle |
| `grid` | `off`, `cross`, `dots`, `on` | the lines behind the picture |
| `measure` | `vmin`, `vmax`, `vavg`, `vpp`, `vrms` | the number on the screen |
| `range1` | `5V`, `4V`, `3V`, `2V`, `1V`, `500mV`, `200mV`, `100mV` | volts per grid line |
| `offset1` | -20 to 20 V | moves the wave up or down |

All screens but the voltmeter:

| Name | Values | What it is |
|---|---|---|
| `coupling1` | `dc`, `ac` | `ac` takes the steady part out of the signal |

What the Scope shows:

| Name | Values | What it is |
|---|---|---|
| `screen` | `scope`, `lissajous`, `spectrum`, `voltmeter`, `tuner`, `state`, `settings`, `menu` | the screen that is open. Setting it opens that screen |

Lissajous:

| Name | Values | What it is |
|---|---|---|
| `lissajous-run` | `running`, `stopped` | |
| `lissajous-time` | 10 to 8000 | milliseconds of signal in the figure. It takes the next time that is possible: 777 becomes 1000 |
| `lissajous-channel` | 1, 2, 3 | the channel that the knob changes |
| `lissajous-axes` | `1+2`, `1+3`, `2+3` | the first goes sideways, the second up |
| `lissajous-draw` | `dots`, `lines` | |
| `lissajous-grid` | `off`, `cross`, `dots`, `on` | |
| `lissajous-range1` | as `range1` | |
| `lissajous-offset1` | -20 to 20 V | |

Spectrum:

| Name | Values | What it is |
|---|---|---|
| `spectrum-run` | `running`, `stopped` | |
| `spectrum-channel` | 1, 2, 3 | |
| `spectrum-scale` | `linear`, `log` | of the height |
| `spectrum-top` | 1 to 10 V | the top of the screen, when the scale is linear |
| `spectrum-frequency` | `linear`, `log` | of the frequency |
| `spectrum-max` | 1500, 3000, 6000, 12000, 24000 | hertz at the right side |
| `spectrum-block` | 256, 512, 1024, 2048, 4096 | samples per calculation. More is finer but slower |
| `spectrum-grid` | `off`, `on` | |
| `spectrum-cursor` | 0 to 127 | its column |

Voltmeter and tuner:

| Name | Values | What it is |
|---|---|---|
| `voltmeter-channel` | 1, 2, 3 | |
| `voltmeter-mode` | `mean`, `rms` | |
| `tuner-channel` | 1, 2, 3 | |

Settings:

| Name | Values | What it is |
|---|---|---|
| `brightness` | 0 to 100 | of the display, in percent |
| `dim` | `off`, `10s`, `30s`, `1m`, `2m`, `5m`, `10m`, `15m`, `20m`, `25m`, `30m` | when the display dims if nobody touches the Scope |
| `screensaver` | as `dim` | when the screen saver starts |
| `fine-time` | `off`, `on` | with `on`, `time` can be every whole number. With `off` it is 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000 or 2000, and another number becomes the next one up |
| `trigger-off` | `100ms`, `200ms`, `500ms`, `1s`, `2s`, `never` | from this `time` on the Scope draws column by column and does not wait for the trigger |

Some change another one too: a new `width` puts `position` in the middle and can move `scroll`, a new `channel`
also becomes the `source` while `show` is `one`, a new `mode` can start a Scope that is stopped, and a change of
`fine-time` puts `time` at 1. When you give them together in one `set()`, the library does them in an order in
which you get what you asked for.

The Scope keeps `width` and those of the last table when it is switched off. It saves them 2 seconds after the last
change, or after the recording if there is one.

### States

The Scope has 8 places to keep the settings of its measuring screens:

```python
scope.save_state(1)
scope.set(time=100, range="1V")
now = scope.load_state(1)  # everything is back
print(now["time"])
```

- `save_state()` does not replace a state that is filled. It gives an `OSError` then. To replace it:
  `scope.save_state(1, overwrite=True)`.
- `load_state()` of an empty state is an `OSError`.
- Loading also opens the measuring screen that belongs to the state.
- `width`, `brightness`, `dim`, `screensaver`, `fine-time` and `trigger-off` are not in a state.
- Do not save or load a state during a recording: the Scope misses samples meanwhile.
- The states of the demo are gone when it closes.

## The picture of the scope screen

`scope.read()` gives the picture that the Scope has now. It is quick, and it works with every firmware. For exact
measurements a [recording](#recording) is better.

```python
from labor_scope import Scope

scope = Scope(demo=True)
picture = scope.read()
print(picture.low.shape, picture.high.shape, picture.time.shape)
print("channel 2, first column:", picture.low[1, 0], "to", picture.high[1, 0], "volts")
print("the picture is", picture.time[-1], "seconds long")

first, second, third = picture.measure()
print(first.frequency, first.peak_to_peak)
```

A picture has 128, 256 or 512 columns (`width`). One column holds as many samples as the `time` setting says, so 5
samples at 5 ms. The picture has the lowest and the highest volts of each column, as the samples in between are not
sent. That is why there are two arrays, `low` and `high`. At `time=1` they are the same.

The length of the picture in seconds is about `width` x `time` / 48048. At 512 columns and 5 ms that is 0.053
seconds.

Good to know:

- All volts are those at the input. The library takes the range and offset out again. With AC coupling the steady
  part is missing, as on the screen.
- The Scope only makes new pictures while its scope screen is open and running: `scope.set(screen="scope",
  run="running")`. Otherwise you get the last one again.
- If the signal is much larger than the range, it is cut off, and `clipped` is `True` in the measurement. This
  starts at about 6 times the range without an offset: at ±6.5 V for a range of 1 V. Choose more volts per line.
- To draw it, fill the space between both: `plt.fill_between(picture.time, picture.low[0], picture.high[0])`.

### Measurements

`measure()` gives a list of three: one [`Measurement`](#measurement) per channel, with `min`, `max`, `peak_to_peak`,
`mean`, `rms`, `frequency` and `clipped`.

`mean`, `rms` and `frequency` are `None` when there is no certain value:

- `frequency` needs at least two whole waves, higher than 0.1 V. Take a larger `time` or a longer recording for a
  slow wave.
- In a picture all three can be `None` when `time` is too large for the signal, as the library then only knows
  the lowest and the highest volts of each column. Take a smaller `time`, or record.
- In a picture `mean` and `rms` are also `None` when the signal is `clipped`.
- In a recording of more than about 20 seconds all three are `None`. Measure a part with
  [numpy](#working-with-numpy).

So check for it before you calculate with it: `if first.frequency is not None:`

## Recording

*Needs version 2.*

A recording has every sample of all three channels, 48048 a second. It works on every screen of the Scope. The
volts are those at the inputs: the range, the offset and the coupling do not change them.

### In memory

```python
from labor_scope import Scope

scope = Scope(demo=True)
take = scope.record(0.5)
print(take.volts.shape, take.rate, take.gaps)
print(take.time[:3])
take.save("take.wav")
take.save("take.csv")
```

```text
(3, 24024) 48048.04804804805 []
[0.00000e+00 2.08125e-05 4.16250e-05]
```

`record()` comes back when the time is over. It takes about 75 MB of memory per minute. Ctrl+C stops the program as
usual, and then the recording is lost. For anything long, record to a file.

### To a file

```python
done = scope.record_to("long.wav", seconds=2)
print(done)
print(done.seconds, done.lost, done.gaps)
```

```text
Recorded(seconds=2.0, lost=0, gaps=0)
1.999998 0 0
```

The samples go straight to the file, so memory does not fill up. A name that ends in `.wav` makes a WAV file, any
other name makes a CSV file.

Without `seconds` it goes on until you press Ctrl+C, and after that your program goes on with the next line:

```python
# scope.record_to("until-i-stop.csv")
```

| | Ctrl+C |
|---|---|
| `record_to(name)` | ends the recording, and the program goes on |
| `record_to(name, seconds=60)` | ends the program with `KeyboardInterrupt`. The file is good up to there |
| `record(60)` | ends the program with `KeyboardInterrupt`. Nothing is kept |

If the connection breaks, the file is also good up to there, and the error says how many seconds were saved.

A file is never replaced, unless you ask for it with `overwrite=True`. Otherwise you get a `FileExistsError`.

## Live samples

*Needs version 2.*

`scope.stream()` gives the samples in small blocks as they come. Use it to react while it happens:

```python
from labor_scope import Scope

scope = Scope(demo=True)
for block in scope.stream():
    if block.volts[2].max() > 2.5:
        print("channel 3 is above 2.5 V after", round(block.time[-1], 1), "seconds")
        break
```

```text
channel 3 is above 2.5 V after 0.2 seconds
```

- Each block is a [`Take`](#take), the same as what `record()` gives. Its length differs: it has what came in since the
  last one.
- `block.time` goes on from block to block. The first sample of the recording is at 0.
- The recording stops when the loop ends, with `break` or with an error.
- The Scope keeps about half a second of samples. If your loop needs more time than that for one block,
  samples are lost. So no `time.sleep(1)` in it, and no slow drawing.

If you put the stream in a variable, the recording goes on after the loop. Then close it yourself:

```python
stream = scope.stream()
block = next(stream)
stream.close()
```

There can be one recording at a time. A second one gives an `OSError`: `This Scope is recording already.` Other
things can go on: `read()`, `set()` and `settings` also work during a recording, also from another thread.

## Missing samples and gaps

Normally there are none, and `gaps` is empty. Samples can be missing for two reasons:

1. **The computer was too slow**, and the Scope had no room left. The library knows how many are missing. It puts the last
   value before it in their place, so that the time stays right.
2. **The Scope itself did not sample for a moment**, as when it saves or loads a state. It does not know for how long.
   Nothing is filled in, so the time after it is a little too early.

`take.gaps` is a list with a pair for each place: the number of the first sample after it, and how many are missing.
That second number is `None` for the second reason. For example, `[(310, 300), (315, None)]` means: samples 10 to 309
are filled in, and just before sample 315 an unknown number is missing.

```python
from labor_scope import Scope

take = Scope(demo=True).record(0.1)
for index, missing in take.gaps:
    if missing is None:
        print("the Scope missed some before", take.time[index])
    else:
        print(missing, "samples are filled in before", take.time[index])
```

`record_to()` only counts: `lost` is the number of samples for the first reason, `gaps` the number of places for the
second.

In blocks of a stream the numbers count from the start of that block, and the filled-in samples are at its start.

The variant of the firmware that runs from RAM only, without installing it, has room for about a hundredth of a
second instead of half a second. Expect lost samples there.

## WAV and CSV files

Both always start at 0 seconds, also when you save one block of a stream.

| | WAV | CSV |
|---|---|---|
| Good for | sound programs, numpy | spreadsheets, short recordings |
| Size | about 35 MB per minute | about 85 MB per minute |
| Longest | 2 hours | no limit |
| Missing samples | filled in | left out, so the time jumps |

**WAV**: three channels, 32 bit floating point, 48048 samples a second. The values are volts / 10, so that 10 V is full
scale, as loud as sound can be. Above that the numbers go on, but a sound program may cut them off.

**CSV**: text with a line per sample. Seconds with 7 decimals, volts with 3:

```text
time_s,ch1_v,ch2_v,ch3_v
0.0000000,0.000,-4.000,2.000
0.0000208,0.230,-3.963,2.000
```

There is always a point in the numbers and a comma between them. In some countries a spreadsheet expects it the
other way: choose that when you open the file. An unknown gap (`None`) does not show in either file.

To read them back into Python:

```python
import numpy as np

from labor_scope import Scope

take = Scope(demo=True).record(0.1)
take.save("short.wav")
take.save("short.csv")

volts = np.fromfile("short.wav", "<f4", offset=44).reshape(-1, 3).T * 10
print(volts.shape)

time, *channels = np.loadtxt("short.csv", delimiter=",", skiprows=1).T
print(len(time), len(channels))
```

```text
(3, 4805)
4805 3
```

The first way is only for WAV files of this library. The `wave` module of Python may refuse them, as it does not
know floating point. `scipy.io.wavfile.read("short.wav")` works too, if you install scipy.

## Working with numpy

`volts`, `time`, `low` and `high` are ordinary numpy arrays. `take.volts[0]` is channel 1.

```python
import numpy as np

from labor_scope import Scope

scope = Scope(demo=True)
take = scope.record(1.0)
one, two, three = take.volts

# A part: from 0.2 to 0.3 seconds
part = (take.time >= 0.2) & (take.time < 0.3)
print("highest in that part:", round(float(one[part].max()), 2))

# When a signal passes 2.5 V upwards
up = np.flatnonzero((three[:-1] < 2.5) & (three[1:] >= 2.5))
print("passes 2.5 V at", take.time[up + 1].round(3))

# The voltmeter: mean and RMS
print("mean", round(float(two.mean()), 2), "RMS", round(float(np.sqrt((two**2).mean())), 2))

# Keep one of every 48, for a smaller graph
print(one[::48].shape)
```

```text
highest in that part: 4.56
passes 2.5 V at [0.167]
mean 0.0 RMS 2.31
(1001,)
```

- For frequencies, see [spectrum.py](../rust/labor-scope-python/examples/spectrum.py). A recording of 1
  second can tell tones apart that are about 2 Hz or more from each other. Longer is finer. Above 24 kHz nothing can be seen.
- For a Lissajous figure draw one channel against another: `plt.plot(one, two)`.
- All blocks of a stream in one array: `np.concatenate([block.volts for block in blocks], axis=1)`.
- The volts are 32 bit numbers, in steps of 0.001 V. For long sums use `one.astype(float)`.

## Original firmware

With the original firmware, and with version 1, only `find()` and `read()` work. `scope.settings` is `None`, and the rest
gives an `OSError` that says so.

That firmware sends its picture without saying how it is set. So look at the Scope, and give the same values:

```python
from labor_scope import Scope

scope = Scope(demo=True)
picture = scope.read(range=("5V", "500mV", "1V"), offset=0, time=10, width=256)
```

| | What to give | If you leave it out |
|---|---|---|
| `range` | Range: `"500mV"` or `0.5` | 5 V |
| `offset` | Offset in volts, as a number: `-1.2` | 0 |
| `time` | Time in milliseconds | 1 |
| `width` | 128, 256 or 512, for Scope Width x1, x2 or x4 | as the picture shows |

One value of `range` or `offset` is for all channels. For different ones give three. If they are not the same as on the
Scope, the volts and the seconds are wrong, without an error. With version 2, and in the demo, the library knows
better and ignores them.

- If the Scope is stopped, give the settings as they were when it stopped.
- The Scope does not hold its picture while it is read. `picture.torn` is `True` when it changed meanwhile, so that it
  can be of two moments. Read again, or stop the Scope for a clean one.
- To see several pictures, call `read()` in a loop. There are gaps between them, and the Scope repeats a
  picture until it has a new one.
- Switch the Scope off and on after you choose a larger Scope Width there.

[When something does not work](troubleshooting.md#the-values-are-wrong) has more about this.

## Common problems

**While installing**

| What you see | What to do |
|---|---|
| `cargo` or `rustc` is not found | Install Rust (step 3), and open a new terminal. |
| `linker link.exe not found` on Windows | Install the C++ build tools of step 3. |
| `linker cc not found` on macOS or Linux | Install the build tools of step 3. |
| The Rust code does not compile | Your Rust may be too old: `rustup update`. |
| `No module named 'labor_scope'` | You started another Python. Use the one in `.venv`, see step 2. |

**While connecting**

| What you see | What to do |
|---|---|
| `No Labor Scope found.` | Is the Scope on? Does the cable also carry data? Some only charge. |
| `More than one Labor Scope found. Choose a port` | Give one of the names in the message: `Scope("COM7")`. |
| `Cannot open COM7. Is another program using the Scope?` | Close the other program, such as the window of `labor-scope`, or a Python that is still open. Or the name is wrong: try `find()`. |
| `Your user may not use serial ports.` on Linux | `sudo usermod -aG dialout $USER`, and log in again. On some systems the group is `uucp`. |
| `The Scope does not answer.` or `The connection to the Scope is lost.` | Check the cable. Close this `Scope` and open a new one. |

**While using it**

| What you see | What to do |
|---|---|
| `This Scope has its original firmware, which cannot ...` | That needs version 2, see [What it can do](#what-it-can-do). |
| `This Scope has an early version 2, which calls itself v5.0.` | Install the newest firmware on it. The scope screen and recording do work. |
| `The Scope gave an answer that this version does not know.` | The library is older than the firmware. Install the newest one. |
| `This Scope is recording already.` | A stream is still open. Call its `close()`. |
| `This Scope is closed.` | You use it after the end of its `with` block. |
| The picture stays the same | The Scope is stopped, shows another screen, or waits for a trigger: `scope.set(screen="scope", run="running", mode="auto")`. |
| `frequency`, `mean` or `rms` is `None` | See [Measurements](#measurements). |
| Volts or hertz are wrong with the original firmware | Give `read()` the same settings as on the Scope. |
| `clipped` is `True` | Choose a range with more volts per line. |
| Channel 3 changes when nothing in the circuit does | It follows the volume knob of the Labor. |
| `unknown format: 3` | That is the `wave` module of Python. See [WAV and CSV files](#wav-and-csv-files). |

To catch an error in your program:

```python
from labor_scope import Scope

try:
    with Scope("no-such-port") as scope:
        print(scope.read().measure())
except ConnectionError as error:
    print("No connection:", error)
```

## Reference

Python also shows this text itself: `help(labor_scope.Scope)`. Editors such as VS Code know all names and types.

Everything after a `*` has to be given by name, as in `save_state(1, overwrite=True)`.

### find

`find() -> list[str]`

The names of the serial ports of all connected Scopes. Empty if there are none. It only looks at the list of ports and
does not open one.

### Scope

`Scope(port=None, *, demo=False)`

Opens the Scope on `port`, a name as `find()` gives it. Without `port` it opens the only one that is connected. With
`demo=True` it makes up signals. `port` and `demo=True` together is a `ValueError`. No connection is a
`ConnectionError`.

Use it in a `with` block, or call `close()` at the end. Threads can share one `Scope`.

| Member | Gives | What it does |
|---|---|---|
| `settings` | `dict[str, str]` or `None` | all [settings](#all-settings) as they are now. `None` with the original firmware. An early version 2 only has those of the scope screen and `coupling` |
| `set(**changes)` | `dict[str, str]` | changes [settings](#settings), and gives all as they became |
| `load_state(number)` | `dict[str, str]` | loads [state](#states) 1 to 8, and gives all settings as they became |
| `save_state(number, *, overwrite=False)` | nothing | saves the settings in state 1 to 8 |
| `read(*, range=None, offset=None, time=None, width=None)` | [`Picture`](#picture) | the picture of the scope screen. The arguments are only for the [original firmware](#original-firmware) |
| `record(seconds)` | [`Take`](#take) | records so many seconds into memory |
| `record_to(path, seconds=None, *, overwrite=False)` | [`Recorded`](#recorded) | records to a `.wav` or CSV file, without `seconds` until Ctrl+C |
| `stream()` | [`Stream`](#stream) | records, and gives blocks as they come |
| `close()` | nothing | ends the connection and the recording. Calling it twice does no harm |

`seconds` can be a fraction, and has to be more than 0. For a WAV file it is at most 7200. `path` is text or a
`pathlib.Path`.

### Picture

What `read()` gives.

| Member | Type and shape | What it is |
|---|---|---|
| `low` | `float32`, (3, columns) | lowest volts per column |
| `high` | `float32`, (3, columns) | highest volts per column |
| `time` | `float64`, (columns,) | seconds from the first column |
| `torn` | `bool` | the picture changed while it was read. Always `False` with version 2 |
| `measure()` | list of 3 [`Measurement`](#measurement) | one per channel |

### Take

What `record()` gives, and each block of a stream.

| Member | Type and shape | What it is |
|---|---|---|
| `volts` | `float32`, (3, samples) | volts at the inputs |
| `time` | `float64`, (samples,) | seconds from the start of the recording |
| `rate` | `float` | samples per second: 48048.048... |
| `gaps` | `list[tuple[int, int \| None]]` | [where samples are missing](#missing-samples-and-gaps): the first sample after it, and how many, or `None` if that is not known |
| `measure()` | list of 3 [`Measurement`](#measurement) | one per channel. Above about 20 seconds only `min`, `max` and `peak_to_peak` |
| `save(path, *, overwrite=False)` | nothing | saves it as [WAV or CSV](#wav-and-csv-files) |

### Stream

What `stream()` gives. Use it in a `for` loop, or with `next(stream)`. Each time it waits for at least one sample and
gives a [`Take`](#take). `close()` ends the recording, and after that the loop ends too. It also ends by itself when
nothing uses the stream any more.

### Recorded

What `record_to()` gives.

| Member | Type | What it is |
|---|---|---|
| `seconds` | `float` | length of the recording |
| `lost` | `int` | samples that are missing because the computer was too slow. They count in the time |
| `gaps` | `int` | places where the Scope itself missed samples |

### Measurement

One channel, over the whole picture or recording.

| Member | Type | What it is |
|---|---|---|
| `min`, `max` | `float` | lowest and highest volts |
| `peak_to_peak` | `float` | the difference, in volts |
| `mean` | `float` or `None` | the average, in volts |
| `rms` | `float` or `None` | the effective voltage, in volts. Of the whole signal, with its steady part |
| `frequency` | `float` or `None` | in hertz |
| `clipped` | `bool` | the signal is larger than the range allows, so the real lowest or highest is further out. Only in a picture: a recording does not depend on the range |

[Measurements](#measurements) tells when a value is `None`.

### Errors

| Error | When |
|---|---|
| `ConnectionError` | no Scope found, the port cannot be opened, the Scope does not answer, or the cable came loose |
| `FileExistsError` | the file is there already. Use `overwrite=True` or another name |
| `FileNotFoundError` | the folder of the file does not exist |
| `OSError` | another problem with a file, such as a full disk. And: the firmware cannot do this, there is a recording already, the state is empty, or the state is filled |
| `ValueError` | a wrong name or value of a setting, a state that is not 1 to 8, a wrong number of seconds, or the Scope is closed |
| `TypeError` | the wrong kind of value, such as text for `seconds` |
| `OverflowError` | a number that is far out of range for a state, such as -1 or 300 |
| `KeyboardInterrupt` | Ctrl+C, see [Recording](#to-a-file) |

The first three are also an `OSError`. So if you catch more than one, put `OSError` last.

To work on the library itself, see its [README](../rust/labor-scope-python/README.md#development).
