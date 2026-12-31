//! Complete screens, as the original draws them.

use crate::{
    assets::{LOGO, SAVE_LOAD, TITLE},
    canvas::{Align, Canvas, Rect, Rotation},
};

const CENTER: i16 = 64;

/// Shown for 2.5 seconds after power-on.
pub fn welcome(c: &mut Canvas) {
    c.image((128 - LOGO.width as i16) / 2, 4, &LOGO, 0, true, Rotation::None);
    c.big_text(CENTER, 44, b"SCOPE", &TITLE, true, Align::Center, 2);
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

/// Filled when selected, otherwise an outline.
fn button(c: &mut Canvas, r: Rect, selected: bool) {
    if selected { c.fill_round_rect(r, 3, true) } else { c.round_rect(r, 3, true) }
}
