//! The settings, and the scrolling list that shows them.

use scope_protocol::Setting;

use crate::{
    assets::TITLE,
    canvas::{Align, Canvas, Rect},
    glide::Glide,
    label,
    menu::{Event, Screen, step},
    overlay::{Question, Request},
    scope::{Scope, TimeBase},
    text::Label,
};

/// Of this program.
pub const VERSION: [u8; 2] = [2, 0];
const IDLE: [&str; 11] = ["Off", "10s", "30s", "1m", "2m", "5m", "10m", "15m", "20m", "25m", "30m"];
const IDLE_MS: [u32; 11] = [
    0, 10_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000, 1_200_000, 1_500_000, 1_800_000,
];
const NO_TRIGGER: [&str; 6] = ["100ms", "200ms", "500ms", "1s", "2s", "Off"];
/// Scope screens of this many samples and more scroll instead of trigger.
const NO_TRIGGER_FROM: [u16; 6] = [100, 200, 500, 1000, 2000, 10_000];
const WIDTHS: [u16; 3] = [128, 256, 512];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Brightness,
    Dim,
    ScreenSaver,
    FineTime,
    NoTrigger,
    ScopeWidth,
    Calibrate,
    FactoryReset,
    Hardware,
    Version,
}

/// The first six are the values of [`Settings`], in that order.
const ITEMS: [(Item, &str); 10] = [
    (Item::Brightness, "Brightness"),
    (Item::Dim, "Dim"),
    (Item::ScreenSaver, "Screensaver"),
    (Item::FineTime, "Fine Time"),
    (Item::NoTrigger, "Trig Off T"),
    (Item::ScopeWidth, "Scope Width"),
    (Item::Calibrate, "Calibrate"),
    (Item::FactoryReset, "Factory Reset"),
    (Item::Hardware, "HW Version"),
    (Item::Version, "Version"),
];
const LAST_VALUE: [u8; 6] = [100, 10, 10, 1, 5, 2];

/// Compare with the saved ones to know if they must be saved, when the screen closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings([u8; 6]);

impl Settings {
    /// First number of the settings file, for its layout.
    const LAYOUT: u32 = 1;

    pub const fn new() -> Self {
        Self([70, 0, 0, 0, 2, 0])
    }

    /// The contents of the settings file.
    pub fn to_bytes(&self) -> [u8; 12] {
        let mut bytes = [0; 12];
        bytes[..4].copy_from_slice(&Self::LAYOUT.to_le_bytes());
        bytes[4..10].copy_from_slice(&self.0);
        bytes
    }

    pub fn from_bytes(bytes: &[u8; 12]) -> Option<Self> {
        let [a, b, c, d, values @ ..] = *bytes;
        let valid = u32::from_le_bytes([a, b, c, d]) == Self::LAYOUT;
        // Past the end of a table the original reads other data. The brightness has no table.
        let limit = |i: usize| if i == 0 { values[0] } else { values[i].min(LAST_VALUE[i]) };
        valid.then(|| Self(core::array::from_fn(limit)))
    }

    /// Percent.
    pub fn brightness(&self) -> u8 {
        self.0[0]
    }

    /// Idle time in ms before the display dims. 0 is never.
    pub fn dim_after(&self) -> u32 {
        IDLE_MS[self.0[1] as usize]
    }

    /// Idle time in ms before the screen saver starts. 0 is never.
    pub fn screen_saver_after(&self) -> u32 {
        IDLE_MS[self.0[2] as usize]
    }

    /// Sets up the scope, after loading.
    pub fn apply(&self, scope: &mut Scope) {
        for (item, _) in ITEMS {
            self.apply_item(item, scope);
        }
    }

    /// Changes the scope width for the computer, if there is one of so many columns.
    pub fn set_width(&mut self, columns: i16, scope: &mut Scope) {
        let i = Item::ScopeWidth as usize;
        let known = WIDTHS.iter().position(|&width| width as i16 == columns);
        if let Some(known) = known {
            // Without a settings file the scope has another width than this says.
            self.0[i] = known as u8;
            if columns != scope.width as i16 {
                scope.set_width(WIDTHS[known]);
            }
        }
    }

    /// None if it is not one of these, as the width, which is the one of the scope.
    fn item(setting: Setting) -> Option<Item> {
        Some(match setting {
            Setting::Brightness => Item::Brightness,
            Setting::Dim => Item::Dim,
            Setting::ScreenSaver => Item::ScreenSaver,
            Setting::FineTime => Item::FineTime,
            Setting::NoTrigger => Item::NoTrigger,
            _ => return None,
        })
    }

    /// A setting for the computer.
    pub fn setting(&self, setting: Setting) -> Option<i16> {
        Self::item(setting).map(|item| self.0[item as usize] as i16)
    }

    /// Takes the nearest value that there is.
    pub fn set(&mut self, setting: Setting, value: i16, scope: &mut Scope) {
        let Some(item) = Self::item(setting) else { return };
        let i = item as usize;
        let value = value.clamp(0, LAST_VALUE[i] as i16) as u8;
        // Applying the fine time again would change the time.
        if value != self.0[i] {
            self.0[i] = value;
            self.apply_item(item, scope);
        }
    }

    fn apply_item(&self, item: Item, scope: &mut Scope) {
        let value = self.0.get(item as usize).copied().unwrap_or(0);
        match item {
            Item::FineTime if value == 0 => scope.time = TimeBase::Preset(0),
            Item::FineTime => scope.time = TimeBase::Fine(0),
            Item::NoTrigger => scope.roll_from = NO_TRIGGER_FROM[value as usize] - 1,
            Item::ScopeWidth => {
                scope.width = WIDTHS[value as usize];
                scope.pretrigger = (scope.width / 2) as i16;
            }
            _ => {}
        }
    }

    fn change(&mut self, item: Item, steps: i32) {
        let i = item as usize;
        self.0[i] = step(self.0[i], steps, LAST_VALUE[i]);
    }

    /// `board` is the board version, 0 if unknown.
    fn text(&self, item: Item, board: u8, version: &str) -> Label {
        let value = self.0.get(item as usize).copied().unwrap_or(0) as usize;
        match item {
            Item::Brightness => label!("{value}"),
            Item::Dim | Item::ScreenSaver => label!("{}", IDLE[value]),
            Item::FineTime => label!("{}", ["Off", "On"][value]),
            Item::NoTrigger => label!("{}", NO_TRIGGER[value]),
            Item::ScopeWidth => label!("x{}", 1 << value),
            Item::Calibrate | Item::FactoryReset => label!(""),
            Item::Hardware if board == 0 => label!("-"),
            Item::Hardware => label!("V{board}"),
            Item::Version => label!("{version}"),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
pub struct SettingsView {
    list: List,
    /// The knob changes the selected value.
    editing: bool,
    /// Version of this program. The original shows "v1.0".
    pub version: &'static str,
}

impl SettingsView {
    pub const fn new() -> Self {
        let list = List { selected: 0, first: 0, place: Glide::new() };
        Self { list, editing: false, version: "v2.0" }
    }

    pub fn event(
        &mut self,
        event: Event,
        settings: &mut Settings,
        scope: &mut Scope,
    ) -> Option<Request> {
        let item = ITEMS[self.list.selected as usize].0;
        match event {
            Event::Turn(steps) if self.editing => {
                settings.change(item, steps);
                settings.apply_item(item, scope);
            }
            Event::Turn(steps) => self.list.turn(steps),
            Event::LongPress => return Some(Request::Go(Screen::Menu)),
            Event::Click => match item {
                Item::Calibrate => return Some(Request::Go(Screen::Calibration)),
                Item::FactoryReset => return Some(Request::Ask(Question::FactoryReset)),
                Item::Hardware | Item::Version => {}
                _ => self.editing = !self.editing,
            },
        }
        None
    }

    /// Call this at the start of every frame, also when another screen is shown.
    pub fn update(&mut self, time: u32) {
        self.list.place.update(time);
    }

    pub fn draw(&self, c: &mut Canvas, settings: &Settings, board: u8) {
        c.text(64, 0, b"Settings", &TITLE, true, Align::Center);
        c.horizontal_dashes(24, 9, 80, 2, 2);
        let editing = self.editing.then_some(self.list.selected as usize);
        self.list.draw(c, |c, y, i| {
            let (item, name) = ITEMS[i];
            let right = LEFT + List::WIDTH;
            c.text(LEFT + 1, y + 1, name.as_bytes(), &TITLE, true, Align::Left);
            let value = settings.text(item, board, self.version);
            if value.as_bytes().is_empty() {
                return;
            }
            c.text(right - 2, y + 1, value.as_bytes(), &TITLE, true, Align::Right);
            if editing == Some(i) {
                let width = TITLE.width(value.as_bytes());
                highlight(c, Rect::new(right - 2 - width, y + 1, width, TITLE.height as i16));
            }
        });
    }
}

impl Default for SettingsView {
    fn default() -> Self {
        Self::new()
    }
}

/// Inverts an area and one pixel around it, with rounded corners.
fn highlight(c: &mut Canvas, r: Rect) {
    c.invert_rect(Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2));
    for x in [r.x - 2, r.x + r.w + 1] {
        c.line(x, r.y, x, r.y + r.h - 1, true);
    }
}

const LEFT: i16 = 2;
const TOP: i16 = 16;

/// Shows 4 of the items, with a bar around the selected one and a scroll bar.
#[derive(Clone, Copy, Debug)]
struct List {
    selected: i16,
    /// First item on the screen.
    first: i16,
    /// Pixels of the selection below the top, and of the top below the first item.
    place: Glide<2, 200>,
}

impl List {
    const WIDTH: i16 = 117;
    const VISIBLE: i16 = 4;
    const ITEM: i16 = 9;
    const GAP: i16 = 3;
    /// Pixels from one item to the next.
    const PITCH: i16 = Self::ITEM + Self::GAP;

    fn turn(&mut self, steps: i32) {
        let last = ITEMS.len() as i16 - 1;
        let selected = ((self.selected as i32).wrapping_add(steps) as i16).clamp(0, last);
        let first = self.first.clamp(selected - Self::VISIBLE + 1, selected);
        if first != self.first {
            // As in the original the selection stays where it was, even if it should move too.
            self.place.target[1] = first * Self::PITCH;
        } else if selected != self.selected {
            self.place.target[0] = (selected - first) * Self::PITCH;
        } else {
            return;
        }
        (self.selected, self.first) = (selected, first);
        self.place.start();
    }

    /// `item` draws one line, given its top and its index.
    fn draw(&self, c: &mut Canvas, mut item: impl FnMut(&mut Canvas, i16, usize)) {
        let [selection, scroll] = self.place.now;
        let window = Self::VISIBLE * Self::PITCH;
        c.clip = Some(Rect::new(LEFT, TOP - Self::GAP / 2, Self::WIDTH, window));
        for i in 0..ITEMS.len() {
            item(c, TOP + i as i16 * Self::PITCH - scroll, i);
        }
        c.clip = None;

        highlight(c, Rect::new(LEFT, TOP + selection, Self::WIDTH, Self::ITEM));
        let x = LEFT + Self::WIDTH + 5;
        let height = window - Self::GAP;
        let hidden = ITEMS.len() as i16 - Self::VISIBLE;
        let thumb = height / (hidden + 1);
        c.round_rect(Rect::new(x, TOP - 1, 4, height + 2), 1, true);
        let y = (self.first * (height - thumb) + hidden / 2) / hidden;
        c.fill_rect(Rect::new(x + 1, TOP + y, 2, thumb), true);
    }
}
