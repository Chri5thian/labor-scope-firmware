# The command line

Each command does one task and ends. That is useful for a quick look, and for scripts.

    labor-scope measure --demo

Every example on this page also works with `--demo`, without a Scope: the signals are made up. Each command
then starts anew, so a setting that you changed or a state that you saved is forgotten at the next one.

If you do not have the program yet: [install it](install.md). If the terminal does not know `labor-scope`, see
[here](troubleshooting.md#the-terminal-does-not-know-labor-scope).

## All commands

| Command | What it does | Original firmware, and version 1 | Version 2 |
|---|---|---|---|
| [`list`](#list) | shows the connected Scopes | yes | yes |
| [`measure`](#measure) | measures the picture on the Scope | yes | yes |
| [`save`](#save) | saves the picture | yes | yes |
| [`record`](#record) | records all channels | separate pictures, to `.csv` | every sample |
| [`settings`](#settings) | shows all settings | no | yes |
| [`set`](#set) | changes settings | no | yes |
| [`screen`](#screen) | shows or changes which screen is open | no | yes |
| [`state`](#state) | saves and loads the 8 states | no | yes |
| [`voltmeter`](#voltmeter) | mean and RMS voltage | no | yes |
| [`spectrum`](#spectrum) | the strongest frequencies | no | yes |
| [`tuner`](#tuner) | the note of each channel | no | yes |
| [`lissajous`](#lissajous) | saves a Lissajous figure | no | yes |
| `window`, or no command | opens [the window](window.md) | yes | yes |
| `watch` | opens [the terminal view](terminal.md) | yes | yes |
| `mcp` | runs the [MCP server](mcp.md) | yes | yes |
| `man` | shows the whole manual | yes | yes |

An early version 2, which calls itself v5.0, has the commands of the original, `record` with every sample, and
`settings` and `set` for the scope screen only.

`labor-scope --help` shows them all, and `labor-scope record --help` tells about one of them. `labor-scope man` has
all of that in one text, such as for `labor-scope man > manual.txt`. After an installation with a Linux package
`man labor-scope` shows it too.

## Options for every command

| Option | What it does |
|---|---|
| `--demo` | uses made-up signals instead of a Scope |
| `--port COM7` | which Scope, if more than one is connected. `list` shows the names |

The next four are only for the original firmware, which does not send its settings. Give what the Scope is set
to, or the volts and times are wrong. Version 2 says it itself, and then these do nothing.

| Option | What to give | Without it |
|---|---|---|
| `--range` | `5V`, `4V`, `3V`, `2V`, `1V`, `500mV`, `200mV` or `100mV`. One, or one per channel: `5V,1V,1V` | `5V` |
| `--offset` | volts from -20 to 20. One, or one per channel | `0` |
| `--time` | milliseconds from 1 to 2000 | `1` |
| `--width` | the Scope Width in columns: `128` (x1), `256` (x2) or `512` (x4) | `512`, or less if the Scope uses fewer |

    labor-scope measure --range 5V,500mV,1V --time 10

## Look and measure

### list

    > labor-scope list
    COM7

The name of the port is different on each computer. This command only looks for real Scopes, also with `--demo`.

### measure

Measures the picture of the scope screen as it is now. With version 2 the Scope makes new ones on every screen, and
with the original firmware only while its own scope screen is open.

    > labor-scope measure --demo
    Channel       Min       Max      Mean       P-P       RMS   Frequency
          1  -4.026 V   4.027 V  -0.006 V   8.053 V   2.885 V    440.0 Hz
          2  -4.000 V   3.985 V  -0.003 V   7.985 V   2.486 V    219.9 Hz
          3   2.011 V   2.045 V   2.028 V   0.034 V   2.028 V           -

P-P is from the lowest to the highest. A `-` means that it cannot be measured: there are no two whole waves in
the picture, or the Time setting is too slow for the signal. `OVER` means that the signal is larger than the
Range allows: choose a larger one.

### voltmeter

Measures for a second, or for as long as you say with `--seconds`. Ctrl+C stops earlier. Works on every screen of
the Scope, and the Range, offset and coupling do not count.

    > labor-scope voltmeter --seconds 3 --demo
    Channel       Mean     Lowest    Highest        RMS     Lowest    Highest
          1    0.004 V   -0.004 V    0.005 V    2.559 V    2.123 V    3.531 V
          2    0.000 V   -0.001 V    0.000 V    2.310 V    2.307 V    2.310 V
          3    2.164 V    1.015 V    2.984 V    2.166 V    1.015 V    2.984 V

Mean is the average, as for a control voltage. RMS tells how strong a sound is. Lowest and Highest are those of
the mean and the RMS while it looked. For the lowest and highest point of a wave use `measure`.

### spectrum

    > labor-scope spectrum --demo
    Channel         Strongest            Second             Third            Fourth
          1   437.8 Hz 4.39 V                 -                 -                 -
          2   222.7 Hz 2.40 V   437.9 Hz 1.17 V   659.7 Hz 0.85 V   883.1 Hz 0.62 V
          3                 -                 -                 -                 -

The frequencies are not exact: a 440 Hz tone shows as 437.8 Hz here. `labor-scope set spectrum-block=4096` makes the
steps smaller. For the exact pitch of one tone use `tuner`.

### tuner

    > labor-scope tuner --demo
    Channel        Note       Cents   Frequency
          1          A4          +0   440.00 Hz
          2          A3          +0   220.00 Hz
          3           -           -           -

Cents tell how far it is off; 100 cents is the next key of a piano. A wave must go below -1 V and above 0 V. If it
does not, try `labor-scope set coupling=ac`. It takes 1 to 10 seconds.

### lissajous

Saves the points of the figure: one channel to the right, another one up. The settings `lissajous-axes` and
`lissajous-time` say which channels and how long.

    > labor-scope lissajous figure.csv --demo
    Saved 500 points of 0.010 seconds to figure.csv

## Save and record

None of these replaces a file, unless you add `--overwrite`:

    > labor-scope save picture.csv --demo
    Cannot write picture.csv: it already exists.

### save

Saves the picture that the Scope shows now. A name that ends in `.wav` gives a WAV file, every other name a CSV
file, whatever it ends in. This also counts for `record`.

    > labor-scope save picture.csv --demo
    Saved picture.csv

### record

    labor-scope record take.wav                 # until you press Ctrl+C
    labor-scope record take.csv --seconds 10    # for 10 seconds, at most 86400 (a day)

    > labor-scope record take.wav --seconds 2 --demo
    Saved 2.0 seconds to take.wav

- **Version 2** records every sample of all channels, 48048 a second, whatever screen is open. The volts are
  those at the inputs: range, offset and coupling do not change them. A `.wav` file can be 2 hours at most, and
  takes about 35 MB a minute. A `.csv` file takes more than twice that.
- **Original firmware, and version 1:** every new picture goes to a `.csv` file, with gaps in between. It cannot
  be a `.wav` file. At slow Time settings (500 ms and up, or as set by "Trig Off T") the Scope draws column by
  column over its last picture. The recording then has each picture once, when it is full.

If the computer was too busy, or the Scope was busy with a file, samples can be missing. The command says so at the
end, see [Samples are missing](troubleshooting.md#samples-are-missing-in-a-recording). What was
recorded so far is written every second, so you lose little if something goes wrong.

## Change the Scope

These need version 2. The Scope changes at once.

### settings

    > labor-scope settings --demo
    Scope screen
      run                running
      time               1ms
      width              512
      channel            1
      ...
    This Scope
      firmware           2.0
      hardware           4
      filled states      none

### set

One or more settings at a time, each with its name, `=` and the new value.

    > labor-scope set time=5 range2=500mV --demo
    time=5ms
    range2=500mV

The answer is what the Scope has now. If it does not have a value, it takes the nearest one and says so:

    > labor-scope set brightness=200 --demo
    brightness=100%
    brightness: the Scope cannot do 200% now, so it took 100%.

Names that end in 1 also exist with 2 and 3, for the other channels. Without a number they are for all three:

    > labor-scope set range=1V --demo
    range1=1V
    range2=1V
    range3=1V

This shows all names with their values:

    > labor-scope set --help
    ...
    Scope screen:
      run=running|stopped
      time=1..2000 (ms)
      width=128|256|512
      channel=1|2|3
      show=one|1+2|1+3|2+3
      mode=auto|normal|single
      edge=rising|falling|both
      level=-20..20 (V)
      source=1|2|3
      position=0..512 (columns before the trigger)
      scroll=-192..192 (columns)
      grid=off|cross|dots|on
      measure=vmin|vmax|vavg|vpp|vrms
      range1=5V|4V|3V|2V|1V|500mV|200mV|100mV
      offset1=-20..20 (V)

    All screens but the voltmeter:
      coupling1=dc|ac

    What the Scope shows:
      screen=scope|lissajous|spectrum|voltmeter|tuner|state|settings|menu

    Lissajous:
      lissajous-run=running|stopped
      lissajous-time=10..8000 (ms)
      lissajous-channel=1|2|3
      lissajous-axes=1+2|1+3|2+3
      lissajous-draw=dots|lines
      lissajous-grid=off|cross|dots|on
      lissajous-range1=5V|4V|3V|2V|1V|500mV|200mV|100mV
      lissajous-offset1=-20..20 (V)

    Spectrum:
      spectrum-run=running|stopped
      spectrum-channel=1|2|3
      spectrum-scale=linear|log
      spectrum-top=1..10 (V)
      spectrum-frequency=linear|log
      spectrum-max=1500Hz|3000Hz|6000Hz|12000Hz|24000Hz
      spectrum-block=256|512|1024|2048|4096
      spectrum-grid=off|on
      spectrum-cursor=0..127 (columns)

    Voltmeter and tuner:
      voltmeter-channel=1|2|3
      voltmeter-mode=mean|rms
      tuner-channel=1|2|3

    Settings:
      brightness=0..100 (%)
      dim=off|10s|30s|1m|2m|5m|10m|15m|20m|25m|30m
      screensaver=off|10s|30s|1m|2m|5m|10m|15m|20m|25m|30m
      fine-time=off|on
      trigger-off=100ms|200ms|500ms|1s|2s|never

    Those with a 1 also exist with 2 and 3, and without a number for all channels.

[What each setting does](python.md#all-settings) is on the page of the Python library: it has the same settings. Two
things to know:

- With `fine-time=off` the Time goes in steps: 1, 2, 5, 10, 20 and so on. Only the made-up Scope of `--demo` takes the
  times in between.
- How far `scroll` goes depends on `width`: 192 to both sides at 512, 64 at 256, and not at all at 128.

Calibrating and the factory reset are only
on the Scope itself.

### screen

    > labor-scope screen --demo
    scope
    > labor-scope screen tuner --demo
    screen=tuner

The names are scope, lissajous, spectrum, voltmeter, tuner, state, settings and menu.

### state

The Scope has 8 places to keep the settings of its measuring screens. They stay there when it is off.

    labor-scope state list                  # which ones are filled
    labor-scope state save 1                # keep the settings in state 1
    labor-scope state save 1 --overwrite    # also if there is something in it
    labor-scope state load 1                # and take them back

`state list` tells for all eight whether they are empty:

    > labor-scope state list --demo
    1 empty
    2 empty
    ...

What the Settings screen has, such as the brightness, is not in a state.

## The files

### Recordings with version 2, `.csv`

One line for each sample. The time is in seconds from the start, and the rest in volts.

    time_s,ch1_v,ch2_v,ch3_v
    0.0000000,0.000,-4.000,2.000
    0.0000208,0.230,-3.963,2.000
    0.0000416,0.459,-3.926,2.000

If samples are missing, their lines are missing too, and the time jumps.

### Recordings with version 2, `.wav`

Three channels, 48048 samples a second, in 32-bit floating point. The value is volts / 10: 10 V is full scale
(1.0). So multiply by 10 to get volts. Missing samples are filled up with the last value before them, so the time
stays right.

### Pictures, and recordings with the original firmware, `.csv`

One line for each column of the picture. A column covers as many samples as the Time setting in ms, so each channel
has a lowest and a highest voltage in it.

    picture,received_s,time_s,ch1_min_v,ch1_max_v,ch2_min_v,ch2_max_v,ch3_min_v,ch3_max_v,torn
    0,0.0000,0.0000000,-3.3240,-3.3240,2.6220,2.6220,2.0110,2.0110,0
    0,0.0000,0.0000208,-3.4470,-3.4470,2.6590,2.6590,2.0110,2.0110,0

| Column | What it is |
|---|---|
| `picture` | the number of the picture, from 0 |
| `received_s` | when it came in, in seconds from the start of the recording |
| `time_s` | the time in the picture, in seconds from its first column |
| `ch1_min_v`, `ch1_max_v`, and so on | the lowest and highest volts in this column |
| `torn` | 1 if the picture changed while it was read, see [torn pictures](troubleshooting.md#torn-pictures) |

A picture as `.wav` has one sample for each column, halfway between the lowest and the highest, also in volts / 10.
Its sample rate is 48048 divided by the Time setting in ms.

### Lissajous figures, `.csv`

One line for each point, from old to new, in volts. The names tell which channel goes right and which one up.

    right_ch1_v,up_ch2_v
    3.296,1.384
    3.16,1.421

## In scripts

- `measure`, `voltmeter`, `spectrum`, `tuner` and `settings` print JSON with `--json`.
- Results go to the standard output. Messages such as `Saved take.wav`, warnings and errors go to the standard
  error, so they do not end up in your JSON.
- The exit code is 0 if it worked, 1 if something went wrong, such as no Scope or a file that exists already, and
  2 if there is a mistake in what you typed.
- A warning is not an error: the exit code stays 0. So look at `torn`, `clipped` and `missing` in the JSON. `list`
  also gives 0 if there is no Scope; its output is then empty.

What you get (shortened):

    > labor-scope measure --demo --json
    {"torn":false,"channels":[{"min":-4.026,"max":4.027,"peak_to_peak":8.053,"mean":-0.006,
    "rms":2.885,"frequency":440.0,"clipped":false}, ...]}

    > labor-scope tuner --demo --json
    {"channels":[{"hertz":440.0,"name":"A4","cents":0},{"hertz":220.0,"name":"A3","cents":0},null],
    "missing":false}

    > labor-scope settings --demo --json
    {"brightness":"70%","channel":"1","coupling1":"dc", ... ,"time":"1ms", ... ,"width":"512"}

The channels are in order: the first is channel 1. `null` means that it could not be measured. `clipped` means that
the signal is larger than the Range, and `missing` that samples were missing. The values of `settings` are text, as
`set` takes them. `spectrum` gives up to 8 peaks per channel, and all amplitudes in volts with the step between
them in `hertz_per_step`.

An example for PowerShell, which shows the highest voltage of channel 1:

    $m = labor-scope measure --demo --json | ConvertFrom-Json
    $m.channels[0].max

For more than a few commands, the [Python library](python.md) is easier: it keeps the
connection open.
