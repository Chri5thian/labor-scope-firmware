//! The X/Y (Lissajous) screen: one channel against another, and its settings.

use crate::{
    CHANNELS, GAINS, SAMPLE_RATE,
    canvas::Canvas,
    label,
    lissajous::{LENGTH, Lissajous},
    menu::{Event, Popup, PopupStyle, Screen, SideMenu, step},
    scope::Range,
    scope_view::{GRIDS, PAIRS, draw_item, range_text},
    text::Label,
};

/// Points per turn of the time setting. Also the fewest that are shown.
const POINTS: i32 = 500;
/// The longest time shows every point, and averages this many samples plus one per point.
const MAX_SPAN: i16 = 31;
/// While running, the drawing starts this many points late, so that new ones do not show.
const MARGIN: usize = 8;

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
    menu: SideMenu,
    popup: Popup,
    /// When the knob was last turned with the menu closed. The original shares this between
    /// the screens.
    pub changed: u32,
}

impl LissajousView {
    pub const fn new() -> Self {
        Self {
            channel: 0,
            axes: 0,
            lines: false,
            grid: 3,
            count: POINTS as u16,
            menu: SideMenu::new(ITEMS.len() as u8),
            popup: Popup::new(),
            changed: 0,
        }
    }

    /// When the screen opens.
    pub fn enter(&mut self) {
        self.menu = SideMenu::new(ITEMS.len() as u8);
        self.popup = Popup::new();
    }

    pub fn event(
        &mut self,
        event: Event,
        engine: &mut Lissajous,
        ac: &mut [bool; CHANNELS],
        time: u32,
    ) -> Option<Screen> {
        match event {
            Event::Click => self.menu.set_open(!self.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if self.menu.is_open() => self.menu.turn(steps),
            Event::Turn(steps) => {
                self.changed = time;
                self.change(steps, engine, ac);
            }
        }
        None
    }

    fn change(&mut self, steps: i32, engine: &mut Lissajous, ac: &mut [bool; CHANNELS]) {
        let ch = self.channel as usize;
        let range = &mut engine.ranges[ch];
        match ITEMS[self.menu.selected as usize].0 {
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
    pub fn draw(&mut self, c: &mut Canvas, engine: &Lissajous, ac: &[bool; CHANNELS], time: u32) {
        self.menu.update(time);
        self.popup.update(time);

        self.trace(c, engine);
        draw_grid(c, self.grid);

        let (item, _, name) = ITEMS[self.menu.selected as usize];
        let mut text = label!("{name}: ");
        text.push(self.value(item, engine, ac).as_bytes());
        let style = PopupStyle { at_top: false, pinned: false };
        self.popup.draw(c, self.menu.is_open(), style, self.changed, time, text.as_bytes());
        self.menu.draw(c, |c, x, y, i| {
            let (item, above, name) = ITEMS[i as usize];
            draw_item(c, x, y, above, name, self.value(item, engine, ac).as_bytes());
        });
    }

    fn trace(&self, c: &mut Canvas, engine: &Lissajous) {
        let [across, up] = PAIRS[self.axes as usize].1.map(|ch| &engine.points[ch as usize]);
        let pixels = |mv: i16| (mv as i32 * 48 / 10_000) as i16;
        let margin = if engine.running { MARGIN } else { 0 };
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
                label!("{} ms", (engine.span + 1) * self.count as u32 * 1000 / SAMPLE_RATE)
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
