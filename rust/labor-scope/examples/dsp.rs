//! Takes one second of every sample, measures it, and runs a filter of its own over it. Needs version 2 of the firmware.
//!
//!     cargo run --no-default-features --example dsp -- --demo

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
                spectrum.in_column(at - spectrum.hertz, at + spectrum.hertz, false, false)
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
