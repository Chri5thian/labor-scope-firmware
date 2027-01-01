//! From raw ADC values to calibrated, optionally AC-coupled millivolts.

use crate::{CHANNELS, Frame};

/// ADC zero point and the two slopes (mV per ADC step) on either side of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    pub offset: i16,
    pub gain_below: f32,
    pub gain_above: f32,
}

impl Default for Calibration {
    fn default() -> Self {
        Self::new()
    }
}

/// A measured ADC average with the voltage that was applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub adc: f32,
    pub mv: i16,
}

impl Calibration {
    /// In use until a calibration is loaded.
    pub const fn new() -> Self {
        let gain = -4.8828125;
        Self { offset: 2048, gain_below: gain, gain_above: gain }
    }

    pub fn from_points(low: Point, mid: Point, high: Point) -> Self {
        let slope = |a: Point, b: Point| (b.mv as i32 - a.mv as i32) as f32 / (b.adc - a.adc);
        let gain_above = slope(low, mid);
        let gain_below = slope(mid, high);
        let gain = if mid.mv >= 0 { gain_above } else { gain_below };
        Self { offset: (mid.adc - mid.mv as f32 / gain) as i32 as i16, gain_below, gain_above }
    }

    #[inline]
    pub fn apply(&self, raw: u16) -> i16 {
        let x = raw.wrapping_sub(self.offset as u16) as i16;
        let gain = if x >= 0 { self.gain_above } else { self.gain_below };
        (x as f32 * gain) as i32 as i16
    }

    /// Calibrated value of an averaged reading.
    pub fn apply_mean(&self, mean: f32) -> i16 {
        let x = mean - self.offset as f32;
        let gain = if x < 0.0 { self.gain_below } else { self.gain_above };
        (x * gain) as i32 as i16
    }
}

/// Software AC coupling: a one-pole high-pass filter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcCoupling {
    pub last_in: i32,
    pub last_out: i32,
}

impl AcCoupling {
    const DECAY: f32 = 0.9995;

    #[inline]
    pub fn step(&mut self, x: i16) -> i16 {
        let x = x as i32;
        self.last_out =
            ((self.last_out as f32 * Self::DECAY) as i32).wrapping_add(x - self.last_in);
        self.last_in = x;
        self.last_out as i16
    }
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub calibration: [Calibration; CHANNELS],
    pub ac: [bool; CHANNELS],
    pub coupling: [AcCoupling; CHANNELS],
    /// Board version 3 has an inverted input stage.
    pub inverted: bool,
}

impl Input {
    pub const fn new() -> Self {
        Self {
            calibration: [Calibration::new(); CHANNELS],
            ac: [false; CHANNELS],
            coupling: [AcCoupling { last_in: 0, last_out: 0 }; CHANNELS],
            inverted: false,
        }
    }

    /// ADC values as if the input stage was not inverted.
    pub fn upright(&self, raw: [u16; CHANNELS]) -> [u16; CHANNELS] {
        if self.inverted { raw.map(|raw| 0xfff_u16.wrapping_sub(raw)) } else { raw }
    }

    /// Millivolts at the inputs.
    pub fn volts(&self, raw: [u16; CHANNELS]) -> Frame {
        let raw = self.upright(raw);
        core::array::from_fn(|i| self.calibration[i].apply(raw[i]))
    }

    /// `allow_ac` is false in the voltmeter, which always shows the real DC level.
    pub fn couple(&mut self, volts: Frame, allow_ac: bool) -> Frame {
        core::array::from_fn(|i| {
            if allow_ac && self.ac[i] { self.coupling[i].step(volts[i]) } else { volts[i] }
        })
    }
}

/// Averages raw readings for the calibration screens.
#[derive(Clone, Debug, Default)]
pub struct Averager {
    pub window: u16,
    pub count: u16,
    pub sum: [u32; CHANNELS],
    pub mean: [f32; CHANNELS],
}

impl Averager {
    pub const fn new() -> Self {
        Self { window: 0, count: 0, sum: [0; CHANNELS], mean: [0.0; CHANNELS] }
    }

    pub fn push(&mut self, raw: [u16; CHANNELS]) {
        for (sum, raw) in self.sum.iter_mut().zip(raw) {
            *sum += raw as u32;
        }
        self.count += 1;
        if self.count < self.window {
            return;
        }
        for (mean, sum) in self.mean.iter_mut().zip(&mut self.sum) {
            *mean = *sum as i32 as f32 / self.count as f32;
            *sum = 0;
        }
        self.count = 0;
    }
}
