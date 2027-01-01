//! Replays recordings of the original firmware's machine code (made with Ghidra's emulator)
//! and requires bit-identical results from the Rust version.
#![expect(clippy::needless_range_loop, reason = "the index names the channel in failures")]

use scope_core::{
    Frame,
    input::{Averager, Calibration, Input, Point},
    lissajous::Lissajous,
    scope::{Edge, Extremes, MAX_WIDTH, Mode, Range, Scope, TimeBase, Trigger},
    tuner::Tuner,
    voltmeter::Voltmeter,
};

struct Tape(std::vec::IntoIter<u8>);

impl Tape {
    fn open(name: &str) -> Self {
        let path = format!("{}/tests/vectors/{name}.bin", env!("CARGO_MANIFEST_DIR"));
        Self(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")).into_iter())
    }
    fn u8(&mut self) -> u8 {
        self.0.next().expect("recording ended early")
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn i16(&mut self) -> i16 {
        self.u16() as i16
    }
    fn u32(&mut self) -> u32 {
        self.u16() as u32 | (self.u16() as u32) << 16
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }
    fn frame(&mut self) -> Frame {
        std::array::from_fn(|_| self.i16())
    }
    fn range(&mut self) -> Range {
        Range { offset_mv: self.i16(), gain: self.u8() }
    }
    fn end(mut self) {
        assert_eq!(self.0.next(), None, "recording not fully used");
    }
}

fn scope_settings(t: &mut Tape, s: &mut Scope) {
    let preset = t.u8() == 1;
    let time = t.u16();
    s.time = if preset { TimeBase::Preset(time as u8) } else { TimeBase::Fine(time) };
    s.width = t.u16();
    s.roll_from = t.u16();
    s.source = t.u8();
    s.mode = [Mode::Auto, Mode::Normal, Mode::Single][t.u8() as usize];
    s.edge = [Edge::Rising, Edge::Falling, Edge::Both][t.u8() as usize];
    s.level_mv = t.i16();
    s.hysteresis_mv = t.i16();
    s.pretrigger = t.u16() as i16;
    for ch in &mut s.channels {
        ch.range = t.range();
    }
}

/// `starts`: each scenario begins with the Scope Width at power-on.
fn scope(name: &str, starts: bool) {
    let mut t = Tape::open(name);
    let (mut samples, mut screens, mut fired) = (0, 0, 0);
    for scenario in 0..t.u32() {
        let mut s = Scope::new();
        if starts {
            s.width = t.u16();
            s.start();
        }
        scope_settings(&mut t, &mut s);
        for n in 0.. {
            let at = format!(
                "{name}, scenario {scenario}, step {n}, {:?} {:?} {:?}",
                s.time, s.mode, s.edge
            );
            match t.u8() {
                0 => {
                    let before = s.trigger();
                    s.push(t.frame());
                    assert_eq!(s.ready(), t.u8() != 0, "ready: {at}");
                    let state = [Trigger::Idle, Trigger::Armed, Trigger::Fired, Trigger::Held];
                    assert_eq!(s.trigger(), state[t.u8() as usize], "trigger: {at}");
                    fired += (s.trigger() == Trigger::Fired && before != Trigger::Fired) as u32;
                    samples += 1;
                }
                1 => {
                    let ch = t.u8() as usize;
                    let width = s.width as usize;
                    let mut got = [Extremes { min: 0, max: 0 }; MAX_WIDTH];
                    let stats = s.read(ch, &mut got);
                    let min: Vec<i16> = (0..width).map(|_| t.i16()).collect();
                    let max: Vec<i16> = (0..width).map(|_| t.i16()).collect();
                    for x in 0..width {
                        assert_eq!(
                            (got[x].min, got[x].max),
                            (min[x], max[x]),
                            "x {x} ch {ch}: {at}"
                        );
                    }
                    let [low, high, mean, peak_to_peak, rms] = std::array::from_fn(|_| t.i16());
                    let got = [stats.range.min, stats.range.max, stats.peak_to_peak];
                    assert_eq!(got, [low, high, peak_to_peak], "stats ch {ch}: {at}");
                    // Fixed: the original rounds after each sample.
                    for (got, want) in [(stats.mean, mean), (stats.rms, rms)] {
                        assert!(got.abs_diff(want) < 2, "{got} {want}, stats ch {ch}: {at}");
                    }
                    screens += 1;
                }
                2 => s.release(),
                3 => s.run(),
                4 => s.stop(),
                5 => scope_settings(&mut t, &mut s),
                _ => break,
            }
        }
    }
    t.end();
    println!("{name}: {samples} samples, {screens} screens, {fired} triggers");
    assert!(screens > 0 && fired > 0, "{name} does not exercise the scope");
}

#[test]
fn scope_width_changed_after_the_start() {
    for name in ["scope_start0", "scope_start1", "scope_start2"] {
        scope(name, true);
    }
}

#[test]
fn scope_0() {
    scope("scope0", false);
}

#[test]
fn scope_1() {
    scope("scope1", false);
}

#[test]
fn scope_2() {
    scope("scope2", false);
}

#[test]
fn scope_3() {
    scope("scope3", false);
}

#[test]
fn input() {
    let mut t = Tape::open("input");
    let (scenarios, n) = (t.u32(), t.u32());
    for scenario in 0..scenarios {
        let mut input = Input { inverted: t.u8() == 1, ..Default::default() };
        let allow_ac = t.u8() == 1;
        for ch in 0..3 {
            input.calibration[ch] =
                Calibration { offset: t.i16(), gain_below: t.f32(), gain_above: t.f32() };
            input.ac[ch] = t.u8() == 1;
        }
        for i in 0..n {
            let raw = std::array::from_fn(|_| t.u16());
            assert_eq!(
                input.couple(input.volts(raw), allow_ac),
                t.frame(),
                "scenario {scenario}, sample {i}"
            );
        }
    }
    t.end();
}

#[test]
fn lissajous() {
    let mut t = Tape::open("lissajous");
    let (scenarios, n) = (t.u32(), t.u32());
    for scenario in 0..scenarios {
        let mut l = Box::new(Lissajous::new());
        l.span = t.u32();
        for r in &mut l.ranges {
            *r = t.range();
        }
        for _ in 0..n {
            l.push(t.frame());
        }
        assert_eq!(l.pos, t.u32() as usize, "scenario {scenario}");
        for ch in 0..3 {
            for i in 0..l.pos {
                assert_eq!(l.points[ch][i], t.i16(), "scenario {scenario}, ch {ch}, point {i}");
            }
        }
    }
    t.end();
}

#[test]
fn voltmeter() {
    let mut t = Tape::open("voltmeter");
    let mut v = Voltmeter::default();
    for window in 0..t.u32() {
        v.reset = t.u8() != 0;
        for _ in 0..4800 {
            v.push(t.frame());
        }
        for ch in 0..3 {
            let want: [f32; 6] = std::array::from_fn(|_| t.f32());
            let (m, r) = (v.mean[ch], v.rms[ch]);
            assert_eq!(
                [m.min, m.max, m.now, r.min, r.max, r.now],
                want,
                "window {window}, ch {ch}"
            );
        }
    }
    t.end();
}

#[test]
fn tuner() {
    let mut t = Tape::open("tuner");
    let (scenarios, n) = (t.u32(), t.u32());
    for scenario in 0..scenarios {
        let mut tuner = Tuner::default();
        // Silence brings the counter to the recorded start without any other effect.
        for _ in 0..t.u32() {
            tuner.push([0; 3]);
        }
        for i in 0..n {
            tuner.push(t.frame());
            for ch in 0..3 {
                let (got, want) = (tuner.channels[ch].frequency, t.f32());
                assert_eq!(
                    got.to_bits(),
                    want.to_bits(),
                    "scenario {scenario}, sample {i}, ch {ch}"
                );
            }
        }
    }
    t.end();
}

#[test]
fn calibration() {
    let mut t = Tape::open("calibration");
    for case in 0..t.u32() {
        let [low, mid, high] = std::array::from_fn(|_| Point { adc: t.f32(), mv: t.i16() });
        let cal = Calibration::from_points(low, mid, high);
        let want = Calibration { offset: t.i16(), gain_below: t.f32(), gain_above: t.f32() };
        assert_eq!(cal, want, "case {case}");
        assert_eq!(cal.apply_mean(t.f32()), t.i16(), "case {case}");
    }
    let mut avg = Averager { window: t.u32() as u16, ..Default::default() };
    for i in 0..t.u32() {
        avg.push(std::array::from_fn(|_| t.u16()));
        assert_eq!(avg.mean, std::array::from_fn(|_| t.f32()), "reading {i}");
    }
    t.end();
}
