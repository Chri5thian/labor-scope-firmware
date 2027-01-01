//! Voltmeter: mean and RMS ten times a second, with held extremes.

use crate::{CHANNELS, Frame, SAMPLE_RATE, sqrt};

const WINDOW: u32 = SAMPLE_RATE / 10;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub min: f32,
    pub max: f32,
    pub now: f32,
}

impl Held {
    const ZERO: Self = Self { min: 0.0, max: 0.0, now: 0.0 };

    fn update(&mut self, now: f32, reset: bool) {
        self.now = now;
        self.min = if reset || now < self.min { now } else { self.min };
        self.max = if reset || now > self.max { now } else { self.max };
    }
}

#[derive(Clone, Debug, Default)]
pub struct Voltmeter {
    pub mean: [Held; CHANNELS],
    pub rms: [Held; CHANNELS],
    /// Set to restart min and max at the next reading.
    pub reset: bool,
    sum: [i32; CHANNELS],
    sum_sq: [f32; CHANNELS],
    count: u32,
}

impl Voltmeter {
    pub const fn new() -> Self {
        Self {
            mean: [Held::ZERO; CHANNELS],
            rms: [Held::ZERO; CHANNELS],
            reset: false,
            sum: [0; CHANNELS],
            sum_sq: [0.0; CHANNELS],
            count: 0,
        }
    }

    pub fn push(&mut self, frame: Frame) {
        for (i, v) in frame.into_iter().enumerate() {
            let v = v as i32;
            self.sum[i] += v;
            self.sum_sq[i] += (v * v) as f32;
        }
        self.count += 1;
        if self.count < WINDOW {
            return;
        }
        let count = self.count as f32;
        for i in 0..CHANNELS {
            self.mean[i].update(self.sum[i] as f32 / count, self.reset);
            self.rms[i].update(sqrt(self.sum_sq[i] / count), self.reset);
        }
        self.reset = false;
        self.sum = [0; CHANNELS];
        self.sum_sq = [0.0; CHANNELS];
        self.count = 0;
    }
}
