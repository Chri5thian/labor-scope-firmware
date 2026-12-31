//! The tuner screen: nearest note, how far off it is, and the frequency.

use crate::{
    CHANNELS,
    assets::{ARROW, MARKER, SMALL, TINY, TITLE},
    canvas::{Align, Canvas, Rect, Rotation},
    fma, label,
    menu::{Event, Popup, PopupStyle, Screen, SideMenu, step},
    scope_view::draw_item,
    tuner::Tuner,
};

const NOTES: &[u8; 12] = b"CCDDEFFGGAAB";
const SHARPS: [bool; 12] =
    [false, true, false, true, false, false, true, false, true, false, true, false];

/// Every ten cents of the dial, seen from its middle: right, down, and how far the two small
/// dots beside it are raised.
const DIAL: [(i16, i16, i16, i16); 5] =
    [(12, 0, 0, 0), (24, 2, 0, 1), (36, 5, 1, 2), (48, 9, 1, 2), (60, 17, 3, 5)];

/// What the screen says about a frequency.
struct Reading {
    octave: i8,
    semitone: usize,
    /// -50 to 50.
    cents: i32,
}

impl Reading {
    fn new(frequency: f32) -> Self {
        // A half semitone up, so that a note is the middle of its range.
        let octaves = note(frequency) + 1.0 / 24.0;
        let whole = octaves as i32;
        let octave = whole.saturating_sub((whole as f32 > octaves) as i32) as i8;
        let semitones = (octaves - octave as f32) * 12.0;
        let part = semitones - semitones as i32 as f32;
        Self {
            octave,
            // Only an infinite frequency gets past the table. The original reads on there.
            semitone: (semitones as usize).min(NOTES.len() - 1),
            cents: fma(part, 100.0, -50.0) as i32,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TunerView {
    pub channel: u8,
    menu: SideMenu,
    popup: Popup,
    /// When the knob was last turned with the menu closed. The original shares this between
    /// the screens.
    pub changed: u32,
}

impl TunerView {
    pub const fn new() -> Self {
        Self { channel: 0, menu: SideMenu::new(1), popup: Popup::new(), changed: 0 }
    }

    /// When the screen opens.
    pub fn enter(&mut self) {
        self.menu = SideMenu::new(1);
        self.popup = Popup::new();
    }

    pub fn event(&mut self, event: Event, time: u32) -> Option<Screen> {
        match event {
            Event::Click => self.menu.set_open(!self.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if self.menu.is_open() => self.menu.turn(steps),
            Event::Turn(steps) => {
                self.changed = time;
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
    pub fn draw(&mut self, c: &mut Canvas, engine: &Tuner, time: u32) {
        self.menu.update(time);
        self.popup.update(time);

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
        self.popup.draw(c, self.menu.is_open(), style, self.changed, time, text.as_bytes());
        self.menu.draw(c, |c, x, y, _| draw_item(c, x, y, "", "Ch", channel.as_bytes()));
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

/// Octaves above C0, so 4.75 for the 440 Hz of A4. No signal gives 0.
pub fn note(frequency: f32) -> f32 {
    const LN_440: f32 = f32::from_bits(0x40c2_c6dc);
    if frequency > 0.0 { (ln(frequency) - LN_440) / core::f32::consts::LN_2 + 4.75 } else { 0.0 }
}

/// Natural logarithm of a positive number, with exactly the rounding errors of the original.
///
/// The number is `1.x * 2^k`. A table has factors `f` that bring `1.x` close to 1, and
/// `-ln(f)`. The rest is a series: `ln(1 + r) = r - r^2/2 + r^3/3 - r^4/4`.
pub fn ln(x: f32) -> f32 {
    /// Factor in 1/2^8, and the bits of minus its logarithm.
    const TABLE: [(u32, u32); 25] = [
        (0x155, 0xbe92_cb01),
        (0x148, 0xbe7d_c8c3),
        (0x13b, 0xbe54_5f68),
        (0x12f, 0xbe2c_99c7),
        (0x125, 0xbe0a_3c2c),
        (0x11a, 0xbdc6_1a2f),
        (0x111, 0xbd83_acc2),
        (0x108, 0xbcfc_14d8),
        (0x100, 0x0000_0000),
        (0x0f8, 0x3d02_0aec),
        (0x0f1, 0x3d77_518e),
        (0x0ea, 0x3db8_0698),
        (0x0e4, 0x3ded_393b),
        (0x0dd, 0x3e16_8b08),
        (0x0d8, 0x3e2d_fa03),
        (0x0d2, 0x3e4a_d2d7),
        (0x0cd, 0x3e63_7fde),
        (0x0c8, 0x3e7c_c8e3),
        (0x0c3, 0x3e8b_5ae6),
        (0x0bf, 0x3e95_f784),
        (0x0ba, 0x3ea3_8c6e),
        (0x0b6, 0x3eae_adef),
        (0x0b2, 0x3eba_0ec4),
        (0x0ae, 0x3ec5_b1cd),
        (0x0ab, 0x3ece_995f),
    ];
    /// `ln(2) * 2^31`
    const LN_2: i64 = 0x58b9_0bfc;

    let bits = x.to_bits();
    let exponent = (bits >> 23) as i32;
    if exponent == 0 {
        return f32::NEG_INFINITY;
    }
    if exponent >= 0xff {
        return if x == f32::INFINITY { x } else { f32::NAN };
    }
    // From 0.75 up to 1.5, in 1/2^24.
    let low = bits >> 22 & 1 == 0;
    let mantissa = (bits & 0x7f_ffff | 0x80_0000) << low as u32;
    let (factor, log) = TABLE[(mantissa as usize >> 16).wrapping_sub(0xbc) >> 3];
    // The product is close to 2^32. Without that bit it is the signed rest.
    let r = mantissa.wrapping_mul(factor) as i32 as f32 / (1u64 << 32) as f32;
    let r2 = r * r;
    let series = r - (r2 * 0.5 - (r * r2 * (1.0 / 3.0) - r2 * r2 * 0.25));
    let k = (exponent - 0x7e - low as i32) << 23;
    let power = ((k as i64 * LN_2 + (1 << 31)) >> 32) as i32 as f32 / (1 << 22) as f32;
    f32::from_bits(log) + series + power
}
