//! The X/Y (Lissajous) screen: one channel against another, and its settings.

use scope_protocol::Setting;

use crate::{
    CHANNELS, GAINS,
    canvas::Canvas,
    label,
    lissajous::{self, LENGTH, Lissajous, MAX_SPAN, POINTS},
    menu::{Event, PopupStyle, Screen, Ui, step},
    scope::Range,
    scope_view::{GRIDS, PAIRS, draw_item, range_text},
    text::Label,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Run,
    Channel,
    Time,
    Range,
    Offset,
    Coupling,
    Axes,
    Draw,
    Grid,
}

/// Menu texts, on one or two lines. The popup shows the second line only.
const ITEMS: [(Item, &str, &str); 9] = [
    (Item::Run, "", "Run"),
    (Item::Channel, "", "Ch"),
    (Item::Time, "", "Time"),
    (Item::Range, "", "Range"),
    (Item::Offset, "", "Offset"),
    (Item::Coupling, "AC/DC", "Couple"),
    (Item::Axes, "", "XY"),
    (Item::Draw, "", "Draw"),
    (Item::Grid, "", "Grid"),
];

/// Size of the saved settings.
pub const SAVED: usize = 32;

#[derive(Clone, Debug)]
pub struct LissajousView {
    pub channel: u8,
    /// One of [`PAIRS`]: the channels for the horizontal and the vertical axis.
    pub axes: u8,
    /// Joins the points with lines.
    pub lines: bool,
    pub grid: u8,
    /// Points shown, [`POINTS`] to [`LENGTH`].
    pub count: u16,
    /// While running, the original starts and ends its drawing 8 points late, as new ones come in
    /// while it draws. Here they wait, and the last 8 would be the oldest that it has: a second spot,
    /// or a line to it. Only to compare with the recordings of the original.
    pub late: usize,
}

impl LissajousView {
    pub const fn new() -> Self {
        Self { channel: 0, axes: 0, lines: false, grid: 3, count: POINTS as u16, late: 0 }
    }

    /// When the screen opens.
    pub fn enter(ui: &mut Ui) {
        ui.enter(ITEMS.len() as u8);
    }

    pub fn event(
        &mut self,
        event: Event,
        ui: &mut Ui,
        engine: &mut Lissajous,
        ac: &mut [bool; CHANNELS],
        time: u32,
    ) -> Option<Screen> {
        match event {
            Event::Click => ui.menu.set_open(!ui.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if ui.menu.is_open() => ui.menu.turn(steps),
            Event::Turn(steps) => {
                ui.changed = time;
                self.change(steps, ITEMS[ui.menu.selected as usize].0, engine, ac);
            }
        }
        None
    }

    fn change(
        &mut self,
        steps: i32,
        item: Item,
        engine: &mut Lissajous,
        ac: &mut [bool; CHANNELS],
    ) {
        let ch = self.channel as usize;
        let range = &mut engine.ranges[ch];
        match item {
            Item::Run => engine.running = steps > 0,
            Item::Channel => self.channel = step(self.channel, steps, CHANNELS as u8 - 1),
            Item::Time => self.change_time(steps as i16, &mut engine.span),
            Item::Range => {
                let gain = (range.gain as i16).wrapping_add(steps as i16);
                range.gain = gain.clamp(0, GAINS.len() as i16 - 1) as u8;
            }
            Item::Offset => {
                range.offset_mv = range.offset_mv.saturating_add(steps.wrapping_mul(100) as i16);
            }
            Item::Coupling => ac[ch] = step(ac[ch] as u8, steps, 1) == 1,
            Item::Axes => self.axes = step(self.axes, steps, PAIRS.len() as u8 - 1),
            Item::Draw => self.lines = step(self.lines as u8, steps, 1) == 1,
            Item::Grid => self.grid = step(self.grid, steps, GRIDS.len() as u8 - 1),
        }
    }

    /// A setting for the computer, 0 if it is of another screen.
    pub fn setting(&self, setting: Setting, engine: &Lissajous) -> i16 {
        match setting {
            Setting::LissajousRun => engine.running as i16,
            Setting::LissajousTime => lissajous::time(self.count, engine.span) as i16,
            Setting::LissajousChannel => self.channel as i16,
            Setting::LissajousAxes => self.axes as i16,
            Setting::LissajousDraw => self.lines as i16,
            Setting::LissajousGrid => self.grid as i16,
            Setting::LissajousRange(ch) => engine.ranges[ch as usize].gain as i16,
            Setting::LissajousOffset(ch) => engine.ranges[ch as usize].offset_mv,
            _ => 0,
        }
    }

    /// Takes the nearest value that the menu can reach, and for the time the next longer one.
    pub fn set(&mut self, setting: Setting, value: i16, engine: &mut Lissajous) {
        let up_to = |last: usize| value.clamp(0, last as i16) as u8;
        match setting {
            Setting::LissajousRun => engine.running = value != 0,
            Setting::LissajousTime => {
                (self.count, engine.span) = lissajous::points_for(value);
            }
            Setting::LissajousChannel => self.channel = up_to(CHANNELS - 1),
            Setting::LissajousAxes => self.axes = up_to(PAIRS.len() - 1),
            Setting::LissajousDraw => self.lines = value != 0,
            Setting::LissajousGrid => self.grid = up_to(GRIDS.len() - 1),
            Setting::LissajousRange(ch) => {
                engine.ranges[ch as usize].gain = up_to(GAINS.len() - 1);
            }
            Setting::LissajousOffset(ch) => {
                engine.ranges[ch as usize].offset_mv = value.clamp(-20_000, 20_000);
            }
            _ => {}
        }
    }

    /// More time means more points first, and once all are in use more samples per point.
    fn change_time(&mut self, steps: i16, span: &mut u32) {
        let mut count = self.count as i32;
        if *span == 0 {
            count += steps as i32 * POINTS;
            *span = ((count - LENGTH as i32) / POINTS).clamp(0, MAX_SPAN as i32) as u32;
        } else {
            let moved = (*span as i16).wrapping_add(steps);
            *span = moved.clamp(0, MAX_SPAN) as u32;
            if moved < 0 {
                // Wraps for 90 steps back at once, as in the original.
                count = (count + moved as i32 * POINTS) as i16 as i32;
            }
        }
        self.count = count.clamp(POINTS, LENGTH as i32) as u16;
    }

    /// PWM compare values for the two LED pins: 0 is always low, 255 is high.
    pub fn leds(engine: &Lissajous) -> (u8, u8) {
        if engine.running { (0, 255) } else { (255, 0) }
    }

    /// Draws the whole screen. `c` must be empty.
    pub fn draw(
        &self,
        c: &mut Canvas,
        ui: &mut Ui,
        engine: &Lissajous,
        ac: &[bool; CHANNELS],
        time: u32,
    ) {
        self.trace(c, engine);
        draw_grid(c, self.grid);

        let (item, _, name) = ITEMS[ui.menu.selected as usize];
        let mut text = label!("{name}: ");
        text.push(self.value(item, engine, ac).as_bytes());
        let style = PopupStyle { at_top: false, pinned: false };
        ui.popup.draw(c, ui.menu.is_open(), style, ui.changed, time, text.as_bytes());
        ui.menu.draw(c, |c, x, y, i| {
            let (item, above, name) = ITEMS[i as usize];
            draw_item(c, x, y, above, name, self.value(item, engine, ac).as_bytes());
        });
    }

    fn trace(&self, c: &mut Canvas, engine: &Lissajous) {
        let [across, up] = PAIRS[self.axes as usize].1.map(|ch| &engine.points[ch as usize]);
        let pixels = |mv: i16| (mv as i32 * 48 / 10_000) as i16;
        let margin = if engine.running { self.late } else { 0 };
        let mut i = (LENGTH + engine.pos - self.count as usize + margin) % LENGTH;
        let mut last = None;
        for _ in 0..self.count {
            let (x, y) = (64 + pixels(across[i]), 32 - pixels(up[i]));
            if !self.lines {
                c.set(x, y, true);
            } else if let Some((x0, y0)) = last.replace((x, y))
                && (x0, y0) != (x, y)
            {
                c.line(x0, y0, x, y, true);
            }
            i = (i + 1) % LENGTH;
        }
    }

    fn value(&self, item: Item, engine: &Lissajous, ac: &[bool; CHANNELS]) -> Label {
        let ch = self.channel as usize;
        match item {
            Item::Run => label!("{}", if engine.running { "Running" } else { "Stopped" }),
            Item::Channel => label!("{}", ch + 1),
            Item::Time => {
                label!("{} ms", lissajous::time(self.count, engine.span))
            }
            Item::Range => range_text(engine.ranges[ch].gain),
            Item::Offset => label!("{:.2} V", engine.ranges[ch].offset_mv as f32 / 1000.0),
            Item::Coupling => label!("{}", if ac[ch] { "AC" } else { "DC" }),
            Item::Axes => label!("{}", PAIRS[self.axes as usize].0),
            Item::Draw => label!("{}", if self.lines { "Lines" } else { "Dots" }),
            Item::Grid => label!("{}", GRIDS[self.grid as usize]),
        }
    }

    /// Settings in the layout of the original's state file. Its unused bytes are 0.
    pub fn save(&self, engine: &Lissajous, ac: &[bool; CHANNELS]) -> [u8; SAVED] {
        let mut out = [0; SAVED];
        for (ch, range) in engine.ranges.iter().enumerate() {
            let [low, high] = range.offset_mv.to_le_bytes();
            out[6 * ch..][..5].copy_from_slice(&[range.gain, 0, low, high, ac[ch] as u8]);
        }
        out[20..24].copy_from_slice(&(self.count as u32).to_le_bytes());
        let rest = [engine.span as u8, self.channel, self.axes, self.lines as u8, self.grid];
        out[24..29].copy_from_slice(&rest);
        out
    }

    /// Takes over saved settings. Values that no menu can reach are limited.
    pub fn restore(
        &mut self,
        saved: &[u8; SAVED],
        engine: &mut Lissajous,
        ac: &mut [bool; CHANNELS],
    ) {
        for (ch, range) in engine.ranges.iter_mut().enumerate() {
            let s = &saved[6 * ch..];
            let gain = s[0].min(GAINS.len() as u8 - 1);
            *range = Range { offset_mv: i16::from_le_bytes([s[2], s[3]]), gain };
            ac[ch] = s[4] != 0;
        }
        let count = u32::from_le_bytes([saved[20], saved[21], saved[22], saved[23]]);
        self.count = count.clamp(POINTS as u32, LENGTH as u32) as u16;
        engine.span = saved[24].min(MAX_SPAN as u8) as u32;
        self.channel = saved[25].min(CHANNELS as u8 - 1);
        self.axes = saved[26].min(PAIRS.len() as u8 - 1);
        self.lines = saved[27] != 0;
        self.grid = saved[28].min(GRIDS.len() as u8 - 1);
    }
}

impl Default for LissajousView {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_grid(c: &mut Canvas, grid: u8) {
    let (dash, gap) = match grid {
        0 => return,
        3 => (2, 2),
        _ => (1, 3),
    };
    c.vertical_dashes(64, 0, 64, 2, 2);
    c.horizontal_dashes(0, 32, 128, 2, 2);
    if grid > 1 {
        for x in [16, 40, 88, 112] {
            c.vertical_dashes(x, 0, 64, dash, gap);
        }
        for y in [8, 56] {
            c.horizontal_dashes(0, y, 128, dash, gap);
        }
    }
}
