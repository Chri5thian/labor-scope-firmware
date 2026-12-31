//! The screen saver: turning electronic parts that fly across the screen.

use crate::{
    assets::PARTS,
    canvas::{Canvas, HEIGHT, Rotation, WIDTH},
    fma, sqrt,
    trig::{cos, radians, sin},
};

const FRAMES: f32 = 90.0;
/// Pixels per picture, and pictures of a part per picture of the screen.
const SPEED: f32 = 0.5;

/// The middle of the part goes from one side of a circle around the screen to the other.
#[derive(Clone, Debug)]
pub struct ScreenSaver {
    /// From the middle of the screen.
    pub x: f32,
    pub y: f32,
    radius: f32,
    cos: f32,
    sin: f32,
    /// Index in [`PARTS`].
    part: u8,
    frame: f32,
    random: Random,
}

impl ScreenSaver {
    pub const fn new() -> Self {
        Self {
            // Outside the circle, so that the first picture starts a flight.
            x: 64.0,
            y: 0.0,
            radius: 0.0,
            cos: 1.0,
            sin: 1.0,
            part: 3,
            frame: 0.0,
            random: Random(1),
        }
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        let r = self.radius;
        if self.y > r || self.y < -r || self.x > r || self.x < -r {
            self.start();
        } else {
            self.y = fma(self.sin, SPEED, self.y);
            self.x = fma(self.cos, SPEED, self.x);
        }
        let part = &PARTS[self.part as usize];
        let place = |middle: usize, at: f32, size: usize| {
            ((middle / 2) as f32 + (at - (size / 2) as f32)) as i32 as i16
        };
        let x = place(WIDTH, self.x, part.width as usize);
        let y = place(HEIGHT, self.y, part.height as usize);
        c.image(x, y, part, self.frame as usize, true, Rotation::None);
        self.frame += SPEED;
        if self.frame >= FRAMES {
            self.frame = 0.0;
        }
    }

    fn start(&mut self) {
        let random = self.random.next();
        let turns = random as f32 / (1u32 << 31) as f32;
        let angle = radians(turns + turns);
        self.part = [3, 0, 2, 1][random as usize % PARTS.len()];
        let part = &PARTS[self.part as usize];
        let (w, h) = (part.width as i32, part.height as i32);
        self.radius = (WIDTH as f32 + sqrt((w * w + h * h) as f32)) * 0.5;
        (self.cos, self.sin) = (cos(angle), sin(angle));
        self.x = -(self.radius * self.cos);
        self.y = -(self.radius * self.sin);
    }
}

impl Default for ScreenSaver {
    fn default() -> Self {
        Self::new()
    }
}

/// `rand()` of the original's C library.
#[derive(Clone, Debug)]
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.0 >> 32) as u32 & i32::MAX as u32
    }
}
