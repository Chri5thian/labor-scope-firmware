//! Tests against a stand-in that answers like the Scope's own firmware.

use std::{
    collections::VecDeque,
    fs,
    io::{self, Read, Write},
    path::PathBuf,
    time::Duration,
};

use labor_scope::{
    link::{Link, Source},
    record::{Recorded, Recorder, record, save},
    settings::Setting,
    trace::{BYTES, CHANNELS, COLUMNS, Input, Measured, SAMPLE_RATE, Setup, Trace},
};

/// The request logic of the firmware: a flag instead of a queue, and no reply to "next"
/// after the last part.
struct Firmware {
    picture: Vec<u8>,
    part: usize,
    out: VecDeque<u8>,
    /// Replaces the picture after this many parts.
    change: Option<(usize, Vec<u8>)>,
    sent: usize,
    /// Stops answering after this many parts.
    silent_after: usize,
    /// The program asked for settings, to see which firmware this is. The part after that does not
    /// count.
    probed: bool,
}

impl Firmware {
    fn new(picture: Vec<u8>) -> Self {
        let out = VecDeque::new();
        Self {
            picture,
            part: 8,
            out,
            change: None,
            sent: 0,
            silent_after: usize::MAX,
            probed: false,
        }
    }
}

impl Write for Firmware {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let [0xEE, 0xFF, 0xC0, 0xA5, _, _, command, 0] = *bytes else {
            panic!("not a request: {bytes:x?}");
        };
        assert!(self.out.is_empty(), "asked before the last part was read");
        match command {
            1 => self.part = 0,
            2 => {}
            _ => {
                self.probed = true;
                return Ok(8);
            }
        }
        if std::mem::take(&mut self.probed) {
            self.out.extend(&self.picture[..768]);
            return Ok(8);
        }
        if self.part < 8 && self.sent < self.silent_after {
            self.out.extend(&self.picture[self.part * 768..][..768]);
            self.part += 1;
            self.sent += 1;
            if let Some((_, picture)) = self.change.take_if(|(after, _)| *after == self.sent) {
                self.picture = picture;
            }
        }
        Ok(8)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Firmware {
    /// In USB packets of 64 bytes.
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        if self.out.is_empty() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let n = to.len().min(64).min(self.out.len());
        self.out.drain(..n).zip(to).for_each(|(from, to)| *to = from);
        Ok(n)
    }
}

/// The memory layout of the firmware: per channel all lowest values, then all highest.
fn picture(value: impl Fn(usize, usize, usize) -> i16) -> Vec<u8> {
    let mut bytes = Vec::new();
    for channel in 0..3 {
        for high in 0..2 {
            bytes.extend((0..COLUMNS).flat_map(|i| value(channel, high, i).to_le_bytes()));
        }
    }
    bytes
}

fn marked(start: i16) -> Vec<u8> {
    picture(|channel, high, i| start + (channel * 2000 + high * 1000 + i) as i16)
}

fn parse(bytes: &[u8]) -> Trace {
    Trace::from_bytes(bytes.try_into().unwrap())
}

fn temporary(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("labor-scope-{}-{name}", std::process::id()));
    let _ = fs::remove_file(&path);
    path
}

#[test]
fn reads_a_picture() {
    let mut link = Link::new(Firmware::new(marked(0)));
    for _ in 0..3 {
        let trace = link.read().unwrap();
        assert_eq!(trace, parse(&marked(0)));
        assert!(!trace.torn);
        let setup = Setup { time_ms: 2, ..Setup::default() };
        let volts: Vec<_> = trace.volts(1, &setup).collect();
        assert_eq!((volts.len(), volts[0], volts[511]), (512, (2.0, 3.0), (2.511, 3.511)));
    }
}

#[test]
fn notices_a_picture_that_changes() {
    for after in 1..=8 {
        let mut scope = Firmware::new(marked(0));
        scope.change = Some((after, marked(7)));
        let mut link = Link::new(scope);
        assert!(link.read().unwrap().torn, "changed after part {after}");
        assert_eq!(link.read().unwrap(), parse(&marked(7)), "the next one is whole");
    }
}

#[test]
fn leftovers_of_a_broken_transfer_do_no_harm() {
    let mut scope = Firmware::new(marked(0));
    scope.out.extend([1; 700]);
    let mut link = Link::new(scope);
    assert_eq!(link.read().unwrap(), parse(&marked(0)));
}

#[test]
fn notices_a_change_behind_a_flat_channel() {
    // Channel 1 stays the same, so its part does not show that a new picture came in.
    let flat = |volts: i16| picture(move |channel, _, _| [0, 5000, volts][channel]);
    for after in 1..=8 {
        let mut scope = Firmware::new(flat(5000));
        scope.change = Some((after, flat(-5000)));
        let trace = Link::new(scope).read().unwrap();
        // Before the part with channel 3 is read, the result is the whole new picture.
        assert_eq!(trace.torn, after >= 6, "changed after part {after}");
        assert_eq!(trace.same_picture(&parse(&flat(-5000))), after < 6);
    }
    assert!(!Link::new(Firmware::new(flat(1))).read().unwrap().torn);
}

/// Answers the first requests, breaks off in the middle of a part, and sends the rest late.
struct Stutter(Firmware, usize);

impl Write for Stutter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Stutter {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.1 = self.1.wrapping_sub(1);
        if self.1 == 0 { Err(io::ErrorKind::TimedOut.into()) } else { self.0.read(to) }
    }
}

#[test]
fn goes_on_after_a_time_out() {
    // One whole picture is 16 parts of 12 packets. Then it breaks off in the second one.
    let mut link = Link::new(Stutter(Firmware::new(marked(0)), 1 + 16 * 12 + 30));
    link.read().unwrap();
    assert_eq!(link.read().unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert_eq!(link.read().unwrap(), parse(&marked(0)));
}

#[test]
fn a_silent_scope_is_an_error() {
    for parts in 0..16 {
        let mut scope = Firmware::new(marked(0));
        scope.silent_after = parts;
        let error = Link::new(scope).read().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(error.to_string(), "The Scope does not answer.");
    }
}

/// Runs the Scope's own arithmetic forwards, and checks that `volts` undoes it.
#[test]
fn volts_undo_range_and_offset() {
    const GAINS: [(f32, f32); 4] = [(5.0, 1.0), (3.0, 5.0 / 3.0), (0.5, 10.0), (0.1, 50.0)];
    for (range, gain) in GAINS {
        for offset in [-3.0, 0.0, 2.5] {
            let input = 0.123f32;
            let drawn = (offset * 1000.0 + input * 1000.0 * gain) as i16;
            let trace = parse(&picture(|_, _, _| drawn));
            let setup = Setup { inputs: [Input { range, offset }; 3], ..Setup::default() };
            for (low, high) in trace.volts(2, &setup) {
                assert!((low - input).abs() < 0.0011, "{range} V, {offset} V: {low}");
                assert_eq!(low, high);
            }
        }
    }
}

fn sine(hertz: f64, volts: f64, middle: f64, time_ms: u16) -> Trace {
    let step = time_ms as f64 / SAMPLE_RATE;
    parse(&picture(|_, _, i| {
        let angle = (i as f64 * step * hertz + 0.3) * std::f64::consts::TAU;
        ((middle + volts * angle.sin()) * 1000.0).round() as i16
    }))
}

#[test]
fn measures_a_sine() {
    for (hertz, time_ms) in [(440.0, 1), (1000.0, 1), (2345.6, 1), (55.0, 5), (3.0, 100)] {
        for middle in [-4.0, 0.0, 3.0] {
            let setup = Setup { time_ms, ..Setup::default() };
            let m = Measured::new(&sine(hertz, 5.0, middle, time_ms), 0, &setup);
            let near = |a: f64, b: f64, by: f64| assert!((a - b).abs() < by, "{a} {b}");
            near(m.frequency.expect("a frequency"), hertz, hertz * 0.002);
            near(m.max as f64, middle + 5.0, 0.06);
            near(m.min as f64, middle - 5.0, 0.06);
            near(m.peak_to_peak as f64, 10.0, 0.1);
            near(m.mean.unwrap() as f64, middle, 0.35);
            near(m.rms.unwrap() as f64, (middle * middle + 12.5).sqrt(), 0.35);
            assert!(!m.clipped);
        }
    }
}

#[test]
fn no_frequency_without_periods() {
    let setup = Setup::default();
    let frequency = |t: &Trace| Measured::new(t, 0, &setup).frequency;
    assert_eq!(frequency(&parse(&[0; BYTES])), None);
    assert_eq!(frequency(&sine(100.0, 5.0, 0.0, 1)), None, "one period");
    let pulses = [20, 34, 48, 58, 78, 104];
    let irregular = parse(&picture(|_, _, i| if pulses.contains(&i) { 5000 } else { 0 }));
    assert_eq!(frequency(&irregular), None, "only two of five are the same");
    let noise = parse(&picture(|_, _, i| (i * 7919 % 41) as i16));
    assert_eq!(frequency(&noise), None, "noise of 40 mV");
}

/// As on a real Scope at Width x1, which puts the trigger in the middle of the picture.
#[test]
fn two_waves_are_enough_for_a_frequency() {
    let setup = Setup { width: 128, ..Setup::default() };
    for hertz in [793.0, 850.0, 1000.0, 1200.0] {
        let trace = parse(&picture(|_, _, i| {
            let wave = ((i as f64 - 64.0) * hertz / SAMPLE_RATE + 0.75).rem_euclid(1.0);
            if i < 128 { ((wave - 0.5).abs() * 20_000.0 - 5000.0) as i16 } else { 0 }
        }));
        let found = Measured::new(&trace, 0, &setup).frequency.expect("a frequency");
        assert!((found - hertz).abs() < hertz * 0.005, "{hertz}: {found}");
    }
}

/// While the Scope draws column by column, the old picture is still there at the right.
#[test]
fn a_jump_is_no_period() {
    let setup = Setup { time_ms: 500, width: 128, ..Setup::default() };
    let step = 500.0 / SAMPLE_RATE;
    let mut known = 0;
    for drawn in 0..128 {
        let trace = parse(&picture(|_, _, i| {
            let column = if i < drawn { i + 129 } else { i } as f64;
            (5000.0 * (column * step * 3.28 * std::f64::consts::TAU).sin()) as i16
        }));
        let hertz = Measured::new(&trace, 0, &setup).frequency;
        // Without enough whole periods next to each other it is not known.
        assert!(hertz.is_none_or(|hertz| (hertz - 3.28).abs() < 0.1), "{drawn}: {hertz:?}");
        known += hertz.is_some() as usize;
    }
    assert!(known > 64, "{known} of 128");
}

/// Lowest and highest of all samples in each column, as the Scope makes them.
fn columns(time_ms: u16, volts: impl Fn(f64) -> f64) -> Trace {
    let extremes: Vec<_> = (0..COLUMNS)
        .map(|i| {
            let samples = (0..time_ms as usize)
                .map(|n| volts((i * time_ms as usize + n) as f64 / SAMPLE_RATE));
            samples.fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
        })
        .collect();
    parse(&picture(|_, high, i| {
        let (low, top) = extremes[i];
        ((if high == 1 { top } else { low }) * 1000.0).round() as i16
    }))
}

fn measured(time_ms: u16, volts: impl Fn(f64) -> f64) -> Measured {
    let setup = Setup { time_ms, ..Setup::default() };
    Measured::new(&columns(time_ms, volts), 0, &setup)
}

#[test]
fn too_fast_for_the_time_setting() {
    let sine = |hertz: f64| move |t: f64| 5.0 * (t * hertz * std::f64::consts::TAU).sin();
    for (hertz, time_ms) in [(440.0, 50), (440.0, 100), (1000.0, 20), (5000.0, 10)] {
        let m = measured(time_ms, sine(hertz));
        assert_eq!((m.frequency, m.mean, m.rms), (None, None, None), "{hertz} Hz at {time_ms} ms");
        assert!(m.peak_to_peak > 9.9);
    }
    for (hertz, time_ms) in [(440.0, 10), (1000.0, 5), (55.0, 50), (5000.0, 1)] {
        let m = measured(time_ms, sine(hertz));
        let found = m.frequency.expect("a frequency");
        assert!((found - hertz).abs() < hertz * 0.01, "{found}, not {hertz}");
    }
    // A short pulse: the lowest and highest value say nothing about the mean.
    let pulse = |t: f64| if (t * 1000.0).fract() < 0.1 { 5.0 } else { 0.0 };
    let mean = measured(1, pulse).mean.unwrap();
    assert!((mean - 0.5).abs() < 0.02, "{mean}");
    assert_eq!(measured(100, pulse).mean, None);
    // Slower pulses are in few columns, but there the middle is just as wrong.
    for (hertz, long, time_ms) in [(50.0, 0.0001, 100), (80.0, 0.0001, 100), (10.0, 0.001, 500)] {
        let m = measured(time_ms, |t| if t % (1.0 / hertz) < long { 5.0 } else { 0.0 });
        assert_eq!((m.mean, m.rms), (None, None), "{hertz} Hz at {time_ms} ms");
    }
    // In very few columns they hardly change the mean, but the RMS can still be anything.
    let m = measured(100, |t| if t % 0.1 < 0.0001 { 5.0 } else { 0.0 });
    assert!(m.mean.unwrap() < 0.1 && m.rms.is_none(), "{m:?}");
    // And they matter little next to a high voltage.
    let m = measured(100, |t| if t % 0.1 < 0.0001 { 10.5 } else { 10.0 });
    assert!((m.mean.unwrap() - 10.0).abs() < 0.1 && (m.rms.unwrap() - 10.0).abs() < 0.1, "{m:?}");
    // A steady voltage has a mean, however slow, although noise fills every column.
    let steady = |t: f64| 2.0 + 0.02 * (t * 12_345.0).sin();
    let m = measured(500, steady);
    assert!((m.mean.unwrap() - 2.0).abs() < 0.01 && m.frequency.is_none(), "{m:?}");
    let m = measured(500, |t| steady(t) - 2.0);
    assert!(m.mean.unwrap().abs() < 0.01 && m.rms.is_some(), "{m:?}");
    let m = measured(500, |t| 3.0 + 2.0 * (steady(t) - 2.0));
    assert!((m.mean.unwrap() - 3.0).abs() < 0.01, "{m:?}");
}

#[test]
fn noise_adds_no_periods() {
    for seed in 1..=12u32 {
        let mut random = seed;
        let mut noise = || {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 16) as f64 / 65_536.0 * 600.0 - 300.0
        };
        let noise: Vec<_> = (0..COLUMNS).map(|_| noise()).collect();
        let step = 5.0 / SAMPLE_RATE * 100.0 * std::f64::consts::TAU;
        let trace =
            parse(&picture(|_, _, i| (5000.0 * (i as f64 * step).sin() + noise[i]).round() as i16));
        let setup = Setup { time_ms: 5, ..Setup::default() };
        let hertz = Measured::new(&trace, 0, &setup).frequency.unwrap();
        assert!((hertz - 100.0).abs() < 4.0, "seed {seed}: {hertz}");
    }
}

#[test]
fn says_when_a_signal_is_cut_off() {
    let setup = Setup { width: 128, ..Setup::default() };
    let with = |at: usize, value: i16| {
        let trace = parse(&picture(move |c, _, i| if (c, i) == (1, at) { value } else { 0 }));
        [0, 1, 2].map(|ch| Measured::new(&trace, ch, &setup).clipped)
    };
    assert_eq!(with(127, i16::MAX), [false, true, false]);
    assert_eq!(with(5, i16::MIN), [false, true, false]);
    assert_eq!((with(128, i16::MAX), with(5, 32_766)), ([false; 3], [false; 3]));
}

#[test]
fn only_the_width_in_use_counts() {
    let trace = parse(&picture(|_, _, i| if i < 128 { 1000 } else { -9000 }));
    let setup = Setup { width: 128, ..Setup::default() };
    let m = Measured::new(&trace, 0, &setup);
    assert_eq!((m.min, m.max, m.mean), (1.0, 1.0, Some(1.0)));
}

#[test]
fn saves_csv() {
    let path = temporary("one.csv");
    let setup = Setup { width: 128, time_ms: 2, ..Setup::default() };
    save(&path, &parse(&marked(0)), &setup, false).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 129);
    assert_eq!(
        lines[0],
        "picture,received_s,time_s,ch1_min_v,ch1_max_v,ch2_min_v,ch2_max_v,ch3_min_v,ch3_max_v,torn"
    );
    assert_eq!(lines[2], "0,0.0000,0.0000416,0.0010,1.0010,2.0010,3.0010,4.0010,5.0010,0");
    let again = save(&path, &parse(&marked(0)), &setup, false).unwrap_err();
    assert!(again.to_string().contains("already exists"), "{again}");
    // Nothing of a longer old file stays.
    save(&path, &parse(&marked(0)), &Setup::default(), true).unwrap();
    let mut trace = parse(&marked(1));
    trace.torn = true;
    save(&path, &trace, &setup, true).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 129);
    assert_eq!(
        text.lines().nth(2),
        Some("0,0.0000,0.0000416,0.0020,1.0020,2.0020,3.0020,4.0020,5.0020,1")
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn saves_wav() {
    let path = temporary("one.WAV");
    let setup = Setup { time_ms: 2, ..Setup::default() };
    save(&path, &parse(&marked(0)), &setup, false).unwrap();
    let wav = fs::read(&path).unwrap();
    let u32_at = |i: usize| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap());
    let f32_at = |i: usize| f32::from_le_bytes(wav[i..i + 4].try_into().unwrap());
    assert_eq!(
        (&wav[..4], &wav[8..16], &wav[36..40]),
        (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..])
    );
    assert_eq!(u32_at(4) as usize + 8, wav.len());
    assert_eq!(u32_at(40) as usize + 44, wav.len());
    assert_eq!((wav[20], wav[22], wav[34]), (3, 3, 32), "floats, channels, bits");
    assert_eq!((u32_at(24), u32_at(28)), (24_024, 24_024 * 12));
    // The middle of lowest and highest, 10 V as 1.0.
    assert_eq!([f32_at(44), f32_at(48), f32_at(52)], [0.05, 0.25, 0.45]);
    save(&path, &parse(&marked(0)), &Setup { width: 128, ..setup }, true).unwrap();
    let wav = fs::read(&path).unwrap();
    let size = u32::from_le_bytes(wav[40..44].try_into().unwrap());
    assert_eq!((size, wav.len()), (128 * 12, 44 + 128 * 12));
    fs::remove_file(path).unwrap();
}

#[test]
fn records_until_the_time_or_the_stop() {
    let path = temporary("many.csv");
    let setup = Setup::default();
    let long = Duration::from_secs(60);
    let stop = |so_far: labor_scope::record::Recorded| so_far.pictures == 3;
    let mut demo = Source::demo();
    let done = record(&path, || demo.read(), &setup, long, false, stop).unwrap();
    assert_eq!(done, Recorded { pictures: 3, torn: 0, clipped: 0 });
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 1 + 3 * COLUMNS);
    let first: Vec<Vec<&str>> =
        text.lines().skip(1).step_by(COLUMNS).map(|l| l.split(',').collect()).collect();
    assert_eq!([first[0][0], first[1][0], first[2][0]], ["0", "1", "2"]);
    let times: Vec<f64> = first.iter().map(|row| row[1].parse().unwrap()).collect();
    assert!(times[0] == 0.0 && times[0] < times[1] && times[1] < times[2], "{times:?}");
    assert!((0.02..1.0).contains(&times[2]), "in seconds: {times:?}");

    let short = Duration::from_millis(100);
    let done = record(&path, || demo.read(), &setup, short, true, |_| false).unwrap();
    assert!((2..=10).contains(&done.pictures), "{done:?}");
    fs::remove_file(path).unwrap();
}

#[test]
fn says_what_is_wrong_instead_of_stopping() {
    let wrong = |result: io::Result<()>| result.unwrap_err().kind() == io::ErrorKind::InvalidInput;
    let mut demo = Source::demo();
    assert!(wrong(demo.change(&[(Setting::Range(3), 0)]).map(drop)));
    assert!(wrong(demo.save_state(8).map(drop)));
    assert!(demo.save_state(7).is_ok());

    let (path, picture) = (temporary("wrong.csv"), demo.read().unwrap());
    for setup in [(0, 1), (1000, 1), (512, 0)] {
        let setup = Setup { width: setup.0, time_ms: setup.1, ..Setup::default() };
        assert!(wrong(save(&path, &picture, &setup, false)));
        assert!(wrong(Recorder::create(&path, setup, false).map(drop)));
    }
    assert!(!path.exists());
}

#[test]
fn a_recording_is_no_wav() {
    let path = temporary("many.wav");
    let result =
        record(&path, || Source::demo().read(), &Setup::default(), Duration::ZERO, false, |_| true);
    assert!(result.unwrap_err().to_string().contains("gaps"));
    assert!(!path.exists());
}

#[test]
fn keeps_what_it_has_when_the_scope_is_unplugged() {
    let path = temporary("unplugged.csv");
    let mut left = 3;
    let read = || {
        left -= 1;
        if left < 0 { Err(io::Error::other("Gone.")) } else { Ok(parse(&marked(left))) }
    };
    let long = Duration::from_secs(60);
    let error = record(&path, read, &Setup::default(), long, false, |_| false).unwrap_err();
    assert_eq!(error.to_string(), "Gone. The first 3 pictures are saved.");
    assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1 + 3 * COLUMNS);

    // A Scope that says nothing at all does not cost an earlier recording.
    let silent = || Err(io::Error::other("Silent."));
    record(&path, silent, &Setup::default(), long, true, |_| false).unwrap_err();
    assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1 + 3 * COLUMNS);
    fs::remove_file(path).unwrap();
}

#[test]
fn a_recording_has_each_picture_once_and_at_once() {
    let path = temporary("once.csv");
    let mut recorder = Recorder::create(&path, Setup::default(), false).unwrap();
    let mut torn = parse(&marked(1));
    torn.torn = true;
    for trace in [parse(&marked(0)), parse(&marked(0)), torn] {
        recorder.add(&trace).unwrap();
    }
    // In the file already: a crash must not cost it.
    assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1 + 2 * COLUMNS);
    let clipped = parse(&picture(|_, _, _| i16::MAX));
    recorder.add(&clipped).unwrap();
    assert_eq!(recorder.finish().unwrap(), Recorded { pictures: 3, torn: 1, clipped: 1 });
    fs::remove_file(path).unwrap();
}

/// The Scope makes pictures of 1 ms per grid line faster than it sends them.
#[test]
fn one_sample_per_column_is_never_mixed() {
    // Every part is of another picture, and shows its number.
    let mut bytes = [0; BYTES];
    for (i, value) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        *value = (9 - (i / 384) as i16).to_le_bytes();
    }
    let trace = parse(&bytes);
    for width in [128, 256] {
        let setup = Setup { width, ..Setup::default() };
        for channel in 0..CHANNELS {
            let values: Vec<_> = trace.volts(channel, &setup).collect();
            assert!(values.iter().all(|v| *v == values[0] && v.0 == v.1), "{channel}: {values:?}");
        }
    }
    let slower = Setup { time_ms: 2, ..Setup::default() };
    assert!((0..CHANNELS).all(|ch| trace.volts(ch, &slower).all(|(low, high)| low <= high)));
}

/// The program starts at Time 1 ms, also if the Scope has another Time.
#[test]
fn a_slower_picture_stays_a_band() {
    // One column is just being drawn.
    let value = |_, high, i| if i == 60 { [900, 800][high] } else { [-5000, 5000][high] };
    let setup = Setup { width: 128, ..Setup::default() };
    for channel in 0..CHANNELS {
        let m = Measured::new(&parse(&picture(value)), channel, &setup);
        assert_eq!((m.min, m.max, m.mean, m.frequency), (-5.0, 5.0, None, None));
    }
}

#[test]
fn finds_the_width() {
    let noise = |width: usize| parse(&picture(|_, _, i| if i < width { i as i16 % 5 } else { 0 }));
    for width in [128, 256, 512] {
        assert_eq!(noise(width).used_width(), width);
        assert_eq!(Setup::default().fitted(&noise(width)).width, width);
    }
    let narrow = Setup { width: 128, ..Setup::default() };
    assert_eq!(narrow.fitted(&noise(512)).width, 128, "older columns can still be there");
    assert_eq!(parse(&[0; BYTES]).used_width(), COLUMNS, "nothing to see yet");

    let path = temporary("width.csv");
    record(&path, || Ok(noise(128)), &Setup::default(), Duration::ZERO, false, |_| true).unwrap();
    assert_eq!(recorded(&path).0, [128]);
    fs::remove_file(path).unwrap();
}

/// The number of columns in each picture of a recording, and the first channel's lowest value
/// of all rows, in millivolts.
fn recorded(path: &PathBuf) -> (Vec<usize>, Vec<i32>) {
    let text = fs::read_to_string(path).unwrap();
    let mut sizes = Vec::new();
    let mut values = Vec::new();
    for row in text.lines().skip(1) {
        let row: Vec<_> = row.split(',').collect();
        let picture: usize = row[0].parse().unwrap();
        sizes.resize(picture + 1, 0);
        sizes[picture] += 1;
        values.push((row[3].parse::<f64>().unwrap() * 1000.0).round() as i32);
    }
    (sizes, values)
}

/// With a slow Time setting the Scope draws one column at a time, from left to right.
#[test]
fn records_slow_drawing_without_doubles() {
    let path = temporary("slow.csv");
    let setup = Setup { time_ms: 500, width: 128, ..Setup::default() };
    for step in [1, 2, 7] {
        for skip in [0, 100] {
            // Column number n of all time is at n % 128 on the screen, with the value n.
            let screen = |drawn: usize| {
                parse(&picture(move |_, _, i| {
                    let newest = if i < drawn % 128 {
                        drawn / 128 * 128 + i
                    } else {
                        drawn / 128 * 128 + i - 128
                    };
                    if i < 128 { newest as i16 } else { 0 }
                }))
            };
            let mut recorder = Recorder::create(&path, setup, true).unwrap();
            let (from, until) = (128 + skip, 128 * 4 + 50);
            for drawn in (from..=until).step_by(step) {
                recorder.add(&screen(drawn)).unwrap();
            }
            let done = recorder.finish().unwrap();
            let last = from + (until - from) / step * step;
            let (sizes, values) = recorded(&path);
            // From the start of the sweep in which the recording began, until the last column.
            let all: Vec<_> = (128..last as i32).collect();
            assert_eq!(values, all, "steps of {step}, from {from}");
            assert_eq!(sizes, [128, 128, 128, last - 512], "steps of {step}, from {from}");
            assert_eq!((done.pictures, done.torn), (4, 0));
        }
    }
    fs::remove_file(path).unwrap();
}

/// While it draws, every read is torn, but the full picture is put together from whole columns.
#[test]
fn slow_drawing_is_not_torn() {
    let path = temporary("not-torn.csv");
    let setup = Setup { time_ms: 500, width: 128, ..Setup::default() };
    let screen = |drawn: i16| {
        let values = move |_, _, i| drawn / 128 - (i as i16 >= drawn % 128) as i16;
        let mut trace = parse(&picture(values));
        trace.torn = true;
        trace
    };
    let mut recorder = Recorder::create(&path, setup, true).unwrap();
    for drawn in (130..=400).step_by(10) {
        recorder.add(&screen(drawn)).unwrap();
    }
    assert_eq!(recorder.finish().unwrap().torn, 0);
    // One whole picture that changed during the read is torn.
    let mut recorder = Recorder::create(&path, setup, true).unwrap();
    recorder.add(&screen(0)).unwrap();
    assert_eq!(recorder.finish().unwrap(), Recorded { pictures: 1, torn: 1, clipped: 0 });
    fs::remove_file(path).unwrap();
}

/// At a fast Time setting a small change is a new picture, not a part of one.
#[test]
fn records_fast_pictures_with_small_changes() {
    let path = temporary("small.csv");
    let mut recorder = Recorder::create(&path, Setup::default(), true).unwrap();
    for value in 0..3 {
        let changed = parse(&picture(|_, _, i| if i == 60 { value } else { 0 }));
        recorder.add(&changed).unwrap();
    }
    assert_eq!(recorder.finish().unwrap().pictures, 3);
    assert_eq!(recorded(&path).0, [COLUMNS; 3]);
    fs::remove_file(path).unwrap();
}

/// Only the columns with the pulse change, so the time has to say that the drawing went round.
#[test]
fn slow_drawing_keeps_every_pulse() {
    let path = temporary("pulses.csv");
    let setup = Setup { time_ms: 100, width: 128, ..Setup::default() };
    let mut recorder = Recorder::create(&path, setup, true).unwrap();
    // One picture takes 0.27 seconds.
    for (i, pulse) in [None, Some(60), None, Some(20), Some(60), Some(100), None].iter().enumerate()
    {
        let screen = parse(&picture(|_, _, column| if Some(column) == *pulse { 5000 } else { 0 }));
        for part in 0..3 {
            recorder.add_at(&screen, i as f64 * 0.3 + part as f64 * 0.05).unwrap();
        }
    }
    recorder.finish().unwrap();
    let (sizes, values) = recorded(&path);
    assert_eq!(values.iter().filter(|v| **v == 5000).count(), 4);
    // The last one until where it has certainly been drawn.
    assert_eq!(sizes, [128, 128, 128, 128, 128, 128, 101]);
    fs::remove_file(path).unwrap();
}

/// The end of a picture can come in during a read, after the turn of the first channel.
#[test]
fn slow_drawing_waits_for_the_last_columns() {
    let path = temporary("end.csv");
    let setup = Setup { time_ms: 500, width: 128, ..Setup::default() };
    let mut recorder = Recorder::create(&path, setup, true).unwrap();
    // Column number n of all time has the value n. The channels are read one after the other.
    let screen = |drawn: [usize; 3]| {
        parse(&picture(move |channel, _, i| {
            let (rounds, rest) = (drawn[channel] / 128 * 128, drawn[channel] % 128);
            (if i < rest { rounds + i } else { (rounds + i).saturating_sub(128) }) as i16
        }))
    };
    let reads = [[250; 3], [252; 3], [254, 255, 257], [259; 3]];
    for (i, drawn) in reads.into_iter().enumerate() {
        recorder.add_at(&screen(drawn), i as f64 * 0.03).unwrap();
    }
    let values = recorded(&path).1;
    assert_eq!(values, (128..256).collect::<Vec<_>>());
    fs::remove_file(path).unwrap();
}

/// Also with a slow Time setting the Scope can wait for a trigger. Then all columns change.
#[test]
fn records_slow_pictures_whole() {
    let path = temporary("whole.csv");
    let setup = Setup { time_ms: 200, ..Setup::default() };
    for count in 1..=3 {
        let mut recorder = Recorder::create(&path, setup, true).unwrap();
        for i in 0..count {
            recorder.add(&parse(&marked(i))).unwrap();
            recorder.add(&parse(&marked(i))).unwrap();
        }
        // Only after the first one it is not yet clear how the Scope draws.
        assert_eq!(recorder.done.pictures, if count == 1 { 0 } else { count as usize });
        assert_eq!(recorder.finish().unwrap().pictures, count as usize);
        assert_eq!(recorded(&path).0, vec![COLUMNS; count as usize]);
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn the_demo_changes_its_width_as_the_scope_does() {
    let mut demo = Source::demo();
    let mut set = |changes: &[(Setting, i16)]| {
        let settings = demo.change(changes).unwrap();
        [Setting::Width, Setting::Position, Setting::Scroll].map(|setting| settings.get(setting))
    };
    assert_eq!(set(&[(Setting::Position, 100), (Setting::Scroll, 192)]), [512, 100, 192]);
    for same in [512, 300, 9999] {
        assert_eq!(set(&[(Setting::Width, same)]), [512, 100, 192], "{same}");
    }
    assert_eq!(set(&[(Setting::Width, 128)]), [128, 64, 0]);
    // The position is in a state, but the width is not.
    set(&[(Setting::Position, 20)]);
    demo.save_state(0).unwrap();
    demo.change(&[(Setting::Position, 90), (Setting::Width, 256)]).unwrap();
    let back = demo.load_state(0).unwrap();
    assert_eq!([Setting::Width, Setting::Position].map(|setting| back.get(setting)), [256, 20]);
}
