//! Parts that several screens share: the side menu that slides in from the right, and the
//! popup that shows a value while it is being changed. [`Ui`] has the only copy, as in the
//! original. Times are in milliseconds.

use core::ops::RangeInclusive;

use crate::{
    assets::SMALL,
    canvas::{Align, Canvas, HEIGHT, Rect, WIDTH},
};

/// A position that moves to its target in 300 ms, slower towards the end.
/// A move counts from the last [`Slide::update`], so from the last drawn frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slide {
    pub now: i16,
    target: i16,
    from: i16,
    started: u32,
    clock: u32,
    moving: bool,
}

impl Slide {
    const REST: Self = Self { now: 0, target: 0, from: 0, started: 0, clock: 0, moving: false };
    const DURATION: u32 = 300;

    pub fn go(&mut self, target: i16) {
        *self = Self { target, from: self.now, started: self.clock, moving: true, ..*self };
    }

    /// Jumps to 0. A running move goes on, now to 0 and still from where it started.
    fn reset(&mut self) {
        (self.now, self.target) = (0, 0);
    }

    fn update(&mut self, time: u32) {
        const ONE: u32 = 0x10000;
        self.clock = time;
        // When the clock runs over, after 49.7 days, a running move stops until the next one.
        if !self.moving || time < self.started {
            return;
        }
        let elapsed = time - self.started;
        if elapsed >= Self::DURATION {
            self.now = self.target;
            self.moving = false;
            return;
        }
        let left = (elapsed * ONE / Self::DURATION).wrapping_sub(ONE);
        let part = ONE - (left.wrapping_mul(left) >> 16);
        let way = self.target as i32 - self.from as i32;
        self.now = self.from.wrapping_add((part.wrapping_mul(way as u32) >> 16) as i16);
    }
}

/// The settings of a screen, one per 64 pixels, sliding in from the right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SideMenu {
    pub selected: u8,
    /// Item of the last scroll. Another screen starts at item 0 but leaves this, so turning
    /// back to it at once does not scroll.
    last: u8,
    count: u8,
    open: bool,
    width: Slide,
    scroll: Slide,
}

impl SideMenu {
    const WIDTH: i16 = 54;
    const ITEM: i16 = HEIGHT as i16;

    /// One item, until the first screen opens.
    const NEW: Self = Self {
        selected: 0,
        last: 0,
        count: 1,
        open: false,
        width: Slide::REST,
        scroll: Slide::REST,
    };

    fn enter(&mut self, count: u8) {
        (self.selected, self.count, self.open) = (0, count, false);
        self.width.reset();
        self.scroll.reset();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.width.go(if open { Self::WIDTH } else { 0 });
    }

    /// Turn of the knob while the menu is open.
    pub fn turn(&mut self, steps: i32) {
        self.selected = step_wide(self.selected as i16, steps, 0..=self.count as i16 - 1) as u8;
        if self.selected != self.last {
            self.last = self.selected;
            self.scroll.go(self.selected as i16 * Self::ITEM);
        }
    }

    /// `item` draws one setting, given its centre, its top and its index.
    pub fn draw(&self, c: &mut Canvas, mut item: impl FnMut(&mut Canvas, i16, i16, u8)) {
        let width = self.width.now;
        if width <= 0 {
            return;
        }
        let (left, bottom) = (WIDTH as i16 - width, HEIGHT as i16);
        c.fill_rect(Rect::new(left - 1, 0, width + 1, bottom), false);
        c.dashed(left, 0, left, bottom, 1, 2);
        c.dashed(left + 1, 1, left + 1, bottom, 1, 2);
        for i in 0..self.count {
            let top = i as i16 * Self::ITEM - self.scroll.now;
            if (-Self::ITEM..Self::ITEM).contains(&top) {
                item(c, left + Self::WIDTH / 2, top, i);
            }
        }
    }
}

/// Shows the value of the selected setting for a second after it was changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Popup {
    position: Slide,
}

/// Where a setting's popup appears, and whether it stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupStyle {
    pub at_top: bool,
    pub pinned: bool,
}

impl Popup {
    /// Moves a popup at the top to the bottom while something else is drawn at the top.
    pub fn make_room(&mut self, top_taken: bool, menu_open: bool) {
        let target = if top_taken { 68 } else { 20 };
        if self.position.target != target && !menu_open {
            self.position.go(target);
        }
    }

    /// `changed` is when the knob was last turned with the menu closed.
    /// Line breaks in `text` are shown as spaces.
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        menu_open: bool,
        style: PopupStyle,
        changed: u32,
        time: u32,
        text: &[u8],
    ) {
        let p = &mut self.position;
        let age = time.wrapping_sub(changed);
        if p.target == p.now && (menu_open || !(age <= 1000 || style.pinned)) {
            p.go(0);
        } else if !menu_open && p.now == 0 && (age < 1000 || style.pinned) {
            p.go(if style.at_top { 20 } else { -20 });
        }
        if p.now == 0 {
            return;
        }
        let top = p.now + if style.at_top { -20 } else { 68 };
        let mut line = [b' '; 32];
        let text = &text[..text.len().min(line.len())];
        line[..text.len()].copy_from_slice(text);
        line.iter_mut().filter(|c| **c == b'\n').for_each(|c| *c = b' ');
        let width = (text.len() as i16 + 2) * 6 - 1;
        let screen = WIDTH as i16;
        c.fill_rect(Rect::new((screen - width + 2) / 2, top + 1, width - 2, 14), false);
        c.round_rect(Rect::new((screen - width) / 2, top, width, 16), 2, true);
        c.text(screen / 2, top + 4, &line[..text.len()], &SMALL, true, Align::Center);
    }
}

/// The menu, the popup and the time of the last change, shared by all screens with a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ui {
    pub menu: SideMenu,
    pub popup: Popup,
    /// When the knob was last turned with the menu closed, on any screen with a menu.
    pub changed: u32,
}

impl Ui {
    pub const fn new() -> Self {
        Self { menu: SideMenu::NEW, popup: Popup { position: Slide::REST }, changed: 0 }
    }

    /// Call once at the start of every frame, on every screen, before opening another screen.
    pub fn update(&mut self, time: u32) {
        self.menu.width.update(time);
        self.menu.scroll.update(time);
        self.popup.position.update(time);
    }

    /// When a screen with a menu of `count` items opens.
    pub fn enter(&mut self, count: u8) {
        self.menu.enter(count);
        self.popup.position.reset();
    }
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

/// What the knob did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Clockwise is positive.
    Turn(i32),
    Click,
    LongPress,
}

/// The original's screens, with its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Welcome = 1,
    Scope = 2,
    Lissajous = 3,
    Spectrum = 4,
    Voltmeter = 5,
    Tuner = 6,
    State = 7,
    Settings = 8,
    Menu = 9,
    Calibration = 10,
    ScreenSaver = 11,
    Factory = 12,
}

/// Turns a setting of 0 to `last`, with the original's 8-bit arithmetic.
pub(crate) fn step(value: u8, steps: i32, last: u8) -> u8 {
    (value.wrapping_add(steps as u8) as i8).clamp(0, last as i8) as u8
}

/// The same for settings that the original keeps in 16 bits.
pub(crate) fn step_wide(value: i16, steps: i32, limits: RangeInclusive<i16>) -> i16 {
    value.wrapping_add(steps as i16).clamp(*limits.start(), *limits.end())
}
