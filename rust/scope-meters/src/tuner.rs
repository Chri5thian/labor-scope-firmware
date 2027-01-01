//! Tuner: smoothed frequency from interpolated rising zero crossings.

use crate::{CHANNELS, Frame, SAMPLE_RATE, fma};

const LEVEL: i16 = 0;
const HYSTERESIS: i16 = 50;
/// A new period counts only after the signal went down to this level.
const REARM: i16 = -1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    Armed,
    Fired,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Channel {
    pub frequency: f32,
    state: State,
    last: i16,
    crossed_at: u32,
    /// Crossing time in samples, between two samples.
    crossing: f32,
    /// Samples since then.
    since: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Tuner {
    pub channels: [Channel; CHANNELS],
    /// Sample counter that wraps every second.
    now: u32,
}

impl Tuner {
    pub const fn new() -> Self {
        Self { channels: [Channel::NEW; CHANNELS], now: 0 }
    }

    pub fn push(&mut self, frame: Frame) {
        for (ch, v) in self.channels.iter_mut().zip(frame) {
            ch.push(v, self.now);
        }
        self.now = (self.now + 1) % SAMPLE_RATE;
    }
}

impl Channel {
    const NEW: Self = Self {
        frequency: 0.0,
        state: State::Idle,
        last: 0,
        crossed_at: 0,
        crossing: 0.0,
        since: 0,
    };

    fn push(&mut self, v: i16, now: u32) {
        const LOW: i16 = LEVEL - HYSTERESIS;
        self.state = match self.state {
            State::Idle if v >= LOW && self.last < LOW => State::Armed,
            State::Armed if v < LOW => State::Idle,
            State::Fired if v <= REARM => State::Idle,
            state => state,
        };
        if self.state == State::Armed && v >= LEVEL {
            self.state = State::Fired;
            self.period(v, now);
        }
        self.last = v;
        self.since = self.since.saturating_add(1);
    }

    fn period(&mut self, v: i16, now: u32) {
        let step = (v as i32 - self.last as i32) as f32;
        let back =
            if step > 0.0 { 1.0 - (LEVEL as i32 - self.last as i32) as f32 / step } else { 1.0 };
        let crossing = now as f32 - back;
        let period = if now < self.crossed_at {
            (SAMPLE_RATE as f32 - self.crossing) + crossing
        } else {
            crossing - self.crossing
        };
        // The original misses whole seconds.
        let period = period + (self.since / SAMPLE_RATE * SAMPLE_RATE) as f32;
        self.since = 0;
        self.crossing = crossing;
        self.crossed_at = now;
        let frequency = SAMPLE_RATE as f32 / period;
        let smoothing = 30.0 / frequency;
        let smoothing = if smoothing > 0.5 { 0.5 } else { smoothing };
        self.frequency = fma(frequency - self.frequency, smoothing, self.frequency);
    }
}

pub const NOTES: &[u8; 12] = b"CCDDEFFGGAAB";
pub const SHARPS: [bool; 12] =
    [false, true, false, true, false, false, true, false, true, false, true, false];

/// What the screen says about a frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub octave: i8,
    pub semitone: usize,
    /// -50 to 50.
    pub cents: i32,
}

impl Reading {
    pub fn new(frequency: f32) -> Self {
        // A half semitone up, so that a note is the middle of its range.
        let octaves = note(frequency) + 1.0 / 24.0;
        let whole = octaves as i32;
        let octave = whole.saturating_sub((whole as f32 > octaves) as i32) as i8;
        let semitones = (octaves - octave as f32) * 12.0;
        let part = semitones - semitones as i32 as f32;
        Self {
            octave,
            // Only an infinite frequency gets past the table. The original reads on there.
            semitone: (semitones as usize).min(NOTES.len() - 1),
            cents: fma(part, 100.0, -50.0) as i32,
        }
    }
}

/// Octaves above C0, so 4.75 for the 440 Hz of A4. No signal gives 0.
pub fn note(frequency: f32) -> f32 {
    const LN_440: f32 = f32::from_bits(0x40c2_c6dc);
    if frequency > 0.0 { (ln(frequency) - LN_440) / core::f32::consts::LN_2 + 4.75 } else { 0.0 }
}

/// Natural logarithm of a positive number, with exactly the rounding errors of the original.
///
/// The number is `1.x * 2^k`. A table has factors `f` that bring `1.x` close to 1, and
/// `-ln(f)`. The rest is a series: `ln(1 + r) = r - r^2/2 + r^3/3 - r^4/4`.
pub fn ln(x: f32) -> f32 {
    /// Factor in 1/2^8, and the bits of minus its logarithm.
    const TABLE: [(u32, u32); 25] = [
        (0x155, 0xbe92_cb01),
        (0x148, 0xbe7d_c8c3),
        (0x13b, 0xbe54_5f68),
        (0x12f, 0xbe2c_99c7),
        (0x125, 0xbe0a_3c2c),
        (0x11a, 0xbdc6_1a2f),
        (0x111, 0xbd83_acc2),
        (0x108, 0xbcfc_14d8),
        (0x100, 0x0000_0000),
        (0x0f8, 0x3d02_0aec),
        (0x0f1, 0x3d77_518e),
        (0x0ea, 0x3db8_0698),
        (0x0e4, 0x3ded_393b),
        (0x0dd, 0x3e16_8b08),
        (0x0d8, 0x3e2d_fa03),
        (0x0d2, 0x3e4a_d2d7),
        (0x0cd, 0x3e63_7fde),
        (0x0c8, 0x3e7c_c8e3),
        (0x0c3, 0x3e8b_5ae6),
        (0x0bf, 0x3e95_f784),
        (0x0ba, 0x3ea3_8c6e),
        (0x0b6, 0x3eae_adef),
        (0x0b2, 0x3eba_0ec4),
        (0x0ae, 0x3ec5_b1cd),
        (0x0ab, 0x3ece_995f),
    ];
    /// `ln(2) * 2^31`
    const LN_2: i64 = 0x58b9_0bfc;

    let bits = x.to_bits();
    let exponent = (bits >> 23) as i32;
    if exponent == 0 {
        return f32::NEG_INFINITY;
    }
    if exponent >= 0xff {
        return if x == f32::INFINITY { x } else { f32::NAN };
    }
    // From 0.75 up to 1.5, in 1/2^24.
    let low = bits >> 22 & 1 == 0;
    let mantissa = (bits & 0x7f_ffff | 0x80_0000) << low as u32;
    let (factor, log) = TABLE[(mantissa as usize >> 16).wrapping_sub(0xbc) >> 3];
    // The product is close to 2^32. Without that bit it is the signed rest.
    let r = mantissa.wrapping_mul(factor) as i32 as f32 / (1u64 << 32) as f32;
    let r2 = r * r;
    let series = r - (r2 * 0.5 - (r * r2 * (1.0 / 3.0) - r2 * r2 * 0.25));
    let k = (exponent - 0x7e - low as i32) << 23;
    let power = ((k as i64 * LN_2 + (1 << 31)) >> 32) as i32 as f32 / (1 << 22) as f32;
    f32::from_bits(log) + series + power
}
