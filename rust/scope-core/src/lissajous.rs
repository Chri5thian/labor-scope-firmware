//! X/Y view: averages samples into a scrolling buffer per channel.

use crate::{CHANNELS, Frame, GAINS, saturate, scope::Range};

pub const LENGTH: usize = 12_000;

#[derive(Clone, Debug)]
pub struct Lissajous {
    pub ranges: [Range; CHANNELS],
    /// Samples per point minus one.
    pub span: u32,
    pub running: bool,
    tick: u32,
    sum: [i32; CHANNELS],
    pub pos: usize,
    pub points: [[i16; LENGTH]; CHANNELS],
}

impl Lissajous {
    pub const fn new() -> Self {
        Self {
            ranges: [Range { offset_mv: 0, gain: 0 }; CHANNELS],
            span: 0,
            running: true,
            tick: 0,
            sum: [0; CHANNELS],
            pos: 0,
            points: [[0; LENGTH]; CHANNELS],
        }
    }

    pub fn push(&mut self, frame: Frame) {
        if !self.running {
            return;
        }
        for i in 0..CHANNELS {
            self.sum[i] += frame[i].saturating_add(self.ranges[i].offset_mv) as i32;
        }
        if self.tick < self.span {
            self.tick += 1;
            return;
        }
        let count = (self.tick as i16).wrapping_add(1) as f32;
        for i in 0..CHANNELS {
            let gain = GAINS[self.ranges[i].gain as usize];
            self.points[i][self.pos] = saturate(self.sum[i] as f32 * gain / count);
            self.sum[i] = 0;
        }
        self.tick = 0;
        self.pos = (self.pos + 1) % LENGTH;
    }
}

impl Default for Lissajous {
    fn default() -> Self {
        Self::new()
    }
}
