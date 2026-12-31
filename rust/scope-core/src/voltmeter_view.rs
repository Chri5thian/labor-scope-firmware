//! The voltmeter screen: mean or RMS of one channel, with the extremes since the last reset.
//! It does not touch the LED pins, which stay as the main menu left them: both low.

use crate::{
    CHANNELS,
    assets::{DIGITS, SMALL},
    canvas::{Align, Canvas, Rect},
    label,
    menu::{Event, Popup, PopupStyle, Screen, SideMenu, step},
    scope_view::draw_item,
    text::Label,
    voltmeter::Voltmeter,
};

const ITEMS: [&str; 3] = ["Ch", "AC/DC", "Reset"];

#[derive(Clone, Debug)]
pub struct VoltmeterView {
    pub channel: u8,
    /// Shows the RMS value instead of the mean.
    pub rms: bool,
    menu: SideMenu,
    popup: Popup,
    /// When the knob was last turned with the menu closed. The original shares this between
    /// the screens.
    pub changed: u32,
}

impl VoltmeterView {
    pub const fn new() -> Self {
        Self {
            channel: 0,
            rms: false,
            menu: SideMenu::new(ITEMS.len() as u8),
            popup: Popup::new(),
            changed: 0,
        }
    }

    /// When the screen opens. The extremes start again.
    pub fn enter(&mut self, engine: &mut Voltmeter) {
        self.menu = SideMenu::new(ITEMS.len() as u8);
        self.popup = Popup::new();
        engine.reset = true;
    }

    pub fn event(&mut self, event: Event, engine: &mut Voltmeter, time: u32) -> Option<Screen> {
        match event {
            Event::Click => self.menu.set_open(!self.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if self.menu.is_open() => self.menu.turn(steps),
            Event::Turn(steps) => {
                self.changed = time;
                match self.menu.selected {
                    0 => self.channel = step(self.channel, steps, CHANNELS as u8 - 1),
                    1 => self.rms = steps > 0,
                    _ => engine.reset = true,
                }
            }
        }
        None
    }

    /// Draws the whole screen. `c` must be empty.
    pub fn draw(&mut self, c: &mut Canvas, engine: &Voltmeter, time: u32) {
        self.menu.update(time);
        self.popup.update(time);

        let values = if self.rms { &engine.rms } else { &engine.mean };
        let held = values[self.channel as usize];
        let digits = label!("{:+05}", held.now as i32);
        c.text(64, 8, digits.as_bytes(), &DIGITS, true, Align::Center);
        // The decimal point between volts and millivolts.
        c.line(52, 33, 54, 33, true);
        c.line(53, 32, 53, 34, true);
        for (y, name, mv) in [(44, "Min", held.min), (54, "Max", held.max)] {
            let text = label!("{name}: {:+6.3} V", mv / 1000.0);
            c.text(4, y, text.as_bytes(), &SMALL, true, Align::Left);
        }
        c.round_rect(Rect::new(90, 43, 30, 20), 3, true);
        let kind: &[u8] = if self.rms { b"AC" } else { b"DC" };
        c.big_text(104, 46, kind, &SMALL, true, Align::Center, 2);

        let selected = self.menu.selected;
        let mut text = Label::default();
        if selected < 2 {
            text = label!("{}: ", ITEMS[selected as usize]);
        }
        text.push(self.value(selected).as_bytes());
        let style = PopupStyle { at_top: false, pinned: false };
        self.popup.draw(c, self.menu.is_open(), style, self.changed, time, text.as_bytes());
        self.menu.draw(c, |c, x, y, i| {
            draw_item(c, x, y, "", ITEMS[i as usize], self.value(i).as_bytes());
        });
    }

    fn value(&self, item: u8) -> Label {
        match item {
            0 => label!("{}", self.channel + 1),
            1 => label!("{}", if self.rms { "RMS" } else { "Mean" }),
            _ => label!("Reset"),
        }
    }

    /// Settings in the layout of the original's state file.
    pub fn save(&self) -> [u8; 2] {
        [self.channel, self.rms as u8]
    }

    pub fn restore(&mut self, saved: [u8; 2]) {
        self.channel = saved[0].min(CHANNELS as u8 - 1);
        self.rms = saved[1] != 0;
    }
}

impl Default for VoltmeterView {
    fn default() -> Self {
        Self::new()
    }
}
