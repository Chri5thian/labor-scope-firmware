//! The main menu: the names of the screens on a turning wheel.

use crate::{
    assets::TITLE,
    canvas::{Align, Canvas},
    fma,
    glide::Glide,
    menu::{Event, Screen, step},
    trig::{cos, radians, sin},
};

const ENTRIES: [(Screen, &str); 7] = [
    (Screen::Scope, "Scope"),
    (Screen::Lissajous, "Lissajous"),
    (Screen::Spectrum, "Spectrum"),
    (Screen::Voltmeter, "Voltmeter"),
    (Screen::Tuner, "Tuner"),
    (Screen::State, "State"),
    (Screen::Settings, "Settings"),
];
/// Degrees between two names.
const STEP: i16 = 51;

#[derive(Clone, Debug)]
pub struct MainMenu {
    selected: u8,
    /// Where the wheel last turned to.
    shown: u8,
    angle: Glide<1, 300>,
    /// The last opened measuring screen. Saved states remember it.
    pub last: Screen,
}

impl MainMenu {
    pub const fn new() -> Self {
        Self { selected: 0, shown: 0, angle: Glide::new(), last: Screen::Scope }
    }

    /// When the screen opens.
    pub fn enter(&mut self) {
        self.angle.target = [self.selected as i16 * STEP];
        self.angle.now = self.angle.target;
    }

    /// Points at the screen that a saved state opens.
    pub fn open(&mut self, screen: Screen) {
        if let Some(i) = ENTRIES.iter().position(|entry| entry.0 == screen) {
            self.selected = i as u8;
            self.opened(screen);
        }
    }

    /// As [`Self::open`] for the computer. After a state that is loaded with the knob, the original can
    /// miss the first step of the knob in this menu.
    pub fn point_at(&mut self, screen: Screen) {
        self.open(screen);
        self.shown = self.selected;
    }

    fn opened(&mut self, screen: Screen) {
        if !matches!(screen, Screen::State | Screen::Settings) {
            self.last = screen;
        }
    }

    pub fn event(&mut self, event: Event) -> Option<Screen> {
        match event {
            Event::Turn(steps) => {
                self.selected = step(self.selected, steps, ENTRIES.len() as u8 - 1);
                if self.selected != self.shown {
                    self.shown = self.selected;
                    self.angle.target = [self.selected as i16 * STEP];
                    self.angle.start();
                }
                None
            }
            Event::Click => {
                let screen = ENTRIES[self.selected as usize].0;
                self.opened(screen);
                Some(screen)
            }
            Event::LongPress => None,
        }
    }

    /// Call this at the start of every frame, also when another screen is shown.
    pub fn update(&mut self, time: u32) {
        self.angle.update(time);
    }

    pub fn draw(&self, c: &mut Canvas) {
        for (i, (_, name)) in ENTRIES.iter().enumerate() {
            let degrees = (360 - self.angle.now[0] + STEP * i as i16) as f32;
            let angle = radians((degrees + degrees) / 360.0);
            let x = fma(-cos(angle), 136.0, 200.0) as i32 as i16;
            let y = (fma(sin(angle), 64.0, 28.0) - (TITLE.height / 2) as f32) as i32 as i16;
            c.big_text(x, y, name.as_bytes(), &TITLE, true, Align::Center, 2);
        }
    }
}

impl Default for MainMenu {
    fn default() -> Self {
        Self::new()
    }
}
