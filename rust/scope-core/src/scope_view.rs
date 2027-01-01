//! The scope screen: waveform, grid, trigger marks, and its settings.

pub use scope_protocol::{PART, PARTS};
use scope_protocol::{Picture, Setting};

use crate::{
    CHANNELS, GAINS, SAMPLE_RATE,
    assets::{ARROW, SMALL, TITLE},
    canvas::{Align, Canvas, Rotation},
    fma, label,
    lissajous::AXES,
    menu::{Event, PopupStyle, Screen, Ui, step, step_wide},
    scope::{Edge, Extremes, MAX_WIDTH, Mode, Range, Scope, Stats, TIME_STEPS, TimeBase, Trigger},
    text::Label,
};

const SCREEN: i16 = 128;
/// Full scale of a trace, up or down from its middle.
const FULL_SCALE_MV: i32 = 10_000;
const LIMIT_MV: i32 = 20_000;
const STEP_MV: i32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Run,
    Channel,
    Time,
    Scroll,
    Range,
    Offset,
    Coupling,
    Show,
    Mode,
    Edge,
    Level,
    Source,
    Pretrigger,
    Grid,
    Measure,
}

/// Menu texts, on one or two lines. The popup shows the second line only.
const ITEMS: [(Item, &str, &str); 15] = [
    (Item::Run, "", "Run"),
    (Item::Channel, "", "Ch"),
    (Item::Time, "", "Time"),
    (Item::Scroll, "Win", "Pos"),
    (Item::Range, "", "Range"),
    (Item::Offset, "", "Offset"),
    (Item::Coupling, "AC/DC", "Couple"),
    (Item::Show, "", "Show"),
    (Item::Mode, "Trig", "Mode"),
    (Item::Edge, "Trig", "Edge"),
    (Item::Level, "Trig", "Level"),
    (Item::Source, "Trig", "Ch"),
    (Item::Pretrigger, "Trig", "Pos"),
    (Item::Grid, "", "Grid"),
    (Item::Measure, "", "Measure"),
];

/// Two channels to show together.
pub(crate) const PAIRS: [(&str, [u8; 2]); 3] =
    [("1+2", AXES[0]), ("1+3", AXES[1]), ("2+3", AXES[2])];
pub(crate) const GRIDS: [&str; 4] = ["Off", "Cross", "Dots", "On"];
const MODES: [Mode; 3] = [Mode::Auto, Mode::Normal, Mode::Single];
const EDGES: [Edge; 3] = [Edge::Rising, Edge::Falling, Edge::Both];
const MEASUREMENTS: [&str; 5] = ["Vmin", "Vmax", "Vavg", "Vpp", "Vrms"];

/// Size of the saved settings.
pub const SAVED: usize = 36;

/// Where a trace is drawn: row of 0 V and pixels for full scale.
#[derive(Clone, Copy)]
struct Lane {
    middle: i16,
    half: i16,
}

const SINGLE: [Lane; 1] = [Lane { middle: 32, half: 32 }];
const DOUBLE: [Lane; 2] = [Lane { middle: 16, half: 16 }, Lane { middle: 48, half: 16 }];

impl Lane {
    fn rows(self, mv: i32) -> i32 {
        self.half as i32 * mv / FULL_SCALE_MV
    }
}

/// Captured screens: per channel all minima, then all maxima, as in the original's memory.
pub type Columns = [[i16; 2 * MAX_WIDTH]; CHANNELS];

#[derive(Clone, Debug)]
pub struct ScopeView {
    pub channel: u8,
    /// 0 shows the chosen channel, 1 to 3 one of [`PAIRS`].
    pub show: u8,
    pub grid: u8,
    pub measure: u8,
    /// Columns the shown window is moved from the middle of the captured screen.
    pub scroll: i16,
    columns: Columns,
    stats: [Stats; CHANNELS],
    /// First shown column. None until there is data.
    start: Option<i16>,
    /// The last start without a finished screen at that moment. Only another one than this moves
    /// a stopped screen, so a change just before a finished screen and back after it does not.
    last_start: i16,
    /// How [`Self::columns`] was made, for the computer.
    picture: Picture,
}

impl ScopeView {
    pub const fn new() -> Self {
        Self {
            channel: 0,
            show: 0,
            grid: 3,
            measure: 0,
            scroll: 0,
            columns: [[0; 2 * MAX_WIDTH]; CHANNELS],
            stats: [Stats::ZERO; CHANNELS],
            start: None,
            last_start: 0,
            picture: Picture {
                count: 0,
                time: 1,
                width: MAX_WIDTH as i16,
                ranges: [0; CHANNELS],
                offsets: [0; CHANNELS],
            },
        }
    }

    /// When the screen opens.
    pub fn enter(ui: &mut Ui) {
        ui.enter(ITEMS.len() as u8);
    }

    /// Fetches a finished screen, if there is one. Call this all the time, on every screen.
    pub fn update(&mut self, scope: &mut Scope) {
        let start = (scope.width / 2) as i16 + self.scroll - SCREEN / 2;
        if scope.ready() {
            let mut out = [Extremes::default(); MAX_WIDTH];
            for (ch, columns) in self.columns.iter_mut().enumerate() {
                self.stats[ch] = scope.read(ch, &mut out);
                let (min, max) = columns.split_at_mut(MAX_WIDTH);
                for (i, column) in out[..scope.width as usize].iter().enumerate() {
                    (min[i], max[i]) = (column.min, column.max);
                }
            }
            self.picture = Picture {
                count: self.picture.count.wrapping_add(1),
                time: scope.captured_span() as i16 + 1,
                width: scope.width as i16,
                ranges: scope.channels.each_ref().map(|channel| channel.range.gain as i16),
                offsets: scope.channels.each_ref().map(|channel| channel.range.offset_mv),
            };
            scope.release();
            self.start = Some(start);
        } else if start != self.last_start {
            self.last_start = start;
            self.start = Some(start);
        }
    }

    pub fn event(
        &mut self,
        event: Event,
        ui: &mut Ui,
        scope: &mut Scope,
        ac: &mut [bool; CHANNELS],
        time: u32,
    ) -> Option<Screen> {
        match event {
            Event::Click => ui.menu.set_open(!ui.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if ui.menu.is_open() => ui.menu.turn(steps),
            Event::Turn(steps) => {
                ui.changed = time;
                self.change(steps, ITEMS[ui.menu.selected as usize].0, scope, ac);
            }
        }
        None
    }

    fn change(&mut self, steps: i32, item: Item, scope: &mut Scope, ac: &mut [bool; CHANNELS]) {
        let ch = self.channel as usize;
        let range = &mut scope.channels[ch].range;
        let last_channel = CHANNELS as u8 - 1;
        let wide = |value: u8, last: u8| step_wide(value as i16, steps, 0..=last as i16) as u8;
        match item {
            Item::Run if steps > 0 => scope.run(),
            Item::Run => scope.stop(),
            Item::Channel => {
                self.channel = step(self.channel, steps, last_channel);
                if self.show == 0 {
                    scope.source = self.channel;
                }
            }
            Item::Time => {
                scope.time = match scope.time {
                    TimeBase::Preset(i) => TimeBase::Preset(wide(i, TIME_STEPS.len() as u8 - 1)),
                    TimeBase::Fine(n) => {
                        TimeBase::Fine(step_wide(n as i16, steps, 0..=1999) as u16)
                    }
                }
            }
            Item::Scroll => {
                let limit = (scope.width as i16 - SCREEN) / 2;
                self.scroll = step_wide(self.scroll, steps, -limit..=limit);
            }
            Item::Range => range.gain = wide(range.gain, GAINS.len() as u8 - 1),
            Item::Offset => range.offset_mv = step_mv(range.offset_mv, steps),
            Item::Coupling => ac[ch] = step(ac[ch] as u8, steps, 1) == 1,
            Item::Show => self.show = step(self.show, steps, PAIRS.len() as u8),
            Item::Mode => set_mode(scope, MODES[wide(scope.mode as u8, 2) as usize]),
            Item::Edge => scope.edge = EDGES[wide(scope.edge as u8, 2) as usize],
            Item::Level => scope.level_mv = step_mv(scope.level_mv, steps),
            Item::Source => scope.source = wide(scope.source, last_channel),
            Item::Pretrigger => {
                scope.pretrigger = step_wide(scope.pretrigger, steps, 0..=scope.width as i16);
            }
            Item::Grid => self.grid = step(self.grid, steps, GRIDS.len() as u8 - 1),
            Item::Measure => {
                self.measure = step(self.measure, steps, MEASUREMENTS.len() as u8 - 1);
            }
        }
    }

    /// How the captured screens were made.
    pub fn picture(&self) -> Picture {
        self.picture
    }

    /// A setting for the computer. The width is the one of the scope, like the others.
    pub fn setting(&self, setting: Setting, scope: &Scope, ac: &[bool; CHANNELS]) -> i16 {
        let range = |ch: u8| scope.channels[ch as usize].range;
        match setting {
            Setting::Run => scope.running as i16,
            Setting::Time => scope.time.span() as i16 + 1,
            Setting::Width => scope.width as i16,
            Setting::Channel => self.channel as i16,
            Setting::Show => self.show as i16,
            Setting::Mode => scope.mode as i16,
            Setting::Edge => scope.edge as i16,
            Setting::Level => scope.level_mv,
            Setting::Source => scope.source as i16,
            Setting::Position => scope.pretrigger,
            Setting::Scroll => self.scroll,
            Setting::Grid => self.grid as i16,
            Setting::Measure => self.measure as i16,
            Setting::Range(ch) => range(ch).gain as i16,
            Setting::Offset(ch) => range(ch).offset_mv,
            Setting::Coupling(ch) => ac[ch as usize] as i16,
            // Of the other screens.
            _ => 0,
        }
    }

    /// Does what turning the knob until `value` would do. Takes the nearest value that the menu can
    /// reach, and for the time the next longer one. The width is not for here, see
    /// [`crate::settings::Settings::set_width`].
    pub fn set(
        &mut self,
        setting: Setting,
        value: i16,
        scope: &mut Scope,
        ac: &mut [bool; CHANNELS],
    ) {
        let up_to = |last: usize| value.clamp(0, last as i16) as u8;
        let mv = value.clamp(-(LIMIT_MV as i16), LIMIT_MV as i16);
        match setting {
            Setting::Run if (value != 0) == scope.running => {}
            Setting::Run if value != 0 => scope.run(),
            Setting::Run => scope.stop(),
            Setting::Time => set_span(scope, value.clamp(1, 2000) - 1),
            Setting::Width => {}
            Setting::Channel => {
                self.channel = up_to(CHANNELS - 1);
                if self.show == 0 {
                    scope.source = self.channel;
                }
            }
            Setting::Show => self.show = up_to(PAIRS.len()),
            Setting::Mode => set_mode(scope, MODES[up_to(MODES.len() - 1) as usize]),
            Setting::Edge => scope.edge = EDGES[up_to(EDGES.len() - 1) as usize],
            Setting::Level => scope.level_mv = mv,
            Setting::Source => scope.source = up_to(CHANNELS - 1),
            Setting::Position => scope.pretrigger = value.clamp(0, scope.width as i16),
            Setting::Scroll => {
                self.scroll = value;
                self.follow_width(scope);
            }
            Setting::Grid => self.grid = up_to(GRIDS.len() - 1),
            Setting::Measure => self.measure = up_to(MEASUREMENTS.len() - 1),
            Setting::Range(ch) => {
                scope.channels[ch as usize].range.gain = up_to(GAINS.len() - 1);
            }
            Setting::Offset(ch) => scope.channels[ch as usize].range.offset_mv = mv,
            Setting::Coupling(ch) => ac[ch as usize] = value != 0,
            _ => {}
        }
    }

    /// Keeps the shown part within the width.
    pub fn follow_width(&mut self, scope: &Scope) {
        let limit = (scope.width as i16 - SCREEN) / 2;
        self.scroll = self.scroll.clamp(-limit, limit);
    }

    /// PWM compare values for the two LED pins: 0 is always low, 255 is high.
    pub fn leds(scope: &Scope) -> (u8, u8) {
        match scope.trigger() {
            _ if !scope.running => (255, 0),
            Trigger::Held => (255, 0),
            Trigger::Fired => (0, 255),
            Trigger::Idle | Trigger::Armed => (255, 255),
        }
    }

    /// Draws the whole screen. `c` must be empty.
    pub fn draw(
        &self,
        c: &mut Canvas,
        ui: &mut Ui,
        scope: &Scope,
        ac: &[bool; CHANNELS],
        time: u32,
    ) {
        let chosen = [self.channel];
        let (channels, lanes): (&[u8], &[Lane]) = match self.show {
            0 => (&chosen, &SINGLE),
            n => (&PAIRS[n as usize - 1].1, &DOUBLE),
        };
        if let Some(start) = self.start {
            for (&ch, &lane) in channels.iter().zip(lanes) {
                if scope.running {
                    self.live_trace(c, ch as usize, lane, start);
                } else {
                    self.frozen_trace(c, scope, ch as usize, lane, start);
                }
            }
        }
        draw_grid(c, self.grid, lanes.len() == 1);
        let (selected, _, name) = ITEMS[ui.menu.selected as usize];
        if let Some(i) = channels.iter().position(|&ch| ch == scope.source) {
            self.trigger_marks(c, selected, scope, lanes[i]);
        }

        let mut text = Label::default();
        let value = self.value(selected, scope, ac);
        let pinned = selected == Item::Measure;
        if !pinned {
            text = label!("{name}: ");
        }
        text.push(value.as_bytes());
        let style = PopupStyle { at_top: false, pinned };
        ui.popup.draw(c, ui.menu.is_open(), style, ui.changed, time, text.as_bytes());
        ui.menu.draw(c, |c, x, y, i| {
            let (item, above, name) = ITEMS[i as usize];
            draw_item(c, x, y, above, name, self.value(item, scope, ac).as_bytes());
        });
    }

    fn live_trace(&self, c: &mut Canvas, ch: usize, lane: Lane, start: i16) {
        let mut pen = Pen::new(lane);
        for x in 0..SCREEN {
            let i = (start + x) as i32;
            pen.column(c, x, self.min(ch, i) as i32, self.max(ch, i) as i32);
        }
    }

    /// A stopped screen can still be stretched in time and rescaled.
    fn frozen_trace(&self, c: &mut Canvas, scope: &Scope, ch: usize, lane: Lane, start: i16) {
        let samples = |span: u16| (span as i32 + 1) as f32;
        let zoom = samples(scope.time.span()) / samples(scope.captured_span());
        let every = zoom as i32;
        let (range, captured) = (scope.channels[ch].range, scope.channels[ch].captured_range);
        let gain = GAINS[range.gain as usize] / GAINS[captured.gain as usize];
        let shift = range.offset_mv.wrapping_sub(captured.offset_mv) as f32;
        let offset = fma(gain, shift, range.offset_mv as f32 * (1.0 - gain)) as i32 as i16 as f32;
        let from_middle = (self.scroll as i32 + (scope.width as i32 - SCREEN as i32) / 2) as f32;
        let mut pen = Pen::new(lane);
        for x in 0..SCREEN {
            let from_trigger = (x as i32 - scope.pretrigger as i32) as f32;
            let at = fma(from_trigger, zoom, scope.captured_pretrigger() as f32);
            // The original reads the start as unsigned: a negative one is far past the last column.
            let at = start as u32 as f32 + fma(-from_middle, 1.0 - zoom, at);
            let i = at as i32;
            if !(0..scope.width as i32).contains(&i) {
                continue;
            }
            let part = at - i as f32;
            let (mut min, mut max) = (self.min(ch, i) as i32, self.max(ch, i) as i32);
            if zoom <= 1.0 {
                let between = |a: i32, b: i16| {
                    let v = fma(a as f32, 1.0 - part, b as f32 * part) as i32 as f32;
                    fma(gain, v, offset) as i32
                };
                min = between(min, self.min(ch, i + 1));
                max = between(max, self.max(ch, i + 1));
            } else {
                // Like the original, this ignores changes of range and offset.
                for i in i + 1..i + every {
                    min = min.min(self.min(ch, i) as i32);
                    max = max.max(self.max(ch, i) as i32);
                }
            }
            pen.column(c, x, min, max);
        }
    }

    // Past the last column the original reads on into what follows in memory, mostly the next
    // channel. That shows on a stopped screen that is zoomed out, so it is kept. The same goes for
    // columns before the first, on a running screen that was scrolled left before its width was
    // made smaller. Outside the channels it finds other variables, such as the time of the last
    // knob turn, and draws random spikes: this reads zeros.
    fn min(&self, ch: usize, i: i32) -> i16 {
        let i = (ch * 2 * MAX_WIDTH) as i32 + i;
        let columns = self.columns.as_flattened();
        usize::try_from(i).ok().and_then(|i| columns.get(i)).copied().unwrap_or(0)
    }

    fn max(&self, ch: usize, i: i32) -> i16 {
        self.min(ch, MAX_WIDTH as i32 + i)
    }

    fn trigger_marks(&self, c: &mut Canvas, selected: Item, scope: &Scope, lane: Lane) {
        let range = scope.channels[scope.source as usize].range;
        let level = fma(scope.level_mv as f32, GAINS[range.gain as usize], range.offset_mv as f32);
        let y = (lane.middle as f32 - level * lane.half as f32 / FULL_SCALE_MV as f32) as i32;
        let row = y as i16;
        if selected == Item::Level {
            c.dashed(0, row, SCREEN, row, 1, 2);
        }
        match y {
            ..0 => c.image(0, 0, &ARROW, 0, true, Rotation::Quarter),
            0..64 => c.image(0, row - 2, &ARROW, 1, true, Rotation::Half),
            _ => c.image(0, 61, &ARROW, 0, true, Rotation::ThreeQuarter),
        }

        let x = scope.pretrigger + SCREEN / 2 - (scope.width / 2) as i16 - self.scroll;
        match x {
            ..0 => c.image(0, 0, &ARROW, 0, true, Rotation::None),
            0..SCREEN => {
                if selected == Item::Pretrigger {
                    c.dashed(x, 0, x, 64, 1, 2);
                }
                c.image(x - 2, 0, &ARROW, 1, true, Rotation::ThreeQuarter);
            }
            _ => c.image(125, 0, &ARROW, 0, true, Rotation::Half),
        }
    }

    fn value(&self, item: Item, scope: &Scope, ac: &[bool; CHANNELS]) -> Label {
        let ch = self.channel as usize;
        let volts = |mv: i16| label!("{:.2} V", mv as f32 / 1000.0);
        let samples = scope.time.span() as i32 + 1;
        let ms_per_sample = 1000.0 / SAMPLE_RATE as f32;
        match item {
            Item::Run => label!("{}", if scope.running { "Running" } else { "Stopped" }),
            Item::Channel => label!("{}", ch + 1),
            Item::Time => label!("{samples} ms"),
            Item::Scroll if scope.width == SCREEN as u16 => label!("-"),
            Item::Scroll => {
                label!("{:.2}\nms", ms_per_sample * self.scroll as f32 * samples as f32)
            }
            Item::Range => range_text(scope.channels[ch].range.gain),
            Item::Offset => volts(scope.channels[ch].range.offset_mv),
            Item::Coupling => label!("{}", if ac[ch] { "AC" } else { "DC" }),
            Item::Show if self.show == 0 => label!("Single"),
            Item::Show => label!("{}", PAIRS[self.show as usize - 1].0),
            Item::Mode => label!("{:?}", scope.mode),
            Item::Edge => label!("{:?}", scope.edge),
            Item::Level => volts(scope.level_mv),
            Item::Source => label!("{}", scope.source + 1),
            Item::Pretrigger => {
                let columns = (scope.pretrigger as i32 - scope.width as i32 / 2) as f32;
                label!("{:.2}\nms", samples as f32 * (columns * ms_per_sample))
            }
            Item::Grid => label!("{}", GRIDS[self.grid as usize]),
            Item::Measure => {
                let s = &self.stats[ch];
                let mv = [s.range.min, s.range.max, s.mean, s.peak_to_peak, s.rms]
                    [self.measure as usize];
                let name = MEASUREMENTS[self.measure as usize];
                label!("{name}\n{:5.2} V", mv as f32 / 1000.0)
            }
        }
    }

    /// Settings in the layout of the original's state file. Its unused bytes are 0.
    pub fn save(&self, scope: &Scope, ac: &[bool; CHANNELS]) -> [u8; SAVED] {
        let mut out = [0; SAVED];
        for (ch, channel) in scope.channels.iter().enumerate() {
            let [low, high] = channel.range.offset_mv.to_le_bytes();
            let saved = [channel.range.gain, 0, low, high, ac[ch] as u8];
            out[6 * ch..][..5].copy_from_slice(&saved);
        }
        out[20..24].copy_from_slice(&(scope.time.span() as u32).to_le_bytes());
        out[24..26].copy_from_slice(&self.scroll.to_le_bytes());
        out[26..28].copy_from_slice(&[self.channel, self.show]);
        out[28..30].copy_from_slice(&scope.level_mv.to_le_bytes());
        out[30..32].copy_from_slice(&scope.pretrigger.to_le_bytes());
        out[32..].copy_from_slice(&[scope.mode as u8, scope.edge as u8, scope.source, self.grid]);
        out
    }

    /// Takes over saved settings. Values that no menu can reach are limited. As in the original,
    /// the scroll and trigger positions of a wider screen than the present one stay as they are,
    /// and a stopped or waiting scope stays so.
    pub fn restore(&mut self, saved: &[u8; SAVED], scope: &mut Scope, ac: &mut [bool; CHANNELS]) {
        const SCROLL: i16 = (MAX_WIDTH as i16 - SCREEN) / 2;
        let value = |i: usize| i16::from_le_bytes([saved[i], saved[i + 1]]);
        for (ch, channel) in scope.channels.iter_mut().enumerate() {
            let gain = saved[6 * ch].min(GAINS.len() as u8 - 1);
            channel.range = Range { offset_mv: value(6 * ch + 2), gain };
            ac[ch] = saved[6 * ch + 4] != 0;
        }
        set_span(scope, value(20));
        self.scroll = value(24).clamp(-SCROLL, SCROLL);
        self.channel = saved[26].min(CHANNELS as u8 - 1);
        self.show = saved[27].min(PAIRS.len() as u8);
        scope.level_mv = value(28);
        scope.pretrigger = value(30).clamp(-(MAX_WIDTH as i16), MAX_WIDTH as i16);
        scope.mode = MODES[saved[32].min(2) as usize];
        scope.edge = EDGES[saved[33].min(2) as usize];
        scope.source = saved[34].min(CHANNELS as u8 - 1);
        self.grid = saved[35].min(GRIDS.len() as u8 - 1);
    }

    /// The captured screens.
    pub fn columns(&self) -> &Columns {
        &self.columns
    }
}

/// Part `i`, below [`PARTS`], of captured screens as little-endian values.
pub fn part(columns: &Columns, i: usize) -> [u8; PART] {
    let values = &columns.as_flattened()[i * PART / 2..][..PART / 2];
    let mut out = [0; PART];
    for (bytes, value) in out.as_chunks_mut().0.iter_mut().zip(values) {
        *bytes = value.to_le_bytes();
    }
    out
}

impl Default for ScopeView {
    fn default() -> Self {
        Self::new()
    }
}

/// Joins the columns of a trace, so that steep signals have no gaps.
struct Pen {
    lane: Lane,
    last: (i16, i16),
}

impl Pen {
    fn new(lane: Lane) -> Self {
        Self { lane, last: (0, 0) }
    }

    fn column(&mut self, c: &mut Canvas, x: i16, min: i32, max: i32) {
        let (mut low, mut high) = (self.lane.rows(min), self.lane.rows(max));
        if x > 1 {
            low = low.min(self.last.1 as i32);
            high = high.max(self.last.0 as i32);
        }
        self.last = (low as i16, high as i16);
        c.line(x, self.lane.middle - self.last.0, x, self.lane.middle - self.last.1, true);
    }
}

fn set_mode(scope: &mut Scope, mode: Mode) {
    let old = core::mem::replace(&mut scope.mode, mode);
    scope.unhold();
    if mode != old && mode != Mode::Single && !scope.running {
        scope.run();
    }
}

/// The first step that is long enough. Longer than all of them changes nothing.
fn set_span(scope: &mut Scope, span: i16) {
    scope.time = match scope.time {
        TimeBase::Fine(_) => TimeBase::Fine(span.clamp(0, 1999) as u16),
        TimeBase::Preset(old) => {
            let step = TIME_STEPS.iter().position(|&long| span as u16 <= long);
            TimeBase::Preset(step.map_or(old, |i| i as u8))
        }
    };
}

fn step_mv(value: i16, steps: i32) -> i16 {
    (value as i32 + steps.wrapping_mul(STEP_MV) as i16 as i32).clamp(-LIMIT_MV, LIMIT_MV) as i16
}

/// Volts per grid line.
pub(crate) fn range_text(gain: u8) -> Label {
    let volts = 5.0 / GAINS[gain as usize];
    if volts < 1.0 { label!("{:.0} mV", volts * 1000.0) } else { label!("{volts:.0} V") }
}

fn draw_grid(c: &mut Canvas, grid: u8, single: bool) {
    let column = |c: &mut Canvas, x| c.vertical_dashes(x, 0, 64, 2, 2);
    let row = |c: &mut Canvas, y| c.horizontal_dashes(0, y, 128, 2, 2);
    match grid {
        0 => return,
        1 => column(c, 64),
        2 => {
            column(c, 64);
            for x in [16, 112] {
                c.vertical_dashes(x, 0, 64, 1, 3);
            }
        }
        _ => {
            for x in [16, 64, 112] {
                column(c, x);
            }
            for x in [40, 88] {
                c.vertical_dashes(x, 0, 64, 1, 3);
            }
        }
    }
    if single {
        row(c, 32);
    }
    match (grid, single) {
        (1, true) => {}
        (2, true) => {
            for y in [16, 48] {
                c.horizontal_dashes(0, y, 128, 1, 3);
            }
        }
        _ => {
            for y in [16, 48] {
                row(c, y);
            }
        }
    }
}

/// One setting in the side menu: its name on one or two lines and its value.
pub(crate) fn draw_item(c: &mut Canvas, x: i16, y: i16, above: &str, name: &str, value: &[u8]) {
    let mut line = |y, text: &[u8], font| c.text(x, y, text, font, true, Align::Center);
    if above.is_empty() {
        line(y + 11, name.as_bytes(), &TITLE);
    } else {
        line(y + 6, above.as_bytes(), &TITLE);
        line(y + 16, name.as_bytes(), &TITLE);
    }
    for (i, part) in value.splitn(2, |&b| b == b'\n').enumerate() {
        line(y + 32 + 12 * i as i16, part, &SMALL);
    }
}
