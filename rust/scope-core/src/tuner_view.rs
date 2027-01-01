//! The tuner screen: nearest note, how far off it is, and the frequency.

pub use crate::tuner::{ln, note};
use crate::{
    CHANNELS,
    assets::{ARROW, MARKER, SMALL, TINY, TITLE},
    canvas::{Align, Canvas, Rect, Rotation},
    label,
    menu::{Event, PopupStyle, Screen, Ui, step},
    scope_view::draw_item,
    tuner::{NOTES, Reading, SHARPS, Tuner},
};

/// Every ten cents of the dial, seen from its middle: right, down, and how far the two small
/// dots beside it are raised.
const DIAL: [(i16, i16, i16, i16); 5] =
    [(12, 0, 0, 0), (24, 2, 0, 1), (36, 5, 1, 2), (48, 9, 1, 2), (60, 17, 3, 5)];

#[derive(Clone, Debug)]
pub struct TunerView {
    pub channel: u8,
}

impl TunerView {
    pub const fn new() -> Self {
        Self { channel: 0 }
    }

    /// When the screen opens.
    pub fn enter(ui: &mut Ui) {
        ui.enter(1);
    }

    pub fn event(&mut self, event: Event, ui: &mut Ui, time: u32) -> Option<Screen> {
        match event {
            Event::Click => ui.menu.set_open(!ui.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if ui.menu.is_open() => ui.menu.turn(steps),
            Event::Turn(steps) => {
                ui.changed = time;
                self.channel = step(self.channel, steps, CHANNELS as u8 - 1);
            }
        }
        None
    }

    fn frequency(&self, engine: &Tuner) -> f32 {
        engine.channels[self.channel as usize].frequency
    }

    /// PWM compare values for the two LED pins, 0 is always low and 255 is high. They go from
    /// (0, 255) for a perfect note to (255, 0) for one that is 50 cents off.
    pub fn leds(&self, engine: &Tuner) -> (u8, u8) {
        let cents = Reading::new(self.frequency(engine)).cents.unsigned_abs();
        let off = (cents.wrapping_mul(255) / 50) as u8;
        (off, !off)
    }

    /// Draws the whole screen. `c` must be empty.
    pub fn draw(&self, c: &mut Canvas, ui: &mut Ui, engine: &Tuner, time: u32) {
        let frequency = self.frequency(engine);
        let Reading { octave, semitone, cents } = Reading::new(frequency);
        draw_dial(c, cents);

        c.round_rect(Rect::new(42, 36, 44, 22), 2, false);
        for (x, y) in [(43, 37), (84, 37), (43, 56), (84, 56)] {
            c.set(x, y, false);
        }
        c.fill_round_rect(Rect::new(43, 37, 42, 20), 1, true);
        c.big_text(45, 40, &NOTES[semitone..=semitone], &TITLE, false, Align::Left, 2);
        let sharp: &[u8] = if SHARPS[semitone] { b"#" } else { b"-" };
        c.big_text(63, 40, sharp, &TITLE, false, Align::Center, 2);
        let number = label!("{}", octave.unsigned_abs());
        c.big_text(71, 40, number.as_bytes(), &TITLE, false, Align::Left, 2);
        if octave < 0 {
            c.line(59, 53, 68, 53, false);
            c.line(59, 54, 68, 54, false);
        }

        c.text(100, 42, b"Freq", &TINY, true, Align::Center);
        c.fill_round_rect(Rect::new(87, 48, 27, 9), 1, true);
        let hertz = frequency as i32;
        let number =
            if hertz < 10_000 { label!("{hertz:4}") } else { label!("{:3}k", hertz / 1000) };
        c.text(89, 49, number.as_bytes(), &SMALL, false, Align::Left);
        c.text(116, 49, b"Hz", &SMALL, true, Align::Left);

        c.text(29, 42, b"Cent", &TINY, true, Align::Center);
        c.fill_round_rect(Rect::new(19, 48, 22, 9), 1, true);
        c.text(38, 49, label!("{cents:+3}").as_bytes(), &SMALL, false, Align::Right);

        let channel = label!("{}", self.channel + 1);
        let style = PopupStyle { at_top: false, pinned: false };
        let text = label!("Ch: {}", self.channel + 1);
        ui.popup.draw(c, ui.menu.is_open(), style, ui.changed, time, text.as_bytes());
        ui.menu.draw(c, |c, x, y, _| draw_item(c, x, y, "", "Ch", channel.as_bytes()));
    }

    /// Settings in the layout of the original's state file.
    pub fn save(&self) -> [u8; 1] {
        [self.channel]
    }

    pub fn restore(&mut self, saved: [u8; 1]) {
        self.channel = saved[0].min(CHANNELS as u8 - 1);
    }
}

impl Default for TunerView {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_dial(c: &mut Canvas, cents: i32) {
    c.image(60, 1, &MARKER, (cents.unsigned_abs() <= 4) as usize, true, Rotation::None);
    for (x, y, inner, outer) in DIAL {
        c.rect(Rect::new(64 + x, 10 + y, 2, 2), true);
        c.rect(Rect::new(63 - x, 10 + y, 2, 2), true);
        for (x, y) in [(x - 4, y - inner), (x - 7, y - outer)] {
            c.set(64 + x, 10 + y, true);
            c.set(64 - x, 10 + y, true);
        }
    }
    let marks: [(i16, i16, &[u8]); 4] =
        [(38, 7, b"-20"), (14, 14, b"-40"), (86, 7, b"+20"), (110, 14, b"+40")];
    for (x, y, text) in marks {
        c.image(x, y, &ARROW, 1, true, Rotation::ThreeQuarter);
        c.text(x + 1, y - 6, text, &TINY, true, Align::Center);
    }

    // The needle ends on a straight line between two marks.
    let side = if cents < 0 { -1 } else { 1 };
    let cents = (cents as i8).unsigned_abs();
    let mark = |i: usize| match i.checked_sub(1).and_then(|i| DIAL.get(i)) {
        Some(&(x, y, ..)) => (64 + side * x, 13 + y),
        None => (64, 13),
    };
    let tens = cents as usize / 10;
    let (from, to) = (mark(tens), mark(tens + 1));
    let part = (cents % 10) as f32;
    let between =
        |from: i16, to: i16| (part * (to - from) as f32 / 10.0 + from as f32) as i32 as i16;
    c.line(between(from.0, to.0), between(from.1, to.1), 64, 47, true);
}
