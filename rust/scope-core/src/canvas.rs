//! Drawing on the 128 x 64 one-bit screen. Everything outside the screen is ignored.

use crate::assets::{Font, Image};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
}

impl Rect {
    pub const fn new(x: i16, y: i16, w: i16, h: i16) -> Self {
        Self { x, y, w, h }
    }

    fn contains(&self, x: i16, y: i16) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// Clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarter,
}

/// Which point of the text `x` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
pub struct Canvas {
    /// Display format: rows of 128 bytes, each byte 8 pixels below each other, lowest bit on top.
    pub pixels: [u8; WIDTH * HEIGHT / 8],
    /// When set, only this part of the screen changes.
    pub clip: Option<Rect>,
}

impl Canvas {
    pub const fn new() -> Self {
        Self { pixels: [0; WIDTH * HEIGHT / 8], clip: None }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    fn byte(&mut self, x: i16, y: i16) -> Option<(&mut u8, u8)> {
        const SCREEN: Rect = Rect::new(0, 0, WIDTH as i16, HEIGHT as i16);
        if !SCREEN.contains(x, y) || self.clip.is_some_and(|clip| !clip.contains(x, y)) {
            return None;
        }
        Some((&mut self.pixels[y as usize / 8 * WIDTH + x as usize], 1 << (y % 8)))
    }

    pub fn set(&mut self, x: i16, y: i16, on: bool) {
        if let Some((byte, bit)) = self.byte(x, y) {
            if on { *byte |= bit } else { *byte &= !bit }
        }
    }

    pub fn line(&mut self, x0: i16, y0: i16, x1: i16, y1: i16, on: bool) {
        self.trace(x0, y0, x1, y1, |_| on);
    }

    /// Repeats `on` lit pixels in every `period`. The pixels in between are cleared.
    pub fn dashed(&mut self, x0: i16, y0: i16, x1: i16, y1: i16, on: u8, period: u8) {
        self.trace(x0, y0, x1, y1, |i| i % (period as i16) < on as i16);
    }

    /// Bresenham's line, always drawn towards higher coordinates.
    fn trace(&mut self, x0: i16, y0: i16, x1: i16, y1: i16, color: impl Fn(i16) -> bool) {
        let steep = (x1 - x0).abs() < (y1 - y0).abs();
        let (mut from, mut to) = ((x0, y0), (x1, y1));
        if steep {
            (from, to) = ((y0, x0), (y1, x1));
        }
        if from.0 > to.0 {
            (from, to) = (to, from);
        }
        let length = to.0 - from.0;
        let rise = (to.1 - from.1).abs();
        let step = if from.1 < to.1 { 1 } else { -1 };
        let mut error = length / 2;
        let mut b = from.1;
        for a in from.0..=to.0 {
            let (x, y) = if steep { (b, a) } else { (a, b) };
            self.set(x, y, color(a - from.0));
            error -= rise;
            if error < 0 {
                b += step;
                error += length;
            }
        }
    }

    /// Dashes of `dash` pixels with `gap` untouched pixels in between.
    pub fn horizontal_dashes(&mut self, x: i16, y: i16, length: i16, dash: u8, gap: u8) {
        for start in (x..x + length).step_by((dash + gap) as usize) {
            self.line(start, y, start + dash as i16 - 1, y, true);
        }
    }

    pub fn vertical_dashes(&mut self, x: i16, y: i16, length: i16, dash: u8, gap: u8) {
        for start in (y..y + length).step_by((dash + gap) as usize) {
            self.line(x, start, x, start + dash as i16 - 1, true);
        }
    }

    pub fn fill_rect(&mut self, r: Rect, on: bool) {
        for x in r.x..r.x + r.w {
            for y in r.y..r.y + r.h {
                self.set(x, y, on);
            }
        }
    }

    pub fn invert_rect(&mut self, r: Rect) {
        for x in r.x..r.x + r.w {
            for y in r.y..r.y + r.h {
                if let Some((byte, bit)) = self.byte(x, y) {
                    *byte ^= bit;
                }
            }
        }
    }

    pub fn rect(&mut self, r: Rect, on: bool) {
        self.round_rect(r, 0, on);
    }

    pub fn round_rect(&mut self, r: Rect, radius: i16, on: bool) {
        let (right, bottom) = (r.x + r.w - 1, r.y + r.h - 1);
        let (x0, x1) = (r.x + radius, right - radius);
        let (y0, y1) = (r.y + radius, bottom - radius);
        self.line(x0, r.y, x1, r.y, on);
        self.line(x0, bottom, x1, bottom, on);
        self.line(r.x, y0, r.x, y1, on);
        self.line(right, y0, right, y1, on);
        for (a, b) in arc(radius) {
            for (a, b) in [(a, b), (b, a)] {
                self.set(x0 - a, y0 - b, on);
                self.set(x1 + a, y0 - b, on);
                self.set(x0 - a, y1 + b, on);
                self.set(x1 + a, y1 + b, on);
            }
        }
    }

    pub fn fill_round_rect(&mut self, r: Rect, radius: i16, on: bool) {
        self.fill_rect(Rect::new(r.x + radius, r.y, r.w - 2 * radius, r.h), on);
        let (x0, x1) = (r.x + radius, r.x + r.w - 1 - radius);
        let (y0, y1) = (r.y + radius, r.y + r.h - 1 - radius);
        for (a, b) in arc(radius) {
            for (a, b) in [(a, b), (b, a)] {
                self.line(x0 - a, y0 - b, x0 - a, y1 + b, on);
                self.line(x1 + a, y0 - b, x1 + a, y1 + b, on);
            }
        }
    }

    pub fn circle(&mut self, x: i16, y: i16, radius: i16, on: bool) {
        for (a, b) in core::iter::once((0, radius)).chain(arc(radius)) {
            for (a, b) in [(a, b), (b, a)] {
                self.set(x - a, y - b, on);
                self.set(x + a, y - b, on);
                self.set(x - a, y + b, on);
                self.set(x + a, y + b, on);
            }
        }
    }

    /// Draws the lit pixels of a picture in the given colour and leaves the others alone.
    pub fn image(
        &mut self,
        x: i16,
        y: i16,
        image: &Image,
        frame: usize,
        on: bool,
        rotation: Rotation,
    ) {
        let (w, h) = (image.width as i16, image.height as i16);
        for (i, j) in lit(image.frame(frame), image.width, image.height) {
            let (dx, dy) = match rotation {
                Rotation::None => (i, j),
                Rotation::Quarter => (h - 1 - j, i),
                Rotation::Half => (w - 1 - i, h - 1 - j),
                Rotation::ThreeQuarter => (j, w - 1 - i),
            };
            self.set(x + dx, y + dy, on);
        }
    }

    /// Text with `\n` for a new line. Alignment uses the width of all lines together.
    pub fn text(&mut self, x: i16, y: i16, text: &[u8], font: &Font, on: bool, align: Align) {
        let Some(&first) = text.first() else { return };
        let left = align.left(x, font.width(text));
        let (mut x, mut y) = (left, y);
        let mut advance = font.advance(first);
        for (i, &c) in text.iter().enumerate() {
            if c == b'\n' {
                (x, y) = (left, y + font.line_height as i16);
                // As in the original, `advance` stays that of `\n` for the next character.
                continue;
            }
            self.glyph(x, y, c, font, on, 1);
            x += advance as i16;
            if let Some(&next) = text.get(i + 1) {
                advance = font.advance(next);
            }
        }
    }

    /// One line of text with every pixel drawn as a block of `scale` x `scale`.
    #[expect(clippy::too_many_arguments, reason = "same order as `text`, plus the scale")]
    pub fn big_text(
        &mut self,
        x: i16,
        y: i16,
        text: &[u8],
        font: &Font,
        on: bool,
        align: Align,
        scale: i16,
    ) {
        // The original halves the width before it scales it.
        let mut x = x + (align.left(0, font.width(text))) * scale;
        for &c in text {
            self.glyph(x, y, c, font, on, scale);
            x += font.advance(c) as i16 * scale;
        }
    }

    fn glyph(&mut self, x: i16, y: i16, c: u8, font: &Font, on: bool, scale: i16) {
        let (columns, width) = font.glyph(c);
        for (i, j) in lit(columns, width, font.height) {
            self.fill_rect(Rect::new(x + i * scale, y + j * scale, scale, scale), on);
        }
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Align {
    fn left(self, x: i16, width: i16) -> i16 {
        match self {
            Self::Left => x,
            Self::Center => x - width / 2,
            Self::Right => x - width,
        }
    }
}

/// Lit pixels of a picture in display format.
fn lit(data: &[u8], width: u8, height: u8) -> impl Iterator<Item = (i16, i16)> {
    let width = width as usize;
    data.iter().enumerate().flat_map(move |(at, byte)| {
        let (x, top) = ((at % width) as i16, (at / width * 8) as i16);
        (0..8)
            .filter(move |bit| byte >> bit & 1 != 0)
            .map(move |bit| (x, top + bit))
            .filter(move |&(_, y)| y < height as i16)
    })
}

/// One eighth of a circle (midpoint algorithm), without its first point `(0, radius)`.
fn arc(radius: i16) -> impl Iterator<Item = (i16, i16)> {
    let (mut a, mut b) = (0, radius);
    let mut error = 1 - radius;
    core::iter::from_fn(move || {
        if a >= b {
            return None;
        }
        a += 1;
        if error >= 0 {
            b -= 1;
            error -= 2 * b;
        }
        error += 2 * a + 1;
        Some((a, b))
    })
}
