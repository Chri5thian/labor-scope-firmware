//! What lies around the screens: which one is shown, the yes/no question and the message on
//! top of it, and the brightness of the display.
//!
//! Every frame: update the screens' animations, [`Overlay::update`], draw the current screen on
//! an empty canvas, [`Overlay::draw`], then [`Overlay::rest`].

use crate::{
    assets::{SMALL, TITLE},
    canvas::{Align, Canvas, Rect},
    menu::{Event, Screen},
    settings::Settings,
};

/// What a screen wants after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Go(Screen),
    Ask(Question),
    /// Keep the new calibration of this channel.
    SaveCalibration(u8),
    LoadState(u8),
    SaveState(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    FactoryReset,
    CancelCalibration,
}

/// Where an event goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Screen(Event),
    /// The user confirmed it: erase everything but the calibration, and restart.
    FactoryReset,
    /// It did its work already.
    Done,
}

/// A screen that opens or closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Enter(Screen),
    Leave(Screen),
}

#[derive(Clone, Copy, Debug)]
struct Message {
    text: &'static str,
    started: u32,
    duration: u32,
}

#[derive(Clone, Debug)]
pub struct Overlay {
    stack: [Screen; 8],
    /// Screens in the stack, and how many of them were opened.
    depth: usize,
    entered: usize,
    /// The screen that was asked for, and the one that is shown.
    wanted: Screen,
    current: Screen,
    /// The open question, and whether "Yes" is selected.
    question: Option<(Question, bool)>,
    message: Option<Message>,
    /// Time of the last event.
    active: u32,
    /// What the display has, `None` until the first frame.
    brightness: Option<u8>,
}

impl Overlay {
    pub const fn new() -> Self {
        Self {
            stack: [Screen::Welcome; 8],
            depth: 1,
            entered: 0,
            wanted: Screen::Welcome,
            current: Screen::Welcome,
            question: None,
            message: None,
            active: 0,
            brightness: None,
        }
    }

    pub fn current(&self) -> Screen {
        self.current
    }

    /// Replaces all screens by this one, from the next [`Overlay::update`] on.
    pub fn go(&mut self, screen: Screen) {
        if screen != self.wanted {
            self.wanted = screen;
            self.stack[0] = screen;
            self.depth = 1;
        }
    }

    /// Opens a screen on top of the current one.
    fn push(&mut self, screen: Screen) {
        if let Some(place) = self.stack.get_mut(self.depth) {
            *place = screen;
            self.depth += 1;
        }
    }

    /// Opens and closes screens. The original does not open the screen that `go` asked for
    /// while the screen saver was on, it only shows it; that is kept.
    pub fn update(&mut self, mut change: impl FnMut(Change)) {
        if self.entered < self.depth {
            self.current = self.stack[self.entered];
            self.wanted = self.current;
            self.entered += 1;
            change(Change::Enter(self.current));
        }
        if self.entered > self.depth {
            while self.entered > self.depth {
                self.entered -= 1;
                change(Change::Leave(self.stack[self.entered]));
            }
            self.current = self.stack[self.entered - 1];
            self.wanted = self.current;
        } else if self.depth == 1 && self.current != self.wanted {
            change(Change::Leave(self.current));
            self.current = self.wanted;
            change(Change::Enter(self.current));
        }
    }

    /// Opens a screen for the computer, also instead of a question. False if that has to wait, as
    /// another one must close first: call it again in the next frame.
    pub fn open(&mut self, screen: Screen, time: u32) -> bool {
        if self.current == Screen::Welcome {
            return false;
        }
        self.touch(time);
        if self.current == Screen::ScreenSaver {
            self.depth = (self.depth - 1).max(1);
            return false;
        }
        // The factory's computer needs that screen.
        if self.current != Screen::Factory {
            self.question = None;
            // Without the screen saver that would come in this frame.
            self.depth = self.depth.min(self.entered);
            self.go(screen);
        }
        true
    }

    /// As if someone touched the knob, so that the display is not dimmed.
    pub fn touch(&mut self, time: u32) {
        self.active = time;
    }

    pub fn ask(&mut self, question: Question) {
        self.question = Some((question, false));
    }

    pub fn show(&mut self, text: &'static str, duration: u32, time: u32) {
        self.message = Some(Message { text, started: time, duration });
    }

    /// `None` is the button going down or up, which only wakes the display.
    pub fn event(&mut self, event: Option<Event>, time: u32) -> Route {
        self.active = time;
        match (self.question, event) {
            (Some((question, _)), Some(Event::Turn(steps))) => {
                self.question = Some((question, steps > 0));
            }
            (Some((question, yes)), Some(Event::Click)) => {
                self.question = None;
                match question {
                    Question::FactoryReset if yes => return Route::FactoryReset,
                    Question::CancelCalibration if yes => self.go(Screen::Menu),
                    _ => {}
                }
            }
            (None, _) if self.current == Screen::ScreenSaver => {
                self.depth = (self.depth - 1).max(1);
            }
            (None, Some(event)) => return Route::Screen(event),
            _ => {}
        }
        Route::Done
    }

    pub fn draw(&mut self, c: &mut Canvas, time: u32) {
        if let Some((question, yes)) = self.question {
            let text = match question {
                Question::FactoryReset => "Factory Reset?",
                Question::CancelCalibration => "Cancel?",
            };
            c.fill_rect(Rect::new(14, 8, 100, 48), false);
            c.round_rect(Rect::new(15, 9, 98, 46), 2, true);
            c.text(64, 20, text.as_bytes(), &SMALL, true, Align::Center);
            for (x, name, on) in [(24, "No", !yes), (76, "Yes", yes)] {
                let r = Rect::new(x, 35, 28, 13);
                if on {
                    c.fill_round_rect(r, 2, true)
                } else {
                    c.round_rect(r, 2, true)
                }
                c.text(x + 14, 38, name.as_bytes(), &SMALL, !on, Align::Center);
            }
        }
        self.message = self.message.filter(|m| time.wrapping_sub(m.started) < m.duration);
        if let Some(message) = self.message {
            c.fill_round_rect(Rect::new(15, 19, 98, 26), 3, false);
            c.round_rect(Rect::new(16, 20, 96, 24), 3, true);
            c.big_text(63, 25, message.text.as_bytes(), &TITLE, true, Align::Center, 2);
        }
    }

    /// Dims the display and starts the screen saver when nobody touches the knob.
    /// Returns the brightness to send to the display, when it changes.
    pub fn rest(&mut self, settings: &Settings, time: u32) -> Option<u8> {
        let idle = time.wrapping_sub(self.active);
        let after = |limit: u32| limit != 0 && idle > limit;
        let brightness = match self.brightness {
            Some(now) if after(settings.dim_after()) => now.saturating_sub(1),
            _ => settings.brightness(),
        };
        if after(settings.screen_saver_after()) && self.current != Screen::ScreenSaver {
            self.push(Screen::ScreenSaver);
        }
        let changed = self.brightness != Some(brightness);
        self.brightness = Some(brightness);
        changed.then_some(brightness)
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}
