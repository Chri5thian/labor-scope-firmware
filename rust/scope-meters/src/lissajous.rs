//! X/Y view: averages samples into a scrolling buffer per channel.

use crate::{CHANNELS, Frame, GAINS, Range, SAMPLE_RATE, saturate};

pub const LENGTH: usize = 12_000;
/// Points per turn of the time setting. Also the fewest that are shown.
pub const POINTS: i32 = 500;
/// The longest time shows every point, and averages this many samples plus one per point.
pub const MAX_SPAN: i16 = 31;
/// The channels for the horizontal and the vertical axis.
pub const AXES: [[u8; 2]; 3] = [[0, 1], [0, 2], [1, 2]];

/// The shown time in milliseconds.
pub fn time(count: u16, span: u32) -> u32 {
    (span + 1) * count as u32 * 1000 / SAMPLE_RATE
}

/// Points to show, and samples per point minus one, for at least so many milliseconds.
pub fn points_for(milliseconds: i16) -> (u16, u32) {
    let enough = |&(count, span): &(u16, u32)| time(count, span) as i32 >= milliseconds as i32;
    let fewer = (1..=LENGTH as i32 / POINTS).map(|i| ((i * POINTS) as u16, 0));
    let mut all = fewer.chain((1..=MAX_SPAN as u32).map(|span| (LENGTH as u16, span)));
    all.find(enough).unwrap_or((LENGTH as u16, MAX_SPAN as u32))
}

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
