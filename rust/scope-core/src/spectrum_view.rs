//! The spectrum screen: the trace, its grid, peak and cursor, and its settings.

use scope_protocol::Setting;

use crate::{
    CHANNELS,
    assets::ARROW,
    canvas::{Canvas, Rotation},
    label,
    menu::{Event, PopupStyle, Screen, Ui, step, step_wide},
    scope_view::draw_item,
    spectrum::{COLUMNS, NYQUIST, Spectrum},
    text::Label,
};

const LOWEST_MAX_FREQUENCY: u32 = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Run,
    Channel,
    Coupling,
    MagnitudeScale,
    MagnitudeTop,
    FrequencyScale,
    FrequencyMax,
    BlockSize,
    Grid,
    Peak,
    Cursor,
}

/// Menu texts, on one or two lines. The popup shows the second line only.
const ITEMS: [(Item, &str, &str); 11] = [
    (Item::Run, "", "Run"),
    (Item::Channel, "", "Ch"),
    (Item::Coupling, "AC/DC", "Couple"),
    (Item::MagnitudeScale, "Mag", "Scale"),
    (Item::MagnitudeTop, "Mag", "Top"),
    (Item::FrequencyScale, "Freq", "Scale"),
    (Item::FrequencyMax, "Freq", "Max"),
    (Item::BlockSize, "Block", "Size"),
    (Item::Grid, "", "Grid"),
    (Item::Peak, "", "Peak"),
    (Item::Cursor, "", "Cursor"),
];

#[derive(Clone, Debug)]
pub struct SpectrumView {
    pub channel: u8,
    /// Voltage at the top of the screen, from 1 to 10.
    pub volts: u8,
    pub grid: bool,
    pub cursor: u8,
    columns: [i16; COLUMNS],
}

impl SpectrumView {
    pub const fn new() -> Self {
        Self { channel: 0, volts: 10, grid: true, cursor: 0, columns: [0; COLUMNS] }
    }

    /// When the screen opens.
    pub fn enter(ui: &mut Ui) {
        ui.enter(ITEMS.len() as u8);
    }

    pub fn event(
        &mut self,
        event: Event,
        ui: &mut Ui,
        spectrum: &mut Spectrum,
        ac: &mut [bool; CHANNELS],
        time: u32,
    ) -> Option<Screen> {
        match event {
            Event::Click => ui.menu.set_open(!ui.menu.is_open()),
            Event::LongPress => return Some(Screen::Menu),
            Event::Turn(steps) if ui.menu.is_open() => ui.menu.turn(steps),
            Event::Turn(steps) => {
                ui.changed = time;
                self.change(steps, ITEMS[ui.menu.selected as usize].0, spectrum, ac);
            }
        }
        None
    }

    fn change(
        &mut self,
        steps: i32,
        item: Item,
        spectrum: &mut Spectrum,
        ac: &mut [bool; CHANNELS],
    ) {
        let switch = |on: bool| step(on as u8, steps, 1) == 1;
        // As the original's shifts: by the low byte of the steps, and 0 when nothing is left.
        let times = steps.unsigned_abs() & 0xff;
        let double = |value: u32| {
            let moved = if steps > 0 { value.checked_shl(times) } else { value.checked_shr(times) };
            moved.unwrap_or(0)
        };
        match item {
            Item::Run if steps > 0 => spectrum.run(),
            Item::Run => spectrum.stop(),
            Item::Channel => self.channel = step(self.channel, steps, CHANNELS as u8 - 1),
            Item::Coupling => {
                let ac = &mut ac[self.channel as usize];
                *ac = switch(*ac);
            }
            Item::MagnitudeScale => spectrum.decibel = switch(spectrum.decibel),
            Item::MagnitudeTop => self.volts = step(self.volts, steps, 10).max(1),
            Item::FrequencyScale => spectrum.log_frequency = switch(spectrum.log_frequency),
            Item::FrequencyMax => {
                let max = if times < 16 { double(spectrum.max_frequency) } else { 0 };
                spectrum.max_frequency = max.clamp(LOWEST_MAX_FREQUENCY, NYQUIST);
            }
            Item::BlockSize => {
                // Signed in the original, so the highest bit makes it the smallest.
                let size = double(spectrum.wanted_size() as u32) as i32;
                spectrum.set_size(size.max(0) as usize);
            }
            Item::Grid => self.grid = switch(self.grid),
            Item::Peak => {}
            Item::Cursor => self.cursor = step_wide(self.cursor as i16, steps, 0..=127) as u8,
        }
    }

    /// A setting for the computer, 0 if it is of another screen.
    pub fn setting(&self, setting: Setting, spectrum: &Spectrum) -> i16 {
        match setting {
            Setting::SpectrumRun => spectrum.running() as i16,
            Setting::SpectrumChannel => self.channel as i16,
            Setting::SpectrumScale => spectrum.decibel as i16,
            Setting::SpectrumTop => self.volts as i16,
            Setting::SpectrumFrequency => spectrum.log_frequency as i16,
            Setting::SpectrumMax => spectrum.max_frequency as i16,
            Setting::SpectrumBlock => spectrum.wanted_size() as i16,
            Setting::SpectrumGrid => self.grid as i16,
            Setting::SpectrumCursor => self.cursor as i16,
            _ => 0,
        }
    }

    /// Takes the nearest value that the menu can reach, and for the highest frequency and the block
    /// size the next higher one.
    pub fn set(&mut self, setting: Setting, value: i16, spectrum: &mut Spectrum) {
        match setting {
            Setting::SpectrumRun if value != 0 => spectrum.run(),
            Setting::SpectrumRun => spectrum.stop(),
            Setting::SpectrumChannel => {
                self.channel = value.clamp(0, CHANNELS as i16 - 1) as u8;
            }
            Setting::SpectrumScale => spectrum.decibel = value != 0,
            Setting::SpectrumTop => self.volts = value.clamp(1, 10) as u8,
            Setting::SpectrumFrequency => spectrum.log_frequency = value != 0,
            Setting::SpectrumMax => {
                let all = [LOWEST_MAX_FREQUENCY, 3000, 6000, 12_000, NYQUIST];
                let enough = all.into_iter().find(|&max| max as i32 >= value as i32);
                spectrum.max_frequency = enough.unwrap_or(NYQUIST);
            }
            Setting::SpectrumBlock => spectrum.set_size(value.max(0) as usize),
            Setting::SpectrumGrid => self.grid = value != 0,
            Setting::SpectrumCursor => self.cursor = value.clamp(0, 127) as u8,
            _ => {}
        }
    }

    /// Which LEDs are on: running, and stopped.
    pub fn leds(spectrum: &Spectrum) -> (bool, bool) {
        (spectrum.running(), !spectrum.running())
    }

    /// Calculates the spectrum if a block is full, and draws the whole screen. `c` must be empty.
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        ui: &mut Ui,
        spectrum: &mut Spectrum,
        ac: &[bool; CHANNELS],
        time: u32,
    ) {
        if spectrum.ready() {
            spectrum.calculate(self.channel as usize, &mut self.columns);
        }
        if self.grid {
            self.draw_grid(c, spectrum);
        }
        self.trace(c, spectrum);

        let (item, _, name) = ITEMS[ui.menu.selected as usize];
        match item {
            Item::Cursor => {
                let x = self.cursor as i16;
                c.dashed(x, 0, x, 64, 1, 2);
                c.image(x - 2, 0, &ARROW, 1, true, Rotation::ThreeQuarter);
            }
            Item::Peak => {
                let y = self.peak_row(spectrum);
                c.circle(spectrum.column(spectrum.peak_frequency()), y, 3, true);
                ui.popup.make_room(y < 32, ui.menu.is_open());
            }
            _ => {}
        }

        let pinned = matches!(item, Item::Peak | Item::Cursor);
        let mut text = if pinned { Label::default() } else { label!("{name}: ") };
        text.push(self.value(item, spectrum, ac, ", ").as_bytes());
        let style = PopupStyle { at_top: pinned, pinned };
        ui.popup.draw(c, ui.menu.is_open(), style, ui.changed, time, text.as_bytes());
        ui.menu.draw(c, |c, x, y, i| {
            let (item, above, name) = ITEMS[i as usize];
            let value = self.value(item, spectrum, ac, "\n");
            let value = value.as_bytes();
            // The original's text buffer is too short for the longest values.
            draw_item(c, x, y, above, name, &value[..value.len().min(14)]);
        });
    }

    fn draw_grid(&self, c: &mut Canvas, spectrum: &Spectrum) {
        if spectrum.decibel {
            for y in [-1, 15, 31, 47] {
                c.dashed(0, y, 128, y, 1, 2);
            }
        } else {
            // Every 1.25 V, with fewer dots in the odd lines, or every 2.5 V.
            let volts = self.volts as i16;
            for n in 1..=3 {
                let (row, period) = match volts {
                    ..=5 => (80 * n / volts, if n % 2 == 1 { 4 } else { 2 }),
                    _ => (160 * n / volts, 2),
                };
                c.dashed(0, 64 - row, 128, 64 - row, 1, period);
            }
        }
        let mut column = |frequency| {
            let x = spectrum.column(frequency);
            c.dashed(x, 0, x, 64, 1, 2);
        };
        if spectrum.log_frequency {
            for frequency in [100.0, 1_000.0, 10_000.0] {
                column(frequency);
            }
        } else {
            for i in 1..=3 {
                column((i * spectrum.max_frequency / 4) as f32);
            }
        }
    }

    fn trace(&self, c: &mut Canvas, spectrum: &Spectrum) {
        let height = |v: i16| match spectrum.decibel {
            true => (v / 625 + 48) as i32,
            false => v as i32 * 64 / (self.volts as i32 * 1000),
        };
        let mut last = height(self.columns[0]) as i16;
        for (x, &v) in (0..).zip(&self.columns) {
            let new = height(v).min(64) as i16;
            if new < last {
                c.line(x - 1, 63 - last, x - 1, 63 - new, true);
                c.set(x, 63 - new, true);
            } else {
                c.line(x, 63 - last, x, 63 - new, true);
            }
            last = new;
        }
    }

    fn peak_row(&self, spectrum: &Spectrum) -> i16 {
        let peak = spectrum.peak.value;
        let height = if spectrum.decibel {
            (peak * 16.0 / 10.0 + 48.0) as i32
        } else {
            // Whole volts only.
            ((peak as i32) << 6) / self.volts as i32
        };
        63 - height as i16
    }

    fn value(
        &self,
        item: Item,
        spectrum: &Spectrum,
        ac: &[bool; CHANNELS],
        separator: &str,
    ) -> Label {
        let scale = |log| label!("{}", if log { "Log" } else { "Lin" });
        match item {
            Item::Run => label!("{}", if spectrum.running() { "Running" } else { "Stopped" }),
            Item::Channel => label!("{}", self.channel + 1),
            Item::Coupling => {
                label!("{}", if ac[self.channel as usize] { "AC" } else { "DC" })
            }
            Item::MagnitudeScale => scale(spectrum.decibel),
            Item::MagnitudeTop if spectrum.decibel => label!("20 dB"),
            Item::MagnitudeTop => label!("{}V", self.volts),
            Item::FrequencyScale => scale(spectrum.log_frequency),
            Item::FrequencyMax => label!("{}Hz", spectrum.max_frequency),
            Item::BlockSize => label!("{}", spectrum.next_size()),
            Item::Grid => label!("{}", if self.grid { "On" } else { "Off" }),
            Item::Peak | Item::Cursor => {
                let (frequency, value, width) = if item == Item::Peak {
                    (spectrum.peak_frequency(), spectrum.peak.value, 5)
                } else {
                    let value = self.columns[self.cursor as usize] as f32 / 1000.0;
                    (spectrum.frequency(self.cursor), value, 0)
                };
                let (value, unit) =
                    if spectrum.decibel { (value + value, "dB") } else { (value, "V") };
                label!("{frequency:width$.0}Hz{separator}{value:.2}{unit}")
            }
        }
    }

    /// The settings, laid out as in the original's file. Byte 3 is not used.
    pub fn save(&self, spectrum: &Spectrum, ac: &[bool; CHANNELS]) -> [u8; 17] {
        let mut out = [0; 17];
        out[..CHANNELS].copy_from_slice(&ac.map(u8::from));
        out[4..8].copy_from_slice(&(spectrum.next_size() as u32).to_le_bytes());
        out[8..12].copy_from_slice(&spectrum.max_frequency.to_le_bytes());
        out[12..].copy_from_slice(&[
            self.channel,
            spectrum.decibel as u8,
            self.volts,
            spectrum.log_frequency as u8,
            self.grid as u8,
        ]);
        out
    }

    /// Values out of range are moved into it. As in the original, the highest frequency can become
    /// lower than the menu allows.
    pub fn restore(
        &mut self,
        settings: &[u8; 17],
        spectrum: &mut Spectrum,
        ac: &mut [bool; CHANNELS],
    ) {
        let [a, b, c, _, s0, s1, s2, s3, f0, f1, f2, f3, channel, decibel, volts, log, grid] =
            *settings;
        *ac = [a, b, c].map(|v| v != 0);
        spectrum.set_size(u32::from_le_bytes([s0, s1, s2, s3]) as usize);
        let max_frequency = u32::from_le_bytes([f0, f1, f2, f3]);
        if max_frequency <= NYQUIST {
            spectrum.max_frequency = max_frequency;
        }
        self.channel = channel.min(CHANNELS as u8 - 1);
        spectrum.decibel = decibel != 0;
        self.volts = volts.clamp(1, 10);
        spectrum.log_frequency = log != 0;
        self.grid = grid != 0;
    }
}

impl Default for SpectrumView {
    fn default() -> Self {
        Self::new()
    }
}
