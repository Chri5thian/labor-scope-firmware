//! What the Scope's other measuring screens show, calculated here from its samples with the same code
//! as on the Scope. So they are there for all channels, whatever screen the Scope itself shows.

use rmcp::schemars::{self, JsonSchema};
use scope_meters::{
    AcCoupling, GAINS, Range,
    lissajous::{AXES, LENGTH, Lissajous, points_for},
    spectrum::{MIN_SIZE, Spectrum},
    tuner::{NOTES, Reading, SHARPS, Tuner},
    voltmeter::Voltmeter,
};
use scope_protocol::{Frame, Setting, Settings};
use serde::Serialize;

use crate::trace::{CHANNELS, SAMPLE_RATE};

/// The code of the Scope counts on exactly 48000 samples a second. There are a few more.
const SPEED: f64 = SAMPLE_RATE / scope_meters::SAMPLE_RATE as f64;
/// An amplitude below this is noise, and no peak.
const NOISE: f32 = 0.02;
/// Volts that decibels can still be of.
const LEAST: f32 = 1e-6;

/// How much of each frequency there is in one channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Amplitudes {
    /// In volts, from 0 Hz on. Empty until the first block is full.
    pub volts: Vec<f32>,
    /// From one to the next.
    pub hertz: f64,
}

impl Amplitudes {
    /// The frequency in hertz and the volts of the highest one, if it is more than noise. The
    /// average, at 0 Hz, does not count, and a tone below twice [`Self::hertz`] cannot be told from it.
    pub fn peak(&self) -> Option<(f64, f32)> {
        // The window spreads the average over the first two.
        let bins = self.volts.iter().copied().enumerate().skip(2);
        let (i, volts) = bins.max_by(|a, b| a.1.total_cmp(&b.1))?;
        if volts < NOISE {
            return None;
        }
        // Between the bins, from how much its neighbours have.
        let at = |i: usize| self.volts.get(i).copied().unwrap_or(0.0) as f64;
        let (before, top, after) = (at(i - 1), at(i), at(i + 1));
        if i == 2 {
            // The one before also has some of the average. This is the ratio that the window gives.
            let part = (2.0 * after - top) / (after + top);
            return (after >= 0.26 * top).then_some(((2.0 + part) * self.hertz, volts));
        }
        let bend = before - 2.0 * top + after;
        let part = if bend < 0.0 { 0.5 * (before - after) / bend } else { 0.0 };
        Some(((i as f64 + part) * self.hertz, volts))
    }
}

impl Amplitudes {
    /// The volts at a frequency, also between two bins.
    pub fn at(&self, hertz: f64) -> Option<f32> {
        self.between(hertz, false)
    }

    /// On a straight line from one bin to the next: of volts, or of decibels.
    fn between(&self, hertz: f64, decibel: bool) -> Option<f32> {
        let at = hertz / self.hertz;
        let first = *self.volts.get(at as usize)?;
        let next = *self.volts.get(at as usize + 1).unwrap_or(&first);
        let part = at.fract() as f32;
        if decibel {
            let [first, next] = [first, next].map(|volts| volts.max(LEAST));
            return Some(first * (next / first).powf(part));
        }
        Some(first + (next - first) * part)
    }

    /// What the Scope shows in one of its columns: the highest in it, or if it is narrow, what there
    /// is at its left edge. Where the frequency is logarithmic it also counts the bins at the edges.
    /// Between two bins it goes straight on the screen, also if that shows decibels.
    pub fn in_column(&self, left: f64, right: f64, log: bool, decibel: bool) -> Option<f32> {
        let [first, end] = [left, right].map(|hertz| hertz / self.hertz);
        let bins = if !log {
            first.ceil() as usize..end.ceil() as usize
        } else if end - first > 2.0 {
            first as usize..end as usize + 1
        } else {
            0..0
        };
        let volts = self.volts.get(bins.start..bins.end.min(self.volts.len())).unwrap_or_default();
        volts.iter().copied().max_by(f32::total_cmp).or_else(|| self.between(left, decibel))
    }
}

/// As the Scope's: 20 dB is the top of its screen, and 0 dB is 1 V.
pub fn decibel(volts: f32) -> f32 {
    20.0 * volts.max(LEAST).log10()
}

/// Mean or RMS in volts, with the extremes since the last reset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct Level {
    pub now: f32,
    pub min: f32,
    pub max: f32,
}

/// The note of a channel.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Note {
    pub hertz: f64,
    /// Such as A4 or C#3.
    pub name: String,
    /// How far off it is, -50 to 50.
    pub cents: i32,
}

/// Takes the samples of a recording, and has the newest results.
pub struct Meters {
    settings: Settings,
    coupling: [AcCoupling; CHANNELS],
    spectrum: Box<Spectrum>,
    amplitudes: [Amplitudes; CHANNELS],
    lissajous: Box<Lissajous>,
    points: usize,
    voltmeter: Voltmeter,
    /// Samples so far, as far as that matters for the voltmeter.
    seen: usize,
    tuner: Tuner,
    /// Samples since the last wave of each channel, as the tuner keeps its last note.
    silent: [u32; CHANNELS],
    /// Whether it was at -1 V or below since then. Only that makes it a wave for the tuner.
    low: [bool; CHANNELS],
}

impl Meters {
    pub fn new(settings: &Settings) -> Self {
        let mut meters = Self {
            settings: *settings,
            coupling: [AcCoupling::default(); CHANNELS],
            spectrum: Box::default(),
            amplitudes: Default::default(),
            lissajous: Box::default(),
            points: 0,
            voltmeter: Voltmeter::new(),
            seen: 0,
            tuner: Tuner::new(),
            silent: [u32::MAX; CHANNELS],
            low: [false; CHANNELS],
        };
        meters.voltmeter.reset = true;
        meters.set(settings);
        meters
    }

    /// Takes over the settings of the Scope: block size, ranges, offsets, time, coupling, and
    /// whether it runs.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
        let lissajous = &mut *self.lissajous;
        for (ch, range) in (0..).zip(&mut lissajous.ranges) {
            let gain = settings.get(Setting::LissajousRange(ch)).clamp(0, GAINS.len() as i16 - 1);
            let offset_mv = settings.get(Setting::LissajousOffset(ch));
            *range = Range { offset_mv, gain: gain as u8 };
        }
        let (count, span) = points_for(settings.get(Setting::LissajousTime));
        (self.points, lissajous.span) = (count as usize, span);
        lissajous.running = settings.get(Setting::LissajousRun) != 0;
    }

    /// Starts the extremes of the voltmeter again.
    pub fn reset_voltmeter(&mut self) {
        self.voltmeter.reset = true;
    }

    /// Whether there is a value of every screen.
    pub fn ready(&self) -> bool {
        !self.amplitudes[0].volts.is_empty() && self.seen >= SAMPLE_RATE as usize / 2
    }

    pub fn add(&mut self, frames: &[Frame]) {
        let ac: [bool; CHANNELS] =
            std::array::from_fn(|ch| self.settings.get(Setting::Coupling(ch as u8)) != 0);
        for &volts in frames {
            // As on the Scope, it always shows the real level.
            self.voltmeter.push(volts);
            let frame = std::array::from_fn(|ch| {
                if ac[ch] { self.coupling[ch].step(volts[ch]) } else { volts[ch] }
            });
            self.tuner.push(frame);
            for ch in 0..CHANNELS {
                self.low[ch] |= frame[ch] <= -1000;
                let wave = self.low[ch] && frame[ch] >= 0;
                self.low[ch] &= !wave;
                self.silent[ch] = if wave { 0 } else { self.silent[ch].saturating_add(1) };
            }
            self.lissajous.push(frame);
            self.spectrum.push(frame);
            if self.spectrum.ready() {
                self.analyse();
            }
        }
        self.seen = self.seen.saturating_add(frames.len());
    }

    /// Calculates all channels from one block, as the Scope does with one of them.
    fn analyse(&mut self) {
        let spectrum = &mut *self.spectrum;
        let runs = self.settings.get(Setting::SpectrumRun) != 0;
        let size = spectrum.size();
        if runs {
            let mut columns = [0; _];
            // Stopped, it keeps its block for the next channel.
            spectrum.stop();
            for (ch, amplitudes) in self.amplitudes.iter_mut().enumerate() {
                if ch == CHANNELS - 1 {
                    let block = self.settings.get(Setting::SpectrumBlock);
                    spectrum.set_size(block.max(MIN_SIZE as i16) as usize);
                }
                spectrum.calculate(ch, &mut columns);
                amplitudes.volts.clear();
                amplitudes.volts.extend(&spectrum.bins()[..size / 2]);
                amplitudes.hertz = SAMPLE_RATE / size as f64;
            }
        } else {
            spectrum.stop();
        }
        spectrum.run();
    }

    pub fn amplitudes(&self, channel: usize) -> &Amplitudes {
        &self.amplitudes[channel]
    }

    pub fn mean(&self, channel: usize) -> Level {
        level(self.voltmeter.mean[channel])
    }

    pub fn rms(&self, channel: usize) -> Level {
        level(self.voltmeter.rms[channel])
    }

    /// None without a signal. As on the Scope it must go below -1 V and above 0.
    pub fn note(&self, channel: usize) -> Option<Note> {
        let hertz = self.tuner.channels[channel].frequency;
        // Half a second of silence, or four waves that did not come.
        let quiet =
            self.silent[channel] as f64 > (SAMPLE_RATE / 2.0).max(4.0 * SAMPLE_RATE / hertz as f64);
        if !(hertz.is_finite() && hertz > 1.0) || quiet {
            return None;
        }
        let hertz = hertz as f64 * SPEED;
        let Reading { octave, semitone, cents } = Reading::new(hertz as f32);
        let sharp = if SHARPS[semitone] { "#" } else { "" };
        let name = format!("{}{sharp}{octave}", NOTES[semitone] as char);
        Some(Note { hertz, name, cents })
    }

    /// The points of the Lissajous figure from old to new, right and up in volts on the screen: after
    /// range and offset, so that one grid line is 5.
    pub fn lissajous(&self) -> impl ExactSizeIterator<Item = [f32; 2]> + '_ {
        let axes = AXES[self.settings.get(Setting::LissajousAxes).clamp(0, 2) as usize];
        let start = LENGTH + self.lissajous.pos - self.points;
        (0..self.points).map(move |i| {
            axes.map(|ch| self.lissajous.points[ch as usize][(start + i) % LENGTH] as f32 / 1000.0)
        })
    }
}

fn level(held: scope_meters::voltmeter::Held) -> Level {
    let [now, min, max] = [held.now, held.min, held.max].map(|mv| mv / 1000.0);
    Level { now, min, max }
}

#[cfg(test)]
mod tests {
    use scope_protocol::{Device, Picture};

    use super::*;

    fn settings(changes: &[(Setting, i16)]) -> Settings {
        let picture = Picture { count: 0, time: 1, width: 128, ranges: [0; 3], offsets: [0; 3] };
        let first = |setting| match setting {
            Setting::Screen => 2,
            Setting::LissajousRun | Setting::SpectrumRun => 1,
            Setting::LissajousTime => 10,
            Setting::SpectrumBlock => 1024,
            _ => 0,
        };
        let mut settings = Settings::new(first, picture, Device::default());
        changes.iter().for_each(|&(setting, value)| settings.set(setting, value));
        settings
    }

    /// The original misses whole seconds, and never comes back from a period of exactly one.
    #[test]
    fn the_tuner_knows_waves_of_more_than_a_second() {
        let rate = scope_meters::SAMPLE_RATE as f64;
        let hertz = |tuner: &mut Tuner, wave: &dyn Fn(f64) -> f64, seconds: usize| {
            for i in 0..seconds * rate as usize {
                tuner.push([(5000.0 * wave(i as f64 / rate)) as i16; 3]);
            }
            tuner.channels[0].frequency
        };
        for slow in [0.3, 0.7, 1.0] {
            let mut tuner = Tuner::new();
            let square = |t: f64| if (t * slow).fract() < 0.5 { 1.0 } else { -1.0 };
            let found = hertz(&mut tuner, &square, 40);
            assert!((found / slow as f32 - 1.0).abs() < 0.01, "{slow}: {found}");
            let sine = |t: f64| (t * 440.0 * std::f64::consts::TAU).sin();
            let found = hertz(&mut tuner, &sine, 2);
            assert!((found - 440.0).abs() < 0.1, "{found}");
        }
    }

    /// The original then reads the old block as if it had the new size.
    #[test]
    fn a_stopped_spectrum_keeps_its_block() {
        for (size, next) in [(1024, 4096), (4096, 1024)] {
            let mut spectrum = Box::<Spectrum>::default();
            spectrum.set_size(size);
            spectrum.use_size();
            let push = |spectrum: &mut Spectrum, hertz: f64| {
                let wave = |i: usize| (i as f64 * hertz / 48_000.0 * std::f64::consts::TAU).sin();
                (0..8192).for_each(|i| spectrum.push([(1000.0 * wave(i)) as i16; 3]));
                spectrum.calculate(0, &mut [0; 128]);
            };
            spectrum.stop();
            push(&mut spectrum, 984.375);
            spectrum.set_size(next);
            spectrum.use_size();
            push(&mut spectrum, 3000.0);
            assert_eq!((spectrum.peak_frequency(), spectrum.next_size()), (984.0, next));
            spectrum.run();
            push(&mut spectrum, 3000.0);
            assert_eq!(spectrum.peak_frequency(), 3000.0, "{next}");
        }
    }

    /// 440 Hz of 5 V, 1000 Hz of 2 V around 3 V, and nothing.
    fn signal(seconds: f64) -> Vec<Frame> {
        let wave =
            |i: usize, hertz: f64| (i as f64 * hertz / SAMPLE_RATE * std::f64::consts::TAU).sin();
        (0..(seconds * SAMPLE_RATE) as usize)
            .map(|i| {
                [(5000.0 * wave(i, 440.0)) as i16, (3000.0 + 2000.0 * wave(i, 1000.0)) as i16, 0]
            })
            .collect()
    }

    #[test]
    fn finds_what_is_in_the_signal() {
        for block in [256, 1024, 4096] {
            let mut meters = Meters::new(&settings(&[(Setting::SpectrumBlock, block)]));
            assert!(!meters.ready());
            signal(1.0).chunks(700).for_each(|part| meters.add(part));
            assert!(meters.ready());
            let bin = SAMPLE_RATE / block as f64;
            assert_eq!(meters.amplitudes(0).volts.len(), block as usize / 2);
            for (ch, hertz, volts) in [(0, 440.0, 5.0), (1, 1000.0, 2.0)] {
                let (found, height) = meters.amplitudes(ch).peak().unwrap();
                assert!((found - hertz).abs() < bin / 4.0, "{block}: {found}");
                // At worst it is between two bins.
                assert!(height > volts * 0.8 && height < volts * 1.02, "{block}: {height}");
            }
            assert_eq!(meters.amplitudes(2).peak(), None);
        }
    }

    #[test]
    fn reads_the_cursor_as_the_scope() {
        let amplitudes = Amplitudes { volts: vec![0., 1., 3.], hertz: 100. };
        assert_eq!([100., 150., 200.].map(|at| amplitudes.at(at)), [Some(1.), Some(2.), Some(3.)]);
        assert_eq!((amplitudes.at(250.), amplitudes.at(300.)), (Some(3.), None));
        assert_eq!(amplitudes.in_column(50., 250., false, false), Some(3.));
        assert_eq!(amplitudes.in_column(110., 190., false, false), Some(1.2));
        let half = amplitudes.in_column(150., 190., false, true).unwrap();
        assert!((decibel(half) - decibel(3.) / 2.).abs() < 1e-4, "{half}");
        assert_eq!(amplitudes.in_column(900., 950., false, false), None);

        // All columns of the Scope itself, up to 24 kHz.
        for (block, log) in [(1024, false), (4096, false), (1024, true), (4096, true)] {
            let mut meters = Meters::new(&settings(&[(Setting::SpectrumBlock, block)]));
            let frames = signal(1.0);
            // The first block is always of 1024.
            meters.add(&frames[..1024 + if block == 1024 { 0 } else { block as usize }]);
            let mut scope = Box::<Spectrum>::default();
            scope.set_size(block as usize);
            scope.use_size();
            scope.log_frequency = log;
            let from = if block == 1024 { 0 } else { 1024 };
            frames[from..].iter().for_each(|frame| scope.push(*frame));
            for ch in 0..2 {
                let mut columns = [0; 128];
                scope.stop();
                scope.calculate(ch, &mut columns);
                let mut decibels = [0; 128];
                scope.decibel = true;
                scope.calculate(ch, &mut decibels);
                scope.decibel = false;
                for (i, volts) in columns.into_iter().enumerate() {
                    let edge = |i: usize| {
                        let part = i as f64 / 128.0;
                        if log { 10.0 * 2400f64.powf(part) } else { part * 24_000.0 }
                    };
                    let here = |decibel| {
                        meters.amplitudes(ch).in_column(edge(i), edge(i + 1), log, decibel).unwrap()
                    };
                    // In units of 0.002 dB. The steepest places are a little apart.
                    let (high, there) = (decibel(here(true)), decibels[i] as f32 * 0.002);
                    let far = (high.max(-60.0) - there.max(-60.0)).abs();
                    assert!(far < 1.0, "{block} {log} {ch} {i}: {high} {there} dB");
                    let here = here(false);
                    let there = volts as f32 / 1000.0;
                    assert!((here - there).abs() < 0.1, "{block} {log} {ch} {i}: {here} {there}");
                }
            }
        }
    }

    #[test]
    fn measures_volts_and_notes() {
        let mut meters = Meters::new(&settings(&[]));
        meters.add(&signal(1.0));
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} {b}");
        near(meters.rms(0).now, 5.0 / 2f32.sqrt());
        near(meters.mean(0).now, 0.0);
        near(meters.mean(1).now, 3.0);
        near(meters.mean(1).min, 3.0);
        let note = meters.note(0).unwrap();
        assert!((note.hertz - 440.0).abs() < 0.1, "{note:?}");
        assert!(note.name == "A4" && note.cents.abs() <= 1, "{note:?}");
        // It never goes below zero, so the tuner needs AC coupling for it.
        assert_eq!((meters.note(1), meters.note(2)), (None, None));
        let mut coupled = Meters::new(&settings(&[(Setting::Coupling(1), 1)]));
        coupled.add(&signal(1.0));
        assert_eq!(coupled.note(1).unwrap().name, "B5");
        near(coupled.mean(1).now, 3.0);
        // The note goes when the signal does.
        meters.add(&vec![[0; 3]; SAMPLE_RATE as usize]);
        assert_eq!(meters.note(0), None);
        // Also when noise, or a wave that is too low, is left.
        for height in [5.0, 900.0] {
            meters.add(&signal(1.0));
            assert!(meters.note(0).is_some());
            let wave = |i: usize| (i as f64 * 0.03).sin() * height;
            meters.add(&(0..100_000).map(|i| [wave(i) as i16, 0, 0]).collect::<Vec<_>>());
            assert_eq!(meters.note(0), None, "{height}");
        }
    }

    #[test]
    fn low_tones_are_right_or_left_out() {
        for (block, mean) in [(256, 0.0), (1024, 0.0), (1024, 3000.0), (4096, -2000.0)] {
            let bin = SAMPLE_RATE / block as f64;
            for tenths in 1..60 {
                let hertz = bin * tenths as f64 / 10.0;
                let wave =
                    |i: usize| (i as f64 * hertz / SAMPLE_RATE * std::f64::consts::TAU).sin();
                let volts = |i| (mean + 5000.0 * wave(i)) as i16;
                let mut meters = Meters::new(&settings(&[(Setting::SpectrumBlock, block)]));
                // The first block can be of another size.
                meters.add(
                    &(0..1024 + 2 * block as usize).map(|i| [volts(i); 3]).collect::<Vec<_>>(),
                );
                let found = meters.amplitudes(0).peak();
                assert!(found.is_some() || tenths < 20, "{block}: {hertz} is not there");
                if let Some((found, _)) = found {
                    assert!((found - hertz).abs() < bin * 0.35, "{block}: {found} is {hertz}");
                }
            }
        }
    }

    #[test]
    fn draws_what_the_scope_draws() {
        let set = [
            (Setting::LissajousAxes, 1),
            (Setting::LissajousRange(2), 4),
            (Setting::LissajousOffset(2), 500),
            (Setting::LissajousTime, 500),
        ];
        let mut meters = Meters::new(&settings(&set));
        meters.add(&signal(1.0));
        let points: Vec<_> = meters.lissajous().collect();
        assert_eq!(points.len(), LENGTH);
        // Half a volt at 1 V per line is half a line, which is 2.5 here.
        assert!(points.iter().all(|[_, up]| (up - 2.5).abs() < 0.01));
        let far = points.iter().fold(0.0f32, |most, [right, _]| most.max(right.abs()));
        assert!(far > 4.9 && far <= 5.0, "{far}");

        // Stopped, all stays.
        let stopped = settings(&[(Setting::LissajousRun, 0), (Setting::SpectrumRun, 0)]);
        meters.set(&stopped);
        let before = (meters.lissajous().collect::<Vec<_>>(), meters.amplitudes(0).clone());
        meters.add(&vec![[1000; 3]; 9000]);
        assert_eq!((meters.lissajous().collect::<Vec<_>>(), meters.amplitudes(0).clone()), before);
    }
}
