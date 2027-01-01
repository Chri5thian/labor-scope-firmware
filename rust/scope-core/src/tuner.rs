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
    const NEW: Self =
        Self { frequency: 0.0, state: State::Idle, last: 0, crossed_at: 0, crossing: 0.0 };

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
        self.crossing = crossing;
        self.crossed_at = now;
        let frequency = SAMPLE_RATE as f32 / period;
        let smoothing = 30.0 / frequency;
        let smoothing = if smoothing > 0.5 { 0.5 } else { smoothing };
        self.frequency = fma(frequency - self.frequency, smoothing, self.frequency);
    }
}
