//! Scope view: min/max decimation, trigger, pre-trigger history and roll mode.

pub use scope_meters::Range;

use crate::{CHANNELS, Frame, GAINS, fma, saturate, sqrt};

pub const MAX_WIDTH: usize = 512;
/// Room for old columns. How many of them are in use depends on the width, see [`Scope::start`].
const RING: usize = 2 * MAX_WIDTH;
const EMPTY: Extremes = Extremes { min: 20_000, max: -20_000 };

/// Samples per column minus one, for the preset time steps (1 to 2000).
pub const TIME_STEPS: [u16; 11] = [0, 1, 4, 9, 19, 49, 99, 199, 499, 999, 1999];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extremes {
    pub min: i16,
    pub max: i16,
}

impl Extremes {
    fn add(&mut self, v: i16) {
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Auto,
    Normal,
    Single,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Rising,
    Falling,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Idle,
    Armed,
    Fired,
    /// Stopped by the user or after a single shot.
    Held,
}

/// Time per column: a preset from [`TIME_STEPS`] or an exact sample count minus one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeBase {
    Preset(u8),
    Fine(u16),
}

impl TimeBase {
    pub fn span(self) -> u16 {
        match self {
            Self::Preset(i) => TIME_STEPS[i as usize],
            Self::Fine(n) => n,
        }
    }
}

/// Measurements over one screen, in mV.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub range: Extremes,
    pub mean: i16,
    pub peak_to_peak: i16,
    pub rms: i16,
}

impl Stats {
    pub const ZERO: Self =
        Self { range: Extremes { min: 0, max: 0 }, mean: 0, peak_to_peak: 0, rms: 0 };
}

#[derive(Clone, Debug)]
struct Running {
    range: Extremes,
    sum: i64,
    sum_sq: u64,
    count: u32,
}

impl Running {
    const NEW: Self = Self { range: EMPTY, sum: 0, sum_sq: 0, count: 0 };
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub range: Range,
    /// Range in use when the shown screen was captured.
    pub captured_range: Range,
    column: Extremes,
    min_at: u16,
    max_at: u16,
    /// Extremes of the last two columns, in the order they occurred.
    now: (i16, i16),
    before: (i16, i16),
    stats: Running,
    history: [Extremes; RING],
    screen: [Extremes; MAX_WIDTH + 1],
}

impl Channel {
    const NEW: Self = Self {
        range: Range { offset_mv: 0, gain: 0 },
        captured_range: Range { offset_mv: 0, gain: 0 },
        column: EMPTY,
        min_at: 0,
        max_at: 0,
        now: (0, 0),
        before: (0, 0),
        // The original's first measurement starts from 0 instead of from no value.
        stats: Running { range: Extremes { min: 0, max: 0 }, ..Running::NEW },
        history: [Extremes { min: 0, max: 0 }; RING],
        screen: [Extremes { min: 0, max: 0 }; MAX_WIDTH + 1],
    };

    fn sample(&mut self, v: i16, at: u16) {
        if v < self.column.min {
            self.column.min = v;
            self.min_at = at;
        }
        if v > self.column.max {
            self.column.max = v;
            self.max_at = at;
        }
        self.stats.range.add(v);
        // The original adds them as f32, which is volts wrong after a minute.
        self.stats.sum += v as i64;
        self.stats.sum_sq += (v as i32 * v as i32) as u64;
        // Runs over after a day without a new screen.
        self.stats.count = self.stats.count.wrapping_add(1);
    }

    fn end_column(&mut self, pos: usize) {
        let Extremes { min, max } = self.column;
        self.before = self.now;
        self.now = if self.max_at <= self.min_at { (max, min) } else { (min, max) };
        self.history[pos] = self.column;
        self.column = EMPTY;
    }
}

#[derive(Clone, Debug)]
pub struct Scope {
    pub channels: [Channel; CHANNELS],
    pub time: TimeBase,
    /// Number in [`Scope::time`] when the shown screen was captured, without its kind.
    captured_time: u16,
    /// Columns per screen: 128, 256 or 512.
    pub width: u16,
    /// Time bases with a span of at least this many samples scroll instead of trigger.
    pub roll_from: u16,
    pub source: u8,
    pub mode: Mode,
    pub edge: Edge,
    pub level_mv: i16,
    pub hysteresis_mv: i16,
    /// Columns shown before the trigger. Only a damaged state file makes it negative.
    pub pretrigger: i16,
    captured_pretrigger: i16,
    pub running: bool,
    ready: bool,
    trigger: Trigger,
    fired_at: u32,
    /// Where between two columns the level was crossed, 0 to 1.
    fraction: f32,
    tick: u32,
    pos: u32,
    /// Old columns that are kept.
    kept: u32,
    column: i16,
    last_mid: i16,
}

impl Scope {
    /// The original's power-on state.
    pub const fn new() -> Self {
        Self {
            channels: [const { Channel::NEW }; CHANNELS],
            time: TimeBase::Preset(0),
            captured_time: 0,
            width: MAX_WIDTH as u16,
            roll_from: 500,
            source: 0,
            mode: Mode::Auto,
            edge: Edge::Rising,
            level_mv: 0,
            hysteresis_mv: 50,
            pretrigger: MAX_WIDTH as i16 / 2,
            captured_pretrigger: MAX_WIDTH as i16 / 2,
            running: true,
            ready: false,
            trigger: Trigger::Idle,
            fired_at: 0,
            fraction: 0.0,
            tick: 0,
            pos: 0,
            kept: RING as u32,
            column: 0,
            last_mid: 0,
        }
    }

    /// Call once at power-on, after the saved settings are applied. As in the original, a wider
    /// screen that is chosen later does not keep more old columns: its left part then shows newer
    /// columns, until the next power-on. [`Self::keep_all`] repairs that.
    pub fn start(&mut self) {
        self.running = true;
        self.kept = 2 * self.width as u32;
        self.pretrigger = (self.width / 2) as i16;
        self.captured_pretrigger = self.pretrigger;
    }

    /// New: a width from the computer, at any moment. What was being drawn starts over.
    pub fn set_width(&mut self, width: u16) {
        self.width = width;
        self.pretrigger = (width / 2) as i16;
        self.column = 0;
        if self.trigger != Trigger::Held {
            self.trigger = Trigger::Idle;
        }
    }

    /// New: keeps enough old columns for every width.
    pub fn keep_all(&mut self) {
        self.kept = RING as u32;
    }

    /// New: forgets what was measured since the last picture, which can be of long ago.
    pub fn measure_again(&mut self) {
        for ch in &mut self.channels {
            ch.stats = Running::NEW;
        }
    }

    pub fn run(&mut self) {
        self.running = true;
        self.trigger = Trigger::Idle;
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.trigger = Trigger::Held;
    }

    /// Leave the held state without starting, when another trigger mode is chosen.
    pub fn unhold(&mut self) {
        if self.trigger == Trigger::Held {
            self.trigger = Trigger::Idle;
        }
    }

    /// Samples per column minus one of the shown screen. As in the original, its number counts as
    /// the kind of time that is set now, so this is wrong when that was changed since. Past the
    /// last preset the original reads other data: this takes the last preset.
    pub fn captured_span(&self) -> u16 {
        match self.time {
            TimeBase::Preset(_) => {
                TIME_STEPS[(self.captured_time as usize).min(TIME_STEPS.len() - 1)]
            }
            TimeBase::Fine(_) => self.captured_time,
        }
    }

    /// Pre-trigger columns that were in use when the shown screen was captured.
    pub fn captured_pretrigger(&self) -> i16 {
        self.captured_pretrigger
    }

    pub fn trigger(&self) -> Trigger {
        self.trigger
    }

    /// A full screen is waiting to be read.
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// Accept the next screen; a single shot stops here.
    pub fn release(&mut self) {
        self.ready = false;
        if self.mode == Mode::Single { self.stop() } else { self.trigger = Trigger::Idle }
    }

    /// Feed one sample per channel.
    pub fn push(&mut self, frame: Frame) {
        for (ch, v) in self.channels.iter_mut().zip(frame) {
            ch.sample(v, self.tick as u16);
        }
        let span = self.time.span();
        if self.tick < span as u32 {
            self.tick += 1;
            return;
        }
        self.tick = 0;
        let pos = self.pos as usize;
        for ch in &mut self.channels {
            ch.end_column(pos);
        }
        if span < self.roll_from {
            self.triggered_column(pos);
        } else if self.running {
            // Roll mode shows every new column at once.
            if self.append_column(pos) {
                self.show();
            }
        }
        self.pos = (self.pos + 1) % self.kept;
    }

    fn triggered_column(&mut self, pos: usize) {
        self.detect(pos);
        if !self.running || self.ready {
            return;
        }
        if self.trigger != Trigger::Fired {
            if self.mode == Mode::Auto {
                self.append_column(pos);
            }
            return;
        }
        // Fill the screen from the trigger outwards, one old and one new column at a time.
        let before = self.captured_pretrigger - 1 - self.column;
        let after = self.captured_pretrigger + self.column;
        let fits = after as i32 <= self.width as i32;
        if before >= 0 {
            let mut from = (self.fired_at as i16 - 1 - self.column) as i32;
            if from < 0 {
                from += self.kept as i32;
            }
            // Still below 0 with the trigger far to the right: the original then reads other data.
            self.copy_column(from.rem_euclid(RING as i32) as usize, before as usize);
        }
        if fits && after >= 0 {
            self.copy_column(pos, after as usize);
        }
        if before >= 0 || fits { self.column += 1 } else { self.finish() }
    }

    /// Left-to-right drawing, for roll mode and for auto mode without a trigger.
    /// Returns false when `column` is past the end, after the width was made smaller.
    /// As in the original, drawing then waits for the next trigger.
    fn append_column(&mut self, pos: usize) -> bool {
        if self.column as i32 > self.width as i32 {
            return false;
        }
        self.copy_column(pos, self.column as usize);
        self.column += 1;
        if self.column as i32 > self.width as i32 {
            self.finish();
        }
        true
    }

    fn copy_column(&mut self, from: usize, to: usize) {
        for ch in &mut self.channels {
            ch.screen[to] = ch.history[from];
        }
    }

    fn finish(&mut self) {
        self.column = 0;
        self.show();
    }

    fn show(&mut self) {
        self.captured_time = match self.time {
            TimeBase::Preset(i) => i as u16,
            TimeBase::Fine(n) => n,
        };
        self.ready = true;
        for ch in &mut self.channels {
            ch.captured_range = ch.range;
        }
    }

    fn detect(&mut self, pos: usize) {
        let ch = &self.channels[self.source as usize];
        let mid = ((ch.now.0 as i32 + ch.before.1 as i32) / 2) as i16;
        let (level, last) = (self.level_mv, self.last_mid);
        if matches!(self.trigger, Trigger::Idle | Trigger::Armed) {
            let armed = self.trigger == Trigger::Armed;
            let (arm, rising) = match self.edge {
                Edge::Rising => {
                    let low = level.wrapping_sub(self.hysteresis_mv);
                    (mid >= low && (armed || last < low), (mid >= level).then_some(true))
                }
                Edge::Falling => {
                    let high = level.wrapping_add(self.hysteresis_mv);
                    (mid <= high && (armed || last > high), (mid <= level).then_some(false))
                }
                Edge::Both if mid < level => (true, (level <= last).then_some(false)),
                Edge::Both if last <= level => (true, Some(true)),
                Edge::Both => (true, (mid == level).then_some(false)),
            };
            self.trigger = if arm { Trigger::Armed } else { Trigger::Idle };
            if let (true, Some(rising)) = (arm, rising) {
                let sign = if rising { 1 } else { -1 };
                let step = (sign * (mid as i32 - last as i32)) as f32;
                let part = (sign * (level as i32 - last as i32)) as f32;
                self.fraction = if step > 0.0 { part / step } else { 0.0 };
                self.trigger = Trigger::Fired;
                self.column = 0;
                self.fired_at = pos as u32;
                self.captured_pretrigger = self.pretrigger;
            }
        }
        self.last_mid = mid;
    }

    /// Scaled trace of the captured screen, one min/max pair per column of `out`.
    /// Also closes the channel's measurements and starts new ones.
    pub fn read(&mut self, channel: usize, out: &mut [Extremes]) -> Stats {
        let ch = &mut self.channels[channel];
        let gain = GAINS[ch.range.gain as usize];
        let offset = ch.range.offset_mv as f32;
        let fraction = self.fraction;
        let scale = |a: i16, b: i16| {
            let v = fma((b as i32 - a as i32) as f32, fraction, a as f32) as i32 as f32;
            saturate(fma(v, gain, offset))
        };
        for (out, pair) in out.iter_mut().zip(ch.screen.windows(2)).take(self.width as usize) {
            out.min = scale(pair[0].min, pair[1].min);
            out.max = scale(pair[0].max, pair[1].max);
        }
        let done = core::mem::replace(&mut ch.stats, Running::NEW);
        let count = done.count as f32;
        Stats {
            range: done.range,
            mean: (done.sum as f32 / count) as i32 as i16,
            peak_to_peak: done.range.max.wrapping_sub(done.range.min),
            rms: sqrt(done.sum_sq as f32 / count) as i32 as i16,
        }
    }
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}
