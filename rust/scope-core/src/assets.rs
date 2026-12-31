//! Fonts and pictures. The data comes from the user's own firmware backup, see
//! `rust/extract_assets.py`. A byte holds 8 pixels below each other, lowest bit on top.

pub struct Image {
    pub width: u8,
    pub height: u8,
    data: &'static [u8],
}

impl Image {
    /// Pixels of one frame; past the end this is the last frame.
    pub fn frame(&self, index: usize) -> &'static [u8] {
        let size = self.width as usize * (self.height as usize).div_ceil(8);
        let start = index.min(self.data.len() / size - 1) * size;
        &self.data[start..start + size]
    }
}

macro_rules! asset {
    ($name:literal) => {
        include_bytes!(concat!("../assets/", $name, ".bin"))
    };
}

pub static LOGO: Image = Image { width: 120, height: 40, data: asset!("logo") };
/// Frame 0 is load, frame 1 is save.
pub static SAVE_LOAD: Image = Image { width: 26, height: 26, data: asset!("save_load") };
/// Frame 0 is hollow, frame 1 is filled.
pub static MARKER: Image = Image { width: 9, height: 10, data: asset!("marker") };
pub static ARROW: Image = Image { width: 3, height: 5, data: asset!("arrow") };
/// Turning parts of the screen saver, 90 frames each.
pub static PARTS: [Image; 4] = [
    Image { width: 33, height: 53, data: asset!("part_transistor") },
    Image { width: 21, height: 55, data: asset!("part_led") },
    Image { width: 29, height: 29, data: asset!("part_resistor") },
    Image { width: 61, height: 35, data: asset!("part_chip") },
];

enum Widths {
    Fixed { width: u8, advance: u8 },
    Each { widths: &'static [u8; 64], spacing: u8 },
}

pub struct Font {
    pub height: u8,
    pub line_height: u8,
    widths: Widths,
    data: &'static [u8],
    index: fn(u8) -> u8,
}

impl Font {
    /// Pixel columns of a character and its width. No columns if the font lacks it.
    pub fn glyph(&self, c: u8) -> (&'static [u8], u8) {
        let index = (self.index)(c) as usize;
        let pages = (self.height as usize).div_ceil(8);
        let (start, width) = match &self.widths {
            Widths::Fixed { width, .. } => (index * *width as usize, *width),
            Widths::Each { widths, .. } => {
                (widths[..index].iter().map(|w| *w as usize).sum(), widths[index])
            }
        };
        let size = width as usize * pages;
        (self.data.get(start * pages..start * pages + size).unwrap_or(&[]), width)
    }

    /// Distance from the start of a character to the start of the next one.
    pub fn advance(&self, c: u8) -> u8 {
        match &self.widths {
            Widths::Fixed { advance, .. } => *advance,
            Widths::Each { widths, spacing } => widths[(self.index)(c) as usize] + spacing,
        }
    }

    /// Width in pixels, without the space after the last character.
    pub fn width(&self, text: &[u8]) -> i16 {
        let gap = match &self.widths {
            Widths::Fixed { width, advance } => advance - width,
            Widths::Each { spacing, .. } => *spacing,
        };
        text.iter().map(|&c| self.advance(c) as i16).sum::<i16>() - gap as i16
    }
}

/// Capitals only; lower case letters show as capitals.
pub static TITLE: Font = Font {
    height: 7,
    line_height: 0,
    widths: Widths::Each { widths: asset!("font_title_widths"), spacing: 1 },
    data: asset!("font_title"),
    index: |c| match c {
        0x20..=0x5f => c - 0x20,
        b'a'..=b'z' => c - 0x40,
        _ => 0,
    },
};

pub static SMALL: Font = Font {
    height: 7,
    line_height: 8,
    widths: Widths::Fixed { width: 5, advance: 6 },
    data: asset!("font_small"),
    index: |c| c.wrapping_sub(0x20),
};

pub static TINY: Font = Font {
    height: 5,
    line_height: 6,
    widths: Widths::Fixed { width: 3, advance: 4 },
    data: asset!("font_tiny"),
    index: |c| match c {
        ..=0x1f => c + 0x45,
        0x20..=0x60 => c - 0x20,
        _ => c - 0x40,
    },
};

/// Digits and minus sign only.
pub static DIGITS: Font = Font {
    height: 27,
    line_height: 31,
    widths: Widths::Fixed { width: 15, advance: 22 },
    data: asset!("font_digits"),
    index: |c| match c {
        b'0'..=b'9' => c - b'0' + 1,
        b'-' => 11,
        _ => 0,
    },
};
