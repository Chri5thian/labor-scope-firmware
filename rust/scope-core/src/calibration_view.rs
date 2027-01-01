//! The calibration wizard: measures 0 V, a negative and a positive voltage on one input.

use crate::{
    CHANNELS, SAMPLE_RATE,
    assets::{DIGITS, TITLE},
    canvas::{Align, Canvas, Rect},
    input::{Averager, Calibration, Point},
    label,
    menu::{Event, Screen, step},
    overlay::{Question, Request},
    screens::button,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Channel,
    Ground,
    Negative,
    Positive,
    Done,
}

/// Millivolts per step of the knob, for each digit.
const DIGIT_MV: [i16; 4] = [1000, 100, 10, 1];
/// The value of `focus` that stands for "Continue", after the digits.
const CONTINUE: u8 = DIGIT_MV.len() as u8;
const LIMIT_MV: i16 = 9999;

#[derive(Clone, Debug)]
pub struct CalibrationView {
    step: Step,
    channel: u8,
    /// The selected digit, or the button behind them.
    focus: u8,
    /// The knob changes the selected digit.
    editing: bool,
    mv: i16,
    /// Measured with a negative voltage, with 0 V and with a positive one.
    points: [[Point; 3]; CHANNELS],
    /// As the original: goes on with a voltage of 0, and then the input reads 0 V for ever. Only to
    /// compare with the recordings of the original.
    pub accepts_all: bool,
}

impl CalibrationView {
    pub const fn new() -> Self {
        Self {
            step: Step::Channel,
            channel: 0,
            focus: 0,
            editing: false,
            mv: 0,
            points: [[Point { adc: 0.0, mv: 0 }; 3]; CHANNELS],
            accepts_all: false,
        }
    }

    /// When the screen opens. From now on `averager` takes half a second per reading.
    pub fn enter(&mut self, averager: &mut Averager) {
        self.step = Step::Channel;
        averager.window = SAMPLE_RATE as u16 / 2;
    }

    pub fn event(
        &mut self,
        event: Event,
        mean: &[f32; CHANNELS],
        calibration: &mut [Calibration; CHANNELS],
    ) -> Option<Request> {
        match event {
            Event::LongPress => return Some(Request::Ask(Question::CancelCalibration)),
            Event::Turn(steps) => self.turn(steps),
            Event::Click => match self.step {
                Step::Channel => {
                    self.step = Step::Ground;
                    self.focus = 0;
                }
                Step::Ground if self.focus == 0 => {}
                Step::Ground => self.measured(mean, Step::Negative),
                Step::Negative | Step::Positive if self.focus != CONTINUE => {
                    self.editing = !self.editing;
                }
                Step::Negative | Step::Positive if self.mv == 0 && !self.accepts_all => {}
                Step::Negative => self.measured(mean, Step::Positive),
                Step::Positive => {
                    self.keep_point(mean);
                    let [low, mid, high] = self.points[self.channel as usize];
                    let new = Calibration::from_points(low, mid, high);
                    let works = |gain: f32| gain.is_finite() && gain != 0.0;
                    if !(works(new.gain_below) && works(new.gain_above) || self.accepts_all) {
                        // Two of the voltages were the same.
                        self.measured(mean, Step::Ground);
                        return None;
                    }
                    calibration[self.channel as usize] = new;
                    self.step = Step::Done;
                    return Some(Request::SaveCalibration(self.channel));
                }
                Step::Done => return Some(Request::Go(Screen::Menu)),
            },
        }
        None
    }

    fn turn(&mut self, steps: i32) {
        // Only 16 bits of the sum count, as in the original.
        let change = |weight: i16| self.mv.wrapping_add(weight.wrapping_mul(steps as i16));
        match self.step {
            Step::Channel => self.channel = step(self.channel, steps, CHANNELS as u8 - 1),
            Step::Ground => self.focus = step(self.focus, steps, 1),
            Step::Done => {}
            _ if !self.editing => self.focus = step(self.focus, steps, CONTINUE),
            Step::Negative => {
                self.mv = change(-DIGIT_MV[self.focus as usize]).clamp(-LIMIT_MV, 0);
            }
            Step::Positive => {
                self.mv = change(DIGIT_MV[self.focus as usize]).clamp(0, LIMIT_MV);
            }
        }
    }

    fn measured(&mut self, mean: &[f32; CHANNELS], next: Step) {
        self.keep_point(mean);
        *self = Self { step: next, focus: 0, editing: false, mv: 0, ..self.clone() };
    }

    fn keep_point(&mut self, mean: &[f32; CHANNELS]) {
        let mv = if self.step == Step::Ground { 0 } else { self.mv };
        let adc = mean[self.channel as usize] as u32 as u16 as f32;
        self.points[self.channel as usize][(mv.signum() + 1) as usize] = Point { adc, mv };
    }

    /// `raw` is the latest reading, shown as a bar at the right.
    pub fn draw(&self, c: &mut Canvas, raw: [u16; CHANNELS]) {
        let mut title = |y, text: &str| {
            c.text(64, y, text.as_bytes(), &TITLE, true, Align::Center);
        };
        match self.step {
            Step::Channel => {
                title(8, "Select Channel");
                let number = [b'1' + self.channel];
                c.big_text(64, 36, &number, &TITLE, true, Align::Center, 2);
                c.round_rect(Rect::new(48, 27, 32, 32), 3, true);
            }
            Step::Ground => {
                title(24, "Connect GND to IN");
                draw_continue(c, self.focus == 1);
            }
            Step::Negative | Step::Positive => {
                let negative = self.step == Step::Negative;
                title(0, if negative { "Connect Negative" } else { "Connect Positive" });
                title(10, "voltage to IN");
                self.draw_voltage(c);
                draw_continue(c, self.focus == CONTINUE);
                c.round_rect(Rect::new(124, 0, 4, 64), 2, true);
                let raw = raw[self.channel as usize] as i16;
                let y = ((raw as i32 - 2048) / 64 + 32) as i16;
                c.line(126, 32, 126, y, true);
                c.line(125, 32, 125, y, true);
            }
            Step::Done => c.big_text(64, 25, b"DONE", &TITLE, true, Align::Center, 2),
        }
    }

    fn draw_voltage(&self, c: &mut Canvas) {
        let sign = if self.mv < 0 { '-' } else { ' ' };
        let text = label!("{sign}{:04}", self.mv.unsigned_abs());
        c.text(64, 22, text.as_bytes(), &DIGITS, true, Align::Center);
        // The decimal point.
        c.line(52, 47, 54, 47, true);
        c.line(53, 46, 53, 48, true);
        if self.focus == CONTINUE {
            return;
        }
        let x = 34 + 22 * self.focus as i16;
        let (w, h) = (15, DIGITS.height as i16);
        if self.editing {
            c.invert_rect(Rect::new(x, 21, w + 2, h + 2));
        } else {
            c.round_rect(Rect::new(x - 1, 20, w + 4, h + 4), 2, true);
        }
    }
}

impl Default for CalibrationView {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_continue(c: &mut Canvas, selected: bool) {
    button(c, Rect::new(24, 53, 80, 11), selected);
    c.text(64, 55, b"Continue", &TITLE, !selected, Align::Center);
}
