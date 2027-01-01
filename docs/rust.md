# The Rust packages

Read, measure and record the three channels of a Labor Scope from your own Rust program, and calculate with every sample:
voltmeter, spectrum, tuner, Lissajous figure, or your own filter.

You do not need a Scope to try it: with `Source::demo()` the package makes up signals. All examples on this page work
that way.

- [Which package](#which-package)
- [What it can do](#what-it-can-do)
- [Install](#install)
- [Measure the picture](#measure-the-picture)
- [Calculate with every sample](#calculate-with-every-sample)
- [More programs to start from](#more-programs-to-start-from)
- [Good to know](#good-to-know)

## Which package

| Package | What it is for |
|---|---|
| `labor-scope` | The one to take for your own program. It talks to the Scope, measures, records and calculates. The program `labor-scope` is made with it |
| `labor-scope-meters` | Only the calculations of the screens: spectrum (FFT), tuner, voltmeter and Lissajous figure. Without the standard library, so it also works on a chip with a fitting Arm processor |
| `labor-scope-protocol` | Only the messages between the Scope and the computer, as bytes and back. Also without the standard library |

`labor-scope` already uses the other two.

## What it can do

The firmware is the program inside the Scope. Version 2 is the one of this project, see
[Which firmware can do what](../README.md#which-firmware-can-do-what).

| | In the package | Firmware on the Scope |
|---|---|---|
| The picture of the scope screen, in volts | `Source::read`, `Trace::volts` | Any |
| Minimum, maximum, peak to peak, mean, RMS and frequency | `trace::Measured` | Any |
| Save a picture as `.wav` or `.csv` | `record::save` | Any |
| Read and change all settings | `Source::settings`, `Source::change` | Version 2 |
| Every sample of the three channels, 48048 a second | `Source::samples` | Version 2 |
| Record every sample to a `.wav` or `.csv` file | `record::tape` | Version 2 |
| Spectrum: how much of each frequency there is, and the strongest one | `Meters::amplitudes` | Version 2 |
| Note, frequency and how many cents it is off | `Meters::note` | Version 2 |
| Mean and RMS, with the lowest and highest | `Meters::mean`, `Meters::rms` | Version 2 |
| The points of the Lissajous figure | `Meters::lissajous` | Version 2 |

`Meters` is in `labor_scope::meters`. It calculates on the computer with the same code as on the Scope, for all three
channels at once, whatever screen the Scope shows.

## Install

You need [Rust](https://rustup.rs) and the [build tools of your system](install.md#build-it-yourself). In the folder of your
own program:

```sh
cargo add labor-scope --no-default-features
```

This works from the first release on. Before that, take it from GitHub:

```sh
cargo add labor-scope --no-default-features --git https://github.com/Chri5thian/labor-scope-firmware
```

`--no-default-features` leaves out the window of the program, which needs many more libraries.

## Measure the picture

This works with every firmware. Put it in `src/main.rs` and type `cargo run`:

```rust
use labor_scope::{
    link::Source,
    trace::{Measured, Setup},
};

fn main() -> std::io::Result<()> {
    let mut scope = Source::demo(); // or Source::open(None)? for the only Scope that is connected
    let picture = scope.read()?;
    let setup = Setup::default().fitted(&picture);
    for channel in 0..3 {
        println!("{:?}", Measured::new(&picture, channel, &setup));
    }
    Ok(())
}
```

With a real Scope, open its scope screen first: only then it makes new pictures. The original firmware does not say how it
is set, so fill in range, offset and time in `Setup` yourself. Otherwise the volts and times are wrong.

## Calculate with every sample

This takes one second of every sample and measures it: RMS, note, strongest frequency and overtones. Then it runs a filter of
its own over channel 2. It needs version 2 of the firmware, or `--demo`:

```rust
use std::{f64::consts::TAU, io};

use labor_scope::{
    link::Source,
    meters::Meters,
    settings::Setting,
    trace::{Measured, SAMPLE_RATE},
};

fn main() -> io::Result<()> {
    let demo = std::env::args().any(|word| word == "--demo");
    let mut scope = if demo { Source::demo() } else { Source::open(None)? };
    let Some(mut now) = scope.settings()? else {
        return Err(io::Error::other(
            "This Scope has its original firmware, which sends no samples.",
        ));
    };

    // One second without a hole. Each frame has one sample of the three channels, in millivolts.
    let mut frames = Vec::new();
    scope.start_watching()?;
    while frames.len() < SAMPLE_RATE as usize {
        let batch = scope.samples()?;
        if batch.gap || batch.lost > 0 {
            frames.clear();
        }
        frames.extend(batch.frames);
    }
    scope.stop_recording()?;

    // What the screens of the Scope calculate, for all channels at once. A long block tells
    // frequencies apart that are close together. This does not change the Scope itself.
    now.set(Setting::SpectrumRun, 1);
    now.set(Setting::SpectrumBlock, 4096);
    let mut meters = Meters::new(&now);
    meters.add(&frames);
    for channel in 0..3 {
        let spectrum = meters.amplitudes(channel);
        print!("Channel {}: {:.3} V RMS", channel + 1, meters.rms(channel).now);
        if let Some(note) = meters.note(channel) {
            print!(", {} {:+} cents", note.name, note.cents);
        }
        if let Some((hertz, volts)) = spectrum.peak() {
            // How strong the overtones are, next to the tone itself.
            let overtones = (2..10).filter_map(|n| {
                let at = hertz * n as f64;
                spectrum.in_column(at - spectrum.hertz, at + spectrum.hertz, false)
            });
            let sum = overtones.map(|volts| volts * volts).sum::<f32>().sqrt();
            print!(", {hertz:.1} Hz with {:.0}% overtones", 100.0 * sum / volts);
        }
        println!();
    }

    // Your own calculation: a low-pass filter at 500 Hz on channel 2.
    let part = 1.0 - (-TAU * 500.0 / SAMPLE_RATE).exp();
    let mut level = 0.0;
    let filtered = frames.iter().map(|frame| {
        level += part * (frame[1] as f64 / 1000.0 - level);
        (level as f32, level as f32)
    });
    // The filter starts at 0 V and needs some time to settle.
    let after = Measured::of(filtered.skip(1000), 1.0 / SAMPLE_RATE, false);
    println!("Channel 2 behind the filter: {:.3} V peak to peak", after.peak_to_peak);
    Ok(())
}
```

`cargo run -- --demo` shows this. The last digits can differ a little:

```text
Channel 1: 3.497 V RMS, A4 +0 cents, 440.1 Hz with 0% overtones
Channel 2: 2.309 V RMS, A3 +0 cents, 220.6 Hz with 70% overtones
Channel 3: 2.160 V RMS
Channel 2 behind the filter: 5.980 V peak to peak
```

Channel 1 is a sine wave, so it has no overtones. Channel 2 is a sawtooth, which has many, and the filter takes a part of them
away. Channel 3 moves slowly between 1 V and 3 V, so it has no note.

`frames` is a normal list with the three channels in millivolts. So you can also give it to another Rust package for signal
processing, or write your own calculation in place of the filter.

## More programs to start from

They are in [examples](../rust/labor-scope/examples):

| File | What it does |
|---|---|
| `dsp.rs` | The program above |
| `tuner.rs` | Says which note is on each channel, until Ctrl+C |
| `record.rs` | Records two seconds of every sample to `take.wav` |

From the folder `rust/labor-scope` of the source: `cargo run --no-default-features --example tuner -- --demo`. Leave out
`--demo` to use your Scope.

All functions are explained on [docs.rs](https://docs.rs/labor-scope) from the first release on. Before that,
`cargo doc --open` shows the same pages on your own computer.

## Good to know

- **Channels count from 0 here**, and so do the states: channel 1 on the Scope is `0`.
- **Call `samples` at least twice a second.** The Scope cannot keep more. `lost` and `gap` in what you get say whether some
  are missing.
- **The tuner needs a signal that goes below -1 V and above 0 V**, as on the Scope itself.
- **One program at a time can use the Scope.** Close the window before you start your own program.
- Something else does not work? See [troubleshooting](troubleshooting.md).
