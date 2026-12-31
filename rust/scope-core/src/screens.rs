//! Complete screens, as the original draws them.

use crate::{
    CHANNELS,
    assets::{LOGO, SAVE_LOAD, SMALL, TITLE},
    canvas::{Align, Canvas, Rect, Rotation},
    input::Calibration,
    label,
    menu::{Event, Screen, step},
    overlay::Request,
};

const CENTER: i16 = 64;

/// Shown for 2.5 seconds after power-on.
pub fn welcome(c: &mut Canvas) {
    c.image((128 - LOGO.width as i16) / 2, 4, &LOGO, 0, true, Rotation::None);
    c.big_text(CENTER, 44, b"SCOPE", &TITLE, true, Align::Center, 2);
}

/// Where to go after [`welcome`] was drawn. `opened` is when the screen opened.
pub fn after_welcome(opened: u32, time: u32) -> Option<Screen> {
    (time.wrapping_sub(opened) > 2500).then_some(Screen::Menu)
}

/// First choice of the state menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateAction {
    Load,
    Save,
}

pub fn state_action(c: &mut Canvas, selected: StateAction) {
    c.text(CENTER, 0, b"State", &TITLE, true, Align::Center);
    let choices: [(_, _, &[u8]); 2] =
        [(StateAction::Load, 16, b"Load"), (StateAction::Save, 80, b"Save")];
    for (frame, (action, x, label)) in choices.into_iter().enumerate() {
        let on = action == selected;
        button(c, Rect::new(x, 16, 32, 32), on);
        c.image(x + 3, 19, &SAVE_LOAD, frame, !on, Rotation::None);
        c.text(x + 16, 52, label, &TITLE, true, Align::Center);
    }
}

/// Second step: one of the 8 memory slots, counted from 0.
pub fn state_slot(c: &mut Canvas, selected: u8) {
    c.text(CENTER, 0, b"Slot", &TITLE, true, Align::Center);
    for slot in 0..8 {
        let on = slot == selected;
        let (x, y) = (22 + 28 * (slot as i16 % 4), 17 + 28 * (slot as i16 / 4));
        button(c, Rect::new(x - 12, y - 5, 24, 24), on);
        c.big_text(x, y, &[b'1' + slot], &TITLE, !on, Align::Center, 2);
    }
}

/// The state menu: load or save, then the slot.
#[derive(Clone, Debug)]
pub struct StateView {
    pub action: StateAction,
    pub choosing_slot: bool,
    pub slot: u8,
}

impl StateView {
    pub const fn new() -> Self {
        Self { action: StateAction::Load, choosing_slot: false, slot: 0 }
    }

    /// When the screen opens. The slot is remembered.
    pub fn enter(&mut self) {
        *self = Self { slot: self.slot, ..Self::new() };
    }

    pub fn event(&mut self, event: Event) -> Option<Request> {
        match event {
            Event::LongPress => return Some(Request::Go(Screen::Menu)),
            Event::Click if !self.choosing_slot => self.choosing_slot = true,
            Event::Click => {
                return Some(match self.action {
                    StateAction::Load => Request::LoadState(self.slot),
                    StateAction::Save => Request::SaveState(self.slot),
                });
            }
            Event::Turn(steps) if !self.choosing_slot => {
                self.action = if steps > 0 { StateAction::Save } else { StateAction::Load };
            }
            Event::Turn(steps) => self.slot = step(self.slot, steps, 7),
        }
        None
    }

    pub fn draw(&self, c: &mut Canvas) {
        if self.choosing_slot { state_slot(c, self.slot) } else { state_action(c, self.action) }
    }
}

impl Default for StateView {
    fn default() -> Self {
        Self::new()
    }
}

/// Raw and calibrated readings of all inputs. No knob action leaves this screen.
pub fn factory(
    c: &mut Canvas,
    raw: [u16; CHANNELS],
    mean: [f32; CHANNELS],
    calibration: &[Calibration; CHANNELS],
) {
    c.big_text(CENTER, 0, b"FACTORY", &TITLE, true, Align::Center, 2);
    let mut line = |y, [a, b, d]: [i16; CHANNELS]| {
        let text = label!("{a:5} {b:5} {d:5}");
        c.text(0, y, text.as_bytes(), &SMALL, true, Align::Left);
    };
    line(32, raw.map(|raw| raw as i16));
    line(48, core::array::from_fn(|i| calibration[i].apply_mean(mean[i])));
}

/// Filled when selected, otherwise an outline.
pub(crate) fn button(c: &mut Canvas, r: Rect, selected: bool) {
    if selected { c.fill_round_rect(r, 3, true) } else { c.round_rect(r, 3, true) }
}
