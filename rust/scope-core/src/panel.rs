//! Knob and button: from the levels of their pins to events.

use crate::menu::Event;

/// For each state the next one, by `a << 1 | b`. Bounces and turns that go back give no step,
/// only a full cycle does, when both pins are high again.
const STATES: [[u8; 4]; 7] = [
    [0, 2, 4, 0],
    [3, 0, 1, DOWN],
    [3, 2, 0, 0],
    [3, 2, 1, 0],
    [6, 0, 4, 0],
    [6, 5, 0, UP],
    [6, 5, 4, 0],
];
const DOWN: u8 = 0x10;
const UP: u8 = 0x20;

pub struct Panel {
    state: u8,
    count: i16,
    last_count: i16,
    /// The last levels, newest in bit 0. Both begin with 0, so a button that is held at the start
    /// only gives an event when it goes up.
    ups: u16,
    downs: u16,
    held: bool,
    may_be_long: bool,
    since: u32,
    went_down: bool,
    went_up: bool,
    click: bool,
    long_press: bool,
}

impl Panel {
    pub const fn new() -> Self {
        Self {
            state: 0,
            count: 0,
            last_count: 0,
            ups: 0,
            downs: 0,
            held: false,
            may_be_long: false,
            since: 0,
            went_down: false,
            went_up: false,
            click: false,
            long_press: false,
        }
    }

    /// Takes the levels of the knob. When both pins changed it must be called twice: some states
    /// need both calls for this.
    pub fn knob(&mut self, a: bool, b: bool) {
        self.state = STATES[(self.state & 0xf) as usize][(a as usize) << 1 | b as usize];
        match self.state & 0x30 {
            UP => self.count = self.count.wrapping_add(1),
            DOWN => self.count = self.count.wrapping_sub(1),
            _ => {}
        }
    }

    /// Takes the level of the button, every 2 ms. It counts when it is the same 12 times.
    pub fn button(&mut self, up: bool, time: u32) {
        const CHANGED: u16 = 1 << 12;
        self.ups = (self.ups << 1 | up as u16) & 0x1fff;
        self.downs = (self.downs << 1 | !up as u16) & 0x1fff;
        if self.ups == CHANGED {
            self.since = time;
            (self.held, self.may_be_long, self.went_down) = (true, true, true);
        }
        let held_for = time.wrapping_sub(self.since);
        if self.downs == CHANGED {
            self.went_up = true;
            self.click |= self.held && held_for < 400;
            (self.held, self.may_be_long) = (false, false);
        } else if self.may_be_long && held_for >= 1000 {
            self.long_press = true;
            self.may_be_long = false;
        }
    }

    /// What happened since the last call, in the order of the original. `None` is the button going
    /// down or up.
    pub fn events(&mut self) -> impl Iterator<Item = Option<Event>> + use<> {
        let steps = -(self.count.wrapping_sub(self.last_count) as i32);
        self.last_count = self.count;
        let take = core::mem::take;
        [
            (take(&mut self.went_down), None),
            (take(&mut self.went_up), None),
            (take(&mut self.click), Some(Event::Click)),
            (take(&mut self.long_press), Some(Event::LongPress)),
            (steps != 0, Some(Event::Turn(steps))),
        ]
        .into_iter()
        .filter_map(|(happened, event)| happened.then_some(event))
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}
