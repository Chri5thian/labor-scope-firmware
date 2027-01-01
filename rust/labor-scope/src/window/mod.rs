//! The window: the live picture of the Scope and its settings, which change on both sides, and
//! recordings to look through. It has the same screens as the Scope, and goes along with it. Dark and calm, with the matte panel, the knobs and the channel
//! colours of the Labor.

mod feed;
mod frame;
mod parts;
mod plots;
mod recording;
mod screen;
mod views;

use std::{
    cell::{Cell, RefCell},
    io,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use gpui::{
    AccessibleAction, AnyView, App, Bounds, Context, CursorStyle, ElementId, FocusHandle,
    FontFeatures, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    PinchEvent, Pixels, Point, Role, ScrollDelta, ScrollEvent, SharedString, TouchPhase, Window,
    WindowBounds, WindowDecorations, WindowOptions, div, point, prelude::*, px, rgb, size,
};

use crate::{
    cli::{Connection, volts},
    link::Batch,
    record::{Recorded, Taped, clipped, save},
    settings::{self, Screen, Setting},
    timeline::Timeline,
    trace::{CHANNELS, Measured, RANGES, SAMPLE_RATE, Setup, Trace, WIDTHS},
};
use feed::{Done, Feed, Job, Progress, State, Take};
use recording::{View, duration};

/// The Time settings in the menu of the Scope, in milliseconds. Its Fine Time has all between.
const TIMES: [i16; 11] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000];
/// The same for the Lissajous figure. The Scope only has some times, so not all of these are round.
const FIGURE_TIMES: [i16; 10] = [10, 20, 52, 104, 250, 500, 1000, 2000, 4000, 8000];
/// Of the offset and the level, in millivolts.
const LIMIT: i16 = 20_000;
/// A longer part is not copied for its measurements: then only the lowest and highest are known.
const LONG: usize = 1_000_000;

const GROUND: u32 = 0x14181c;
const PANEL: u32 = 0x1b2127;
const INK: u32 = 0x0a0c0f;
const SHADE: u32 = 0x0f1317;
const GROOVE: u32 = 0x343e47;
const EDGE: u32 = 0x2b343c;
/// Of the grid.
const LINES: u32 = 0x1b2127;
const PRINT: u32 = 0xe9ecec;
const FAINT: u32 = 0x9aa5ad;
const RED: u32 = 0xe8402f;
const ORANGE: u32 = 0xff9d2e;
/// The names on the Scope's inputs.
const INPUTS: [&str; CHANNELS] = ["CH 1", "CH 2", "CH 3"];
/// Every Windows since 10 has the first one. The other is the font of the system itself, and where
/// one is missing GPUI takes another.
const FONT: &str = if cfg!(windows) { "Bahnschrift" } else { ".SystemUIFont" };
const SIDE: f32 = 308.;
/// Room for the names of the knobs.
const NAMES: f32 = 64.;

/// Trace and jack colours: print, LED and patch cable.
fn channel_color(channel: usize) -> Hsla {
    rgb([0xffffff, ORANGE, 0xff5a48][channel]).into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Knob {
    Range(u8),
    Offset(u8),
    Time,
    Level,
    Position,
    /// Of the Lissajous figure.
    FigureRange(u8),
    FigureOffset(u8),
    FigureTime,
    /// Volts at the top of the spectrum.
    Top,
    Brightness,
    Dim,
    ScreenSaver,
}

impl Knob {
    fn setting(self) -> Setting {
        match self {
            Self::Range(ch) => Setting::Range(ch),
            Self::Offset(ch) => Setting::Offset(ch),
            Self::Time => Setting::Time,
            Self::Level => Setting::Level,
            Self::Position => Setting::Position,
            Self::FigureRange(ch) => Setting::LissajousRange(ch),
            Self::FigureOffset(ch) => Setting::LissajousOffset(ch),
            Self::FigureTime => Setting::LissajousTime,
            Self::Top => Setting::SpectrumTop,
            Self::Brightness => Setting::Brightness,
            Self::Dim => Setting::Dim,
            Self::ScreenSaver => Setting::ScreenSaver,
        }
    }

    /// The lowest and the highest value. `width` is the one of the Scope.
    fn limits(self, width: i16) -> (i16, i16) {
        match self {
            Self::Range(_) | Self::FigureRange(_) => (0, RANGES.len() as i16 - 1),
            Self::Offset(_) | Self::Level | Self::FigureOffset(_) => (-LIMIT, LIMIT),
            Self::Position => (0, width),
            Self::Time => (TIMES[0], TIMES[TIMES.len() - 1]),
            Self::FigureTime => (FIGURE_TIMES[0], FIGURE_TIMES[FIGURE_TIMES.len() - 1]),
            Self::Top => (1, 10),
            Self::Brightness => (0, 100),
            Self::Dim | Self::ScreenSaver => (0, 10),
        }
    }

    /// Its steps, if they are not all as large.
    fn stops(self) -> Option<&'static [i16]> {
        match self {
            Self::Time => Some(&TIMES),
            Self::FigureTime => Some(&FIGURE_TIMES),
            _ => None,
        }
    }

    /// The value after so many steps.
    fn turned(self, value: i16, steps: i32, width: i16) -> i16 {
        let Some(stops) = self.stops() else {
            let step = match self {
                Self::Offset(_) | Self::Level | Self::FigureOffset(_) => 100,
                Self::Position => width as i32 / 32,
                Self::Brightness => 5,
                _ => 1,
            };
            let (low, high) = self.limits(width);
            return (value as i32 + steps * step).clamp(low as i32, high as i32) as i16;
        };
        let last = stops.len() as i32 - 1;
        let next = stops.iter().position(|time| *time >= value).map_or(last, |i| i as i32);
        // From a time between two of these, the next one is one step up.
        let between = steps > 0 && stops[next as usize] != value;
        stops[(next + steps - between as i32).clamp(0, last) as usize]
    }

    /// Where it stands, from 0 to 1.
    fn place(self, value: i16, width: i16) -> f32 {
        let value = value as f32;
        let Some(stops) = self.stops() else {
            let (low, high) = self.limits(width);
            return (value - low as f32) / (high as f32 - low as f32);
        };
        let next = stops.iter().position(|time| *time as f32 >= value).unwrap_or(stops.len() - 1);
        let back = match next.checked_sub(1).map(|i| stops[i] as f32) {
            Some(last) => (stops[next] as f32 - value) / (stops[next] as f32 - last),
            None => 0.,
        };
        (next as f32 - back.max(0.)) / (stops.len() - 1) as f32
    }

    /// Where a Scope without saved settings starts.
    fn start(self, width: i16) -> i16 {
        match self {
            Self::Time => TIMES[0],
            Self::FigureTime => FIGURE_TIMES[0],
            Self::Position => width / 2,
            Self::Top => 10,
            Self::Brightness => 70,
            _ => 0,
        }
    }

    /// What can be typed.
    fn hint(self) -> &'static str {
        match self {
            Self::Range(_) | Self::FigureRange(_) => "5, 4, 3, 2 or 1 V, or 500, 200 or 100 mV",
            Self::Offset(_) | Self::Level | Self::FigureOffset(_) => {
                "-20 to 20 V, or with mV behind it"
            }
            Self::Time => "1 to 2000 ms. With Fine Time off the Scope takes the next longer step.",
            Self::FigureTime => "10 to 8000 ms. The Scope takes the next longer one that it has.",
            Self::Position | Self::Brightness => "0 to 100 %",
            Self::Top => "1 to 10 V",
            Self::Dim | Self::ScreenSaver => "off, 10s, 30s, or 1m, 2m, 5m, 10m, 15m, 20m to 30m",
        }
    }

    /// The value that someone typed, if it is one that this knob can have.
    fn typed(self, text: &str, width: i16) -> Option<i16> {
        let text = text.replace(',', ".");
        if self == Self::Position {
            let percent = text.trim().trim_end_matches('%').trim().parse::<f32>().ok()?;
            return (0. ..=100.)
                .contains(&percent)
                .then(|| (percent / 100. * width as f32).round() as i16);
        }
        let change = format!("{}={text}", settings::name(self.setting()));
        let (_, value) = *settings::parse(&change).ok()?.first()?;
        let (low, high) = self.limits(width);
        (low..=high).contains(&value).then_some(value)
    }

    fn text(self, value: i16, width: i16) -> String {
        match self {
            Self::Range(_) | Self::FigureRange(_) => {
                range_text(RANGES[(value as usize).min(RANGES.len() - 1)])
            }
            Self::Offset(_) | Self::Level | Self::FigureOffset(_) => {
                let digits = if value % 100 == 0 { 1 } else { 2 };
                volts(Some(value as f32 / 1000.), false, digits)
            }
            Self::Position => format!("{:.0}%", value as f32 * 100. / width as f32),
            Self::Time | Self::FigureTime => format!("{value} ms"),
            Self::Top => format!("{value} V"),
            Self::Brightness => format!("{value}%"),
            Self::Dim | Self::ScreenSaver if value == 0 => "Off".into(),
            Self::Dim | Self::ScreenSaver => settings::text(self.setting(), value),
        }
    }

    /// How many marks are around it. Those are the large ones.
    fn marks(self) -> usize {
        match self {
            Self::Time => TIMES.len(),
            Self::FigureTime => FIGURE_TIMES.len(),
            Self::Brightness | Self::Dim | Self::ScreenSaver => 11,
            _ => 0,
        }
    }
}

fn range_text(range: f32) -> String {
    if range < 1.0 { format!("{:.0} mV", range * 1000.0) } else { format!("{range:.0} V") }
}

/// Opens with the right mouse button on a knob.
struct Menu {
    knob: Knob,
    name: SharedString,
    at: Point<Pixels>,
    /// What has been typed so far, once that was chosen.
    typed: Option<String>,
    /// It was not a possible value.
    wrong: bool,
}

/// What the mouse holds while its left button is down.
enum Drag {
    Knob {
        knob: Knob,
        from: Pixels,
        turned: i32,
    },
    /// The recording, last seen here. A click without a move lets go of the selection.
    Pan {
        last: Pixels,
        moved: bool,
    },
    /// The other end of the selection.
    Select(f64),
    Window,
}

/// The measurements of a part of the recording.
struct Measurements {
    part: Option<Range<usize>>,
    values: [Option<Measured>; CHANNELS],
    busy: bool,
    started: Instant,
}

pub struct Panel {
    feed: Feed,
    /// As the user says that the Scope is set. Only counts with the original firmware.
    setup: Setup,
    /// The width that the Scope's picture showed last.
    used_width: usize,
    /// Where pictures and recordings go.
    folder: PathBuf,
    shown: [bool; CHANNELS],
    /// All channels over each other, instead of one below the other.
    overlay: bool,
    /// The picture that stays while Hold is on.
    held: Option<Trace>,
    /// The recording shows, instead of the live picture.
    playback: bool,
    /// A recording without gaps is running.
    running: bool,
    view: View,
    /// In samples. The first can be the last.
    selection: Option<(f64, f64)>,
    measurements: Measurements,
    /// Where the lanes of the recording are, and the mouse over them.
    plot: Rc<Cell<Bounds<Pixels>>>,
    mouse: Option<Point<Pixels>>,
    drag: Option<Drag>,
    menu: Option<Menu>,
    /// When the controls themselves last scrolled.
    controls_scrolled: Option<Instant>,
    /// Jobs that write a file have a copy of the sender, so receiving ends when all are done.
    saving: (Option<Sender<()>>, Receiver<()>),
    /// Part of a step that was scrolled on this knob.
    scrolled: Option<(Knob, f32)>,
    /// One of the [`views::SCREENS`], the same as on the Scope.
    screen: Screen,
    /// Whether to save over this state.
    asking: Option<u8>,
    /// What happened last, and whether it went wrong.
    note: (SharedString, bool),
    focus: FocusHandle,
}

impl Panel {
    fn new(connection: Connection, setup: Setup, folder: PathBuf, cx: &mut Context<Self>) -> Self {
        let feed = Feed::start(connection);
        let (busy, saved) = channel();
        cx.spawn(async move |this, cx| {
            let mut seen = 0;
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let alive = this.update(cx, |panel, cx| {
                    let version = panel.feed.version();
                    if version != seen {
                        seen = version;
                        if let Some((news, wrong)) = panel.feed.news() {
                            panel.note = (news.into(), wrong);
                        }
                        panel.follow();
                        cx.notify();
                    }
                    panel.measure(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            feed,
            setup,
            used_width: WIDTHS[2],
            folder,
            shown: [true; CHANNELS],
            overlay: false,
            held: None,
            playback: false,
            running: false,
            view: View::new(),
            selection: None,
            measurements: Measurements {
                part: None,
                values: [None; CHANNELS],
                busy: false,
                started: Instant::now(),
            },
            plot: Rc::default(),
            mouse: None,
            drag: None,
            menu: None,
            scrolled: None,
            controls_scrolled: None,
            saving: (Some(busy), saved),
            screen: Screen::Scope,
            asking: None,
            note: ("".into(), false),
            focus: cx.focus_handle(),
        }
    }

    /// Does what belongs to news from the Scope.
    fn follow(&mut self) {
        let state = self.feed.state();
        if state.connected() {
            // Only the newest version 2 says where it is.
            let screen = state.value(Setting::Screen).filter(|_| state.complete());
            let screen = screen.map_or(Some(Screen::Scope), views::followed);
            if let Some(screen) = screen.filter(|screen| *screen != self.screen) {
                (self.screen, self.asking) = (screen, None);
            }
        }
        self.feed.watch(views::measures(self.screen));
        let running = matches!(state.recording, Some(Progress::Samples(_)));
        if running && !self.running {
            (self.playback, self.view, self.selection) = (true, View::new(), None);
        }
        if self.running
            && !running
            && let Some(take) = &state.take
        {
            self.view.finish(take.timeline().len());
        }
        self.running = running;

        // The picture of the original firmware shows when the Width was changed on the Scope.
        let Some(trace) = state.trace.filter(|_| state.original && state.recording.is_none())
        else {
            return;
        };
        let used = trace.used_width();
        if used != self.used_width {
            self.used_width = used;
            self.setup.width = used;
        }
    }

    /// Measures the part of the recording that is selected or else shows, away from the window.
    fn measure(&mut self, cx: &mut Context<Self>) {
        let now = &self.measurements;
        if !self.playback || now.busy || now.started.elapsed() < Duration::from_millis(150) {
            return;
        }
        let Some(take) = self.feed.state().take else { return };
        let part = self.part(&take);
        if now.part.as_ref() == Some(&part) {
            return;
        }
        (self.measurements.busy, self.measurements.started) = (true, Instant::now());
        let range = part.clone();
        let values = cx.background_executor().spawn(async move {
            let all = |timeline: &Timeline, range: Range<usize>| {
                std::array::from_fn(|channel| timeline.measure(channel, range.clone()))
            };
            if range.len() > LONG {
                return all(&take.timeline(), range);
            }
            // A copy, so that the reader does not wait.
            let frames = take.timeline().frames()[range].to_vec();
            let mut copy = Timeline::default();
            copy.add(&Batch { frames, ..Batch::default() });
            all(&copy, 0..copy.len())
        });
        cx.spawn(async move |this, cx| {
            let values = values.await;
            this.update(cx, |panel, cx| {
                let now = &mut panel.measurements;
                (now.part, now.values, now.busy) = (Some(part), values, false);
                cx.notify();
            })
        })
        .detach();
    }

    /// The samples that are selected, or else show.
    fn part(&self, take: &Take) -> Range<usize> {
        let total = take.timeline().len();
        match self.selection {
            Some((a, b)) => (a.min(b) as usize).min(total)..(a.max(b).ceil() as usize).min(total),
            None => self.view.range(total),
        }
    }

    /// The picture that is held. Only the Scope screen has the key for it.
    fn held(&self) -> Option<&Trace> {
        self.held.as_ref().filter(|_| self.screen == Screen::Scope)
    }

    /// Whether the recording shows.
    fn plays(&self, state: &State) -> bool {
        self.playback && state.take.is_some()
    }

    fn value(&self, state: &State, setting: Setting) -> i16 {
        state.value(setting).unwrap_or_else(|| match setting {
            Setting::Range(ch) => {
                let range = self.setup.inputs[ch as usize].range;
                RANGES.iter().position(|r| *r == range).unwrap_or(0) as i16
            }
            Setting::Offset(ch) => (self.setup.inputs[ch as usize].offset * 1000.0).round() as i16,
            Setting::Time => self.setup.time_ms as i16,
            Setting::Width => self.setup.width as i16,
            Setting::Position => self.setup.width as i16 / 2,
            Setting::Run => 1,
            _ => 0,
        })
    }

    /// Changes the Scope, or with the original firmware only what the window makes of its picture.
    fn set(&mut self, setting: Setting, value: i16, cx: &mut Context<Self>) {
        if self.feed.change(setting, value) {
            // The Scope answers.
        } else if self.feed.recording() {
            self.note = ("The knobs are locked while recording.".into(), true);
        } else {
            match setting {
                Setting::Range(ch) => {
                    self.setup.inputs[ch as usize].range = RANGES[value as usize];
                }
                Setting::Offset(ch) => {
                    self.setup.inputs[ch as usize].offset = value as f32 / 1000.0;
                }
                Setting::Time => self.setup.time_ms = value as u16,
                Setting::Width => self.setup.width = value as usize,
                _ => {}
            }
        }
        cx.notify();
    }

    fn turn(&mut self, knob: Knob, steps: i32, cx: &mut Context<Self>) {
        let state = self.feed.state();
        let (setting, width) = (knob.setting(), self.value(&state, Setting::Width));
        let value = self.value(&state, setting);
        let new = knob.turned(value, steps, width);
        if new != value {
            self.set(setting, new, cx);
        }
    }

    /// Takes what was typed, or says that it is not possible.
    fn enter_typed(&mut self, cx: &mut Context<Self>) {
        let width = self.value(&self.feed.state(), Setting::Width);
        let Some(menu) = &mut self.menu else { return };
        match menu.knob.typed(menu.typed.as_deref().unwrap_or_default(), width) {
            Some(value) => {
                let setting = menu.knob.setting();
                self.menu = None;
                self.set(setting, value, cx);
            }
            None => menu.wrong = true,
        }
        cx.notify();
    }

    fn menu_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        match event.keystroke.key.as_str() {
            "escape" => self.menu = None,
            "enter" if menu.typed.is_some() => return self.enter_typed(cx),
            "enter" => menu.typed = Some(String::new()),
            "backspace" => {
                menu.wrong = false;
                menu.typed.as_mut().map(String::pop);
            }
            _ => {
                let typed = event.keystroke.key_char.as_deref().unwrap_or_default();
                let now = menu.typed.as_ref().map_or(0, String::len);
                if !typed.is_empty() && !typed.contains(char::is_control) && now < 12 {
                    menu.wrong = false;
                    menu.typed.get_or_insert_default().push_str(typed);
                }
            }
        }
        cx.notify();
    }

    fn scroll(&mut self, knob: Knob, event: &ScrollEvent, cx: &mut Context<Self>) {
        let before = match self.scrolled {
            Some((last, part)) if last == knob && event.touch_phase != TouchPhase::Started => part,
            _ => 0.0,
        };
        let sum = before + notches(event.delta).y;
        self.scrolled = Some((knob, sum.fract()));
        if sum.trunc() != 0.0 {
            self.turn(knob, sum.trunc() as i32, cx);
        }
    }

    /// Does something with the view on the recording, if it shows.
    fn look(&mut self, change: impl FnOnce(&mut View, usize, bool), cx: &mut Context<Self>) {
        let state = self.feed.state();
        let Some(take) = state.take.as_ref().filter(|_| self.playback) else { return };
        let total = take.timeline().len();
        change(&mut self.view, total, self.running);
        cx.notify();
    }

    fn zoom(&mut self, factor: f64, cx: &mut Context<Self>) {
        self.look(|view, total, running| view.zoom(factor, 0.5, total, running), cx);
    }

    /// Moves by a part of the width.
    fn pan(&mut self, part: f64, cx: &mut Context<Self>) {
        self.look(|view, total, running| view.pan(view.part(total).1 * part, total, running), cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let mut by = notches(event.delta);
        // Some systems turn the wheel sideways themselves.
        if event.modifiers.shift && by.x == 0. {
            by = point(by.y, 0.);
        }
        if by.x != 0. {
            self.pan(-0.1 * by.x as f64, cx);
        }
        if by.y != 0. {
            let at = self.across(event.position.x);
            let factor = 0.8f64.powf(by.y as f64);
            self.look(|view, total, running| view.zoom(factor, at, total, running), cx);
        }
    }

    /// From 0 at the left of the lanes to 1 at the right.
    fn across(&self, x: Pixels) -> f64 {
        let plot = self.plot.get();
        (((x - plot.left()) / plot.size.width.max(px(1.))) as f64).clamp(0., 1.)
    }

    fn sample_at(&self, x: Pixels) -> f64 {
        let Some(take) = self.feed.state().take else { return 0. };
        let total = take.timeline().len();
        let (from, len) = self.view.part(total);
        (from + self.across(x) * len).min(total as f64)
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        let x = event.position.x;
        match &mut self.drag {
            None => {}
            Some(Drag::Knob { knob, from, turned }) => {
                let pixels = match knob {
                    Knob::Offset(_) | Knob::Level | Knob::FigureOffset(_) => 3.0,
                    Knob::Position | Knob::Brightness => 6.0,
                    _ => 14.0,
                };
                let now = ((*from - event.position.y) / px(pixels)) as i32;
                let (knob, steps) = (*knob, now - *turned);
                *turned = now;
                if steps != 0 {
                    self.turn(knob, steps, cx);
                }
            }
            Some(Drag::Pan { last, moved }) => {
                let by = (*last - x) / self.plot.get().size.width.max(px(1.));
                *moved |= by != 0.;
                *last = x;
                self.pan(by as f64, cx);
            }
            Some(Drag::Select(from)) => {
                let from = *from;
                self.selection = Some((from, self.sample_at(x)));
                cx.notify();
            }
            Some(Drag::Window) => {
                self.drag = None;
                window.start_window_move();
            }
        }
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        if let Some(Drag::Pan { moved: false, .. }) = self.drag.take() {
            self.selection = None;
            cx.notify();
        }
    }

    fn toggle_hold(&mut self, cx: &mut Context<Self>) {
        self.held = if self.held.is_some() { None } else { self.feed.state().trace };
        cx.notify();
    }

    /// Does work that can wait for the disk, away from the window. The note stays as it is if that
    /// gives None.
    fn save_with(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> io::Result<Option<String>> + Send + 'static,
    ) {
        let busy = self.saving.0.clone();
        let done = cx.background_executor().spawn(async move {
            let result = work();
            drop(busy);
            result
        });
        cx.spawn(async move |this, cx| {
            let (note, wrong) = match done.await {
                Ok(None) => return Ok(()),
                Ok(Some(note)) => (note, false),
                Err(e) => (e.to_string(), true),
            };
            this.update(cx, |panel, cx| {
                panel.note = (note.into(), wrong);
                cx.notify();
            })
        })
        .detach();
    }

    /// Saves the picture, or with a recording on the screen the part that is selected or shows.
    fn save(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        // One at a time, so that two do not choose the same name.
        static NAMES: Mutex<()> = Mutex::new(());
        let state = self.feed.state();
        let folder = self.folder.clone();
        if let Some(take) = state.take.clone().filter(|_| self.playback) {
            let part = self.part(&take);
            if part.is_empty() {
                self.note = ("There is nothing to save yet.".into(), true);
                return cx.notify();
            }
            return self.save_with(cx, move || {
                let _names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
                let (path, done) = take.save(part, new_file(&folder, "part", kind)?)?;
                Ok(Some(saved_note(&path, done)))
            });
        }
        let Some(trace) = self.held.clone().or(state.trace) else {
            self.note = ("There is no picture to save yet.".into(), true);
            return cx.notify();
        };
        let setup = trace.setup.unwrap_or(self.setup);
        self.save_with(cx, move || {
            let _names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
            let path = new_file(&folder, "picture", "csv")?;
            save(&path, &trace, &setup, false)?;
            let (torn, clipped) = (trace.torn as usize, clipped(&trace, &setup) as usize);
            Ok(Some(saved_note(&path, Done::Pictures(Recorded { pictures: 1, torn, clipped }))))
        });
    }

    fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        let (feed, folder, setup) = (self.feed.clone(), self.folder.clone(), self.setup);
        if self.feed.recording() {
            self.save_with(cx, move || {
                let Some(done) = feed.stop_recording() else { return Ok(None) };
                done.map(|(path, done)| Some(saved_note(&path, done)))
            });
        } else {
            self.save_with(cx, move || {
                feed.start_recording(|kind| new_file(&folder, "recording", kind), setup)?;
                Ok(Some(String::new()))
            });
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return self.menu_key(event, cx);
        }
        let shift = event.keystroke.modifiers.shift;
        match event.keystroke.key.as_str() {
            "tab" if shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "left" => self.pan(-0.1, cx),
            "right" => self.pan(0.1, cx),
            "+" | "=" => self.zoom(0.5, cx),
            "-" | "_" => self.zoom(2., cx),
            _ if event.is_held => {}
            "a" => self.look(|view, _, _| view.all(), cx),
            "escape" => {
                (self.selection, self.asking) = (None, None);
                cx.notify();
            }
            "v" => {
                self.playback = !self.playback;
                cx.notify();
            }
            "r" => self.toggle_recording(cx),
            "h" if self.screen == Screen::Scope && !self.plays(&self.feed.state()) => {
                self.toggle_hold(cx);
            }
            "s" if self.screen == Screen::Scope || self.playback => {
                self.save(if shift { "csv" } else { "wav" }, cx);
            }
            "o" if self.pictures() && !self.playback => {
                self.overlay = !self.overlay;
                cx.notify();
            }
            "1" | "2" | "3"
                if self.playback || self.pictures() || self.screen == Screen::Spectrum =>
            {
                let channel = event.keystroke.key.as_bytes()[0] - b'1';
                self.toggle_channel(channel as usize, cx);
            }
            _ => {}
        }
    }

    /// Whether the live picture shows, if not the recording: also beside the states and the settings.
    fn pictures(&self) -> bool {
        matches!(self.screen, Screen::Scope | Screen::State | Screen::Settings)
    }

    fn toggle_channel(&mut self, channel: usize, cx: &mut Context<Self>) {
        self.shown[channel] = !self.shown[channel];
        cx.notify();
    }

    /// The colour of a channel, or of one that is off.
    fn ink(&self, channel: usize) -> Hsla {
        if self.shown[channel] { channel_color(channel) } else { rgb(FAINT).into() }
    }

    fn knob(
        &self,
        state: &State,
        knob: Knob,
        name: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let width = self.value(state, Setting::Width);
        let value = self.value(state, knob.setting());
        let (turned, text) = (knob.place(value, width).clamp(0., 1.), knob.text(value, width));
        let menu_name = SharedString::from(name.clone());
        let panel = cx.entity().downgrade();
        let step = |by| {
            let panel = panel.clone();
            move |_: Option<&_>, _: &mut Window, cx: &mut App| {
                panel.update(cx, |panel, cx| panel.turn(knob, by, cx)).ok();
            }
        };
        div()
            .id(SharedString::from(name.clone()))
            .flex()
            .flex_col()
            .items_center()
            .p(px(2.))
            .rounded(px(8.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focusable()
            .tab_stop(true)
            .hover(|s| s.bg(rgb(0x222a31)))
            .focus_visible(|s| s.border_color(rgb(ORANGE)))
            .role(Role::SpinButton)
            .aria_label(name)
            .aria_value(text.clone())
            .on_a11y_action(AccessibleAction::Increment, step(1))
            .on_a11y_action(AccessibleAction::Decrement, step(-1))
            .cursor_ns_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |panel, event: &MouseDownEvent, _, _| {
                    panel.drag = Some(Drag::Knob { knob, from: event.position.y, turned: 0 });
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |panel, event: &MouseDownEvent, window, cx| {
                    let (name, at) = (menu_name.clone(), event.position);
                    panel.menu = Some(Menu { knob, name, at, typed: None, wrong: false });
                    // So that what is typed goes to the menu, and not to a knob.
                    window.focus(&panel.focus, cx);
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |panel, event: &ScrollEvent, _, cx| {
                // Not when it slides under the mouse while the controls scroll.
                let scrolling = |at: Instant| at.elapsed() < Duration::from_millis(400);
                if !panel.controls_scrolled.is_some_and(scrolling) {
                    panel.scroll(knob, event, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(move |panel, event: &KeyDownEvent, _, cx| {
                let steps = match event.keystroke.key.as_str() {
                    "up" | "right" => 1,
                    "down" | "left" => -1,
                    "pageup" => 10,
                    "pagedown" => -10,
                    _ => return,
                };
                panel.turn(knob, steps, cx);
                cx.stop_propagation();
            }))
            .child({
                let ink = match knob {
                    Knob::Range(ch) | Knob::Offset(ch) => self.ink(ch as usize),
                    Knob::FigureRange(ch) | Knob::FigureOffset(ch) => channel_color(ch as usize),
                    Knob::Level => {
                        self.ink(self.value(state, Setting::Source).clamp(0, 2) as usize)
                    }
                    _ => rgb(PRINT).into(),
                };
                let middle = matches!(
                    knob,
                    Knob::Offset(_) | Knob::FigureOffset(_) | Knob::Level | Knob::Position
                );
                let zero = if middle { 0.5 } else { 0. };
                let across = if knob.marks() > 0 { 46. } else { 30. };
                parts::knob(turned, zero, across, knob.marks(), ink)
            })
            .child(print(text, if knob.marks() > 0 { 15. } else { 13. }).mt(px(-4.)))
    }

    /// The menu of a knob, and behind it what closes it again.
    fn knob_menu(
        &self,
        state: &State,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let (knob, width) = (menu.knob, self.value(state, Setting::Width));
        let start = knob.start(width);
        let now = knob.text(self.value(state, knob.setting()), width);
        let item = |id: &'static str, text: String| {
            button(id, text.clone(), None)
                .px(px(9.))
                .py(px(5.))
                .rounded(px(5.))
                .hover(|s| s.bg(rgb(GROOVE)))
                .child(text)
        };
        let content = match &menu.typed {
            None => div()
                .flex()
                .flex_col()
                .child(item("reset", format!("Reset to {}", knob.text(start, width))).on_click(
                    cx.listener(move |panel, _, window, cx| {
                        panel.menu = None;
                        window.focus(&panel.focus, cx);
                        panel.set(knob.setting(), start, cx);
                    }),
                ))
                .child(item("type", "Type a value".into()).on_click(cx.listener(
                    |panel, _, window, cx| {
                        // The button had it, and is gone now.
                        window.focus(&panel.focus, cx);
                        if let Some(menu) = &mut panel.menu {
                            menu.typed = Some(String::new());
                        }
                        cx.notify();
                    },
                ))),
            Some(typed) => {
                let edge = if menu.wrong { ORANGE } else { FAINT };
                let caret = div().w(px(1.)).h(px(15.)).bg(rgb(PRINT));
                let old = typed.is_empty().then(|| div().text_color(rgb(FAINT)).child(now));
                let hint = if menu.wrong {
                    format!("Not possible. {}", knob.hint())
                } else {
                    knob.hint().into()
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .px(px(9.))
                    .pb(px(6.))
                    .child(
                        said("typed", format!("New value: {typed}"))
                            .flex()
                            .items_center()
                            .h(px(28.))
                            .px(px(8.))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(rgb(edge))
                            .bg(rgb(SHADE))
                            .text_size(px(14.))
                            .child(typed.clone())
                            .child(caret)
                            .children(old),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if menu.wrong { ORANGE } else { FAINT }))
                            .child(gpui::text!(id = "hint", hint)),
                    )
            }
        };
        const WIDE: f32 = 232.;
        let room = window.viewport_size() - size(px(WIDE + 12.), px(150.));
        let at = point(menu.at.x.min(room.width), menu.at.y.min(room.height));
        let close =
            |panel: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                panel.menu = None;
                cx.notify();
            };
        let behind = div()
            .id("behind the menu")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .on_mouse_down(MouseButton::Right, cx.listener(close));
        let sheet = div()
            .id("menu")
            .occlude()
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(px(WIDE))
            .p(px(5.))
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(GROOVE))
            .bg(rgb(0x222a31))
            .text_size(px(13.))
            .child(print(menu.name.clone(), 12.).px(px(9.)).py(px(4.)).text_color(rgb(FAINT)))
            .child(content);
        Some(div().absolute().inset_0().child(behind).child(sheet))
    }

    /// A row of choices with a mark at the active one, like a switch.
    fn switch<const N: usize, F: Fn(&mut Self, usize, &mut Context<Self>) + Clone + 'static>(
        &self,
        name: impl Into<SharedString>,
        choices: [(&'static str, bool); N],
        choose: F,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let name = name.into();
        let row = choices.into_iter().enumerate().map(|(i, (label, on))| {
            let choose = choose.clone();
            button(format!("{name} {label}"), format!("{name}: {label}"), on)
                .flex_1()
                .flex()
                .justify_center()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(5.))
                .text_size(px(12.5))
                .whitespace_nowrap()
                .text_color(rgb(FAINT))
                .hover(|s| s.text_color(rgb(PRINT)))
                .when(on, |s| {
                    s.bg(rgb(GROOVE)).text_color(rgb(PRINT)).font_weight(FontWeight::MEDIUM)
                })
                .child(label)
                .on_click(cx.listener(move |panel, _, _, cx| {
                    choose(panel, i, cx);
                    cx.notify();
                }))
        });
        div().flex().gap(px(1.)).p(px(2.)).rounded(px(7.)).bg(rgb(SHADE)).children(row)
    }

    /// A switch for one setting of the Scope.
    fn setting<const N: usize>(
        &self,
        state: &State,
        name: impl Into<SharedString>,
        setting: Setting,
        choices: [(&'static str, i16); N],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let now = self.value(state, setting);
        let choose = move |panel: &mut Self, i: usize, cx: &mut Context<Self>| {
            panel.set(setting, choices[i].1, cx);
        };
        self.switch(name, choices.map(|(label, value)| (label, value == now)), choose, cx)
    }

    /// The channels, to show or hide them.
    fn jacks(&self, cx: &mut Context<Self>) -> gpui::Div {
        let jacks = (0..CHANNELS).map(|ch| {
            let (number, on) = (ch + 1, self.shown[ch]);
            div().flex_1().flex().justify_center().child(
                button(format!("jack {number}"), format!("Show channel {number}"), on)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(6.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(rgb(0x222a31)))
                    .text_color(if on { rgb(PRINT) } else { rgb(FAINT) })
                    .tooltip(tip(format!("Show or hide this channel ({number})")))
                    .child(parts::jack(on.then(|| channel_color(ch))))
                    .child(print(INPUTS[ch], 13.))
                    .on_click(cx.listener(move |panel, _, _, cx| panel.toggle_channel(ch, cx))),
            )
        });
        div().flex().pl(px(NAMES)).children(jacks)
    }

    fn coupling(&self, state: &State, cx: &mut Context<Self>) -> gpui::Div {
        let switches: Vec<_> = (0..CHANNELS as u8)
            .map(|ch| {
                let name = format!("Coupling of channel {}", ch + 1);
                let choices = [("DC", 0), ("AC", 1)];
                self.setting(state, name, Setting::Coupling(ch), choices, cx).flex_1()
            })
            .collect();
        row("Coupling").child(div().flex_1().flex().gap(px(6.)).children(switches))
    }

    /// Jack, range, offset and coupling of each channel, for the scope or the Lissajous figure.
    fn inputs(
        &self,
        state: &State,
        figure: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let heads = if figure { self.figure_heads(state) } else { self.jacks(cx) };
        // The figure has only two of them.
        let axes = self.axes(state);
        let unused = |ch: u8| figure && !axes.contains(&(ch as usize));
        let mut knobs = |name: &'static str, knob: fn(u8) -> Knob| {
            let knobs: Vec<_> = (0..CHANNELS as u8)
                .map(|ch| {
                    let knob =
                        self.knob(state, knob(ch), format!("{name} of channel {}", ch + 1), cx);
                    let place = div().flex_1().flex().justify_center().child(knob);
                    place.when(unused(ch), |s| s.opacity(0.4))
                })
                .collect();
            row(name).children(knobs)
        };
        let (ranges, offsets) = if figure {
            (knobs("Range", Knob::FigureRange), knobs("Offset", Knob::FigureOffset))
        } else {
            (knobs("Range", Knob::Range), knobs("Offset", Knob::Offset))
        };
        let coupling = (!state.original).then(|| self.coupling(state, cx));
        section().gap(px(4.)).child(heads).child(ranges).child(offsets).children(coupling)
    }

    fn time(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let widths = [("x1", 128), ("x2", 256), ("x4", 512)];
        let width = self.setting(state, "Width", Setting::Width, widths, cx);
        let view = self.switch(
            "View",
            [("Split", !self.overlay), ("Overlay", self.overlay)],
            |panel, i, _| panel.overlay = i == 1,
            cx,
        );
        self.time_and(state, Knob::Time, [("Width", width), ("View", view)], cx)
    }

    /// The large knob for the time, with two switches beside it.
    fn time_and(
        &self,
        state: &State,
        knob: Knob,
        switches: [(&'static str, gpui::Div); 2],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let switches = switches.map(|(name, switch)| {
            div().flex().flex_col().gap(px(4.)).child(print(name, 12.5)).child(switch)
        });
        section()
            .flex_row()
            .items_center()
            .gap(px(18.))
            .text_color(rgb(FAINT))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(print("Time", 12.5))
                    .text_color(rgb(FAINT))
                    .child(div().text_color(rgb(PRINT)).child(self.knob(
                        state,
                        knob,
                        "Time".into(),
                        cx,
                    ))),
            )
            .child(div().flex_1().flex().flex_col().gap(px(10.)).children(switches))
    }

    fn trigger(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mode = [("Auto", 0), ("Normal", 1), ("Single", 2)];
        let edge = [("Rising", 0), ("Falling", 1), ("Both", 2)];
        let source = [("CH 1", 0), ("CH 2", 1), ("CH 3", 2)];
        let mode = self.setting(state, "Trigger mode", Setting::Mode, mode, cx);
        let edge = self.setting(state, "Trigger edge", Setting::Edge, edge, cx);
        let source = self.setting(state, "Trigger source", Setting::Source, source, cx);
        let knobs = [("Level", Knob::Level), ("Position", Knob::Position)].map(|(name, knob)| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .child(print(name, 12.5).w(px(NAMES)).text_color(rgb(FAINT)))
                .child(self.knob(state, knob, format!("Trigger {}", name.to_lowercase()), cx))
        });
        section()
            .gap(px(6.))
            .child(print("Trigger", 13.).font_weight(FontWeight::MEDIUM).pb(px(2.)))
            .child(row("Mode").child(mode.flex_1()))
            .child(row("Edge").child(edge.flex_1()))
            .child(row("Source").child(source.flex_1()))
            .child(div().flex().pt(px(2.)).children(knobs))
    }

    /// What the screen of the Scope itself shows.
    fn on_the_scope(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = match self.value(state, Setting::Show) {
            0 => self.value(state, Setting::Channel),
            pair => pair + 2,
        };
        let mut i = -1;
        let choices = ["1", "2", "3", "1+2", "1+3", "2+3"].map(|label| {
            i += 1;
            (label, i == now)
        });
        let switch = self.switch(
            "On the Scope",
            choices,
            |panel, i, cx| {
                if i < CHANNELS {
                    panel.set(Setting::Channel, i as i16, cx);
                    panel.set(Setting::Show, 0, cx);
                } else {
                    panel.set(Setting::Show, i as i16 - 2, cx);
                }
            },
            cx,
        );
        let measure = [("Min", 0), ("Max", 1), ("Avg", 2), ("Pp", 3), ("RMS", 4)];
        let measure = self.setting(state, "Measurement", Setting::Measure, measure, cx);
        let grid = [("Off", 0), ("Cross", 1), ("Dots", 2), ("On", 3)];
        let grid = self.setting(state, "Grid on the Scope", Setting::Grid, grid, cx);
        section()
            .gap(px(6.))
            .child(print("Display of the Scope", 13.).font_weight(FontWeight::MEDIUM).pb(px(2.)))
            .child(row("Shows").child(switch.flex_1()))
            .child(row("Measures").child(measure.flex_1()))
            .child(row("Grid").child(grid.flex_1()))
    }

    /// The record key and what goes with it.
    fn transport(&self, state: &State, cx: &mut Context<Self>) -> gpui::Div {
        let on = state.recording.is_some();
        let status = match state.recording {
            None => "Record".into(),
            Some(Progress::Pictures(seconds, pictures)) => {
                format!("Stop   {}:{:02}   {pictures} pictures", seconds / 60, seconds % 60)
            }
            Some(Progress::Samples(samples)) => {
                let tenths = (samples as f64 / SAMPLE_RATE * 10.) as u64;
                format!("Stop   {}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
            }
        };
        let (face, text) = if on { (RED, 0xffffff) } else { (0x28313a, PRINT) };
        let record = button("record", "Record", on)
            .h(px(42.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .rounded(px(8.))
            .bg(rgb(face))
            .text_color(rgb(text))
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .hover(|s| s.opacity(0.9))
            .active(|s| s.opacity(0.75))
            .tooltip(tip(if on { "Stop recording (R)" } else { "Record all channels (R)" }))
            .child(if on {
                div().size(px(10.)).rounded(px(2.)).bg(gpui::white())
            } else {
                div().size(px(11.)).rounded_full().bg(rgb(RED))
            })
            .child(gpui::text!(id = "status", status))
            .when(!on && !state.connected(), |s| s.opacity(0.5))
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_recording(cx)));
        // These are about the live view. The recording has its own below it.
        let plays = self.plays(state);
        let run = match self.screen {
            _ if state.original || plays => None,
            Screen::Scope => Some(Setting::Run),
            Screen::Lissajous => Some(Setting::LissajousRun),
            Screen::Spectrum => Some(Setting::SpectrumRun),
            _ => None,
        };
        let run = run.map(|setting| {
            self.setting(state, "Scope", setting, [("Run", 1), ("Stop", 0)], cx)
                .flex_1()
                .when(!state.connected(), |s| s.opacity(0.5))
        });
        let nothing = self.held.is_none() && state.trace.is_none();
        let keys = match self.screen {
            _ if plays => Vec::new(),
            Screen::Scope => vec![
                small_key("Hold", "Hold the picture", Some(self.held.is_some()))
                    .when(nothing, |s| s.opacity(0.5))
                    .when(state.original, |s| s.flex_1())
                    .tooltip(tip("Keep this picture in the window (H)"))
                    .on_click(cx.listener(|p, _, _, cx| p.toggle_hold(cx))),
                small_key("Save", "Save picture", None)
                    .when(nothing, |s| s.opacity(0.5))
                    .when(state.original, |s| s.flex_1())
                    .tooltip(tip("Save the picture (S)"))
                    .on_click(cx.listener(|p, _, _, cx| p.save("wav", cx))),
            ],
            Screen::Voltmeter => vec![
                small_key("Reset min and max", "Reset the lowest and the highest", None)
                    .flex_1()
                    .on_click(cx.listener(|p, _, _, _| p.feed.ask(Job::ResetVoltmeter))),
            ],
            _ => Vec::new(),
        };
        let second = run.is_some() || !keys.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(18.))
            .pt(px(10.))
            .pb(px(12.))
            .child(record)
            .when(second, |s| s.child(div().flex().gap(px(8.)).children(run).children(keys)))
    }

    /// Below the recording, which gets the whole width. Record is where it is beside the live screens.
    fn bar(&self, state: &State, take: &Take, cx: &mut Context<Self>) -> gpui::Div {
        let some = !take.timeline().is_empty();
        div()
            .flex()
            .flex_none()
            .items_center()
            .pl(px(16.))
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(EDGE))
            .child(self.jacks(cx).w(px(216.)).pl_0())
            .child(div().flex_1())
            .children(some.then(|| self.tools(cx)))
            .child(self.transport(state, cx).w(px(SIDE)))
    }

    fn controls(&self, state: &State, cx: &mut Context<Self>) -> gpui::Div {
        let hint = state.original.then(|| {
            section().text_size(px(12.5)).text_color(rgb(FAINT)).child(
                "The Scope does not send its settings. Turn these knobs to the same Range, \
                 Offset and Time.",
            )
        });
        let controls = if self.screen == Screen::Scope {
            let mut controls = vec![
                self.inputs(state, false, cx).into_any_element(),
                self.time(state, cx).into_any_element(),
            ];
            if !state.original {
                controls.push(self.trigger(state, cx).into_any_element());
                controls.push(self.on_the_scope(state, cx).into_any_element());
            }
            controls
        } else {
            self.view_controls(state, cx)
        };
        div()
            .w(px(SIDE))
            .flex_none()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(PANEL))
            .border_l_1()
            .border_color(rgb(EDGE))
            // This line goes from side to side.
            .child(self.transport(state, cx).border_t_1().border_color(rgb(EDGE)))
            .child(
                div()
                    .id("controls")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .on_scroll(cx.listener(|panel, _: &ScrollEvent, _, _| {
                        panel.controls_scrolled = Some(Instant::now());
                    }))
                    .when(!state.connected(), |s| s.opacity(0.5))
                    .flex()
                    .flex_col()
                    .children(controls)
                    .children(hint),
            )
    }

    fn measurements(&self, state: &State, wide: bool) -> gpui::Div {
        const HEAD: [&str; 6] = ["Vmin", "Vmax", "Vavg", "Vpp", "Vrms", "Freq"];
        let plays = self.plays(state);
        let of = match (plays, self.selection.is_some()) {
            (false, _) => "Picture",
            (true, false) => "In view",
            (true, true) => "Selection",
        };
        let trace = self.held().or(state.trace.as_ref());
        let rows = (0..CHANNELS).filter(|ch| self.shown[*ch]).map(|ch| {
            let measured = if plays {
                self.measurements.values[ch]
            } else {
                trace.map(|t| Measured::new(t, ch, &t.setup.unwrap_or(self.setup)))
            };
            let cells = measured.map_or(["-"; 6].map(str::to_owned), |m| {
                let volts = |v: Option<f32>| volts(v, m.clipped, 2);
                [
                    volts(Some(m.min)),
                    volts(Some(m.max)),
                    volts(m.mean),
                    volts(Some(m.peak_to_peak)),
                    volts(m.rms),
                    m.frequency.map_or("-".into(), |f| format!("{f:.1} Hz")),
                ]
            });
            (ch, cells)
        });
        table(of, HEAD, rows, wide)
    }

    /// The live picture.
    fn live(&self, state: &State) -> impl IntoElement + use<> {
        let trace = self.held().or(state.trace.as_ref()).cloned();
        let setup = trace.as_ref().and_then(|trace| trace.setup).unwrap_or(self.setup);
        // Of the Scope as it is set now, so not with an older picture.
        let trigger = state.value(Setting::Level).filter(|_| self.held().is_none()).map(|level| {
            let width = self.value(state, Setting::Width).max(1) as f32;
            let position = self.value(state, Setting::Position) as f32;
            screen::Trigger {
                channel: self.value(state, Setting::Source).clamp(0, 2) as usize,
                volts: level as f32 / 1000.,
                column: position / width * setup.width as f32,
            }
        });
        let (shown, overlay) = (self.shown, self.overlay);
        screen::paint(screen::Screen { trace, setup, shown, overlay, trigger })
    }

    /// The recording.
    fn lanes(&self, take: &Take, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let lanes = recording::Lanes {
            take: take.clone(),
            view: self.view,
            running: self.running,
            shown: self.shown,
            selection: self.selection,
            mouse: self.mouse,
            plot: self.plot.clone(),
        };
        let panning = matches!(self.drag, Some(Drag::Pan { .. }));
        let seconds = take.timeline().seconds();
        said("recording", format!("Recording of {}", duration(seconds)))
            .size_full()
            .cursor(if panning { CursorStyle::ClosedHand } else { CursorStyle::Crosshair })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|panel, event: &MouseDownEvent, _, cx| {
                    let x = event.position.x;
                    panel.drag = Some(if event.modifiers.shift {
                        panel.selection = None;
                        Drag::Select(panel.sample_at(x))
                    } else {
                        Drag::Pan { last: x, moved: false }
                    });
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|panel, event: &MouseMoveEvent, _, cx| {
                panel.mouse = Some(event.position);
                cx.notify();
            }))
            .on_hover(cx.listener(|panel, over: &bool, _, cx| {
                if !over {
                    panel.mouse = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|panel, event: &ScrollEvent, _, cx| panel.wheel(event, cx)))
            .on_pinch(cx.listener(|panel, event: &PinchEvent, _, cx| {
                let (at, factor) = (panel.across(event.position.x), 1. / (1. + event.delta as f64));
                panel.look(|view, total, running| view.zoom(factor, at, total, running), cx);
            }))
            .child(recording::paint(lanes))
    }

    /// How much of the recording shows, and how to select a part.
    fn about(&self, take: &Take) -> [String; 2] {
        let total = take.timeline().len();
        let seconds = |samples: f64| duration(samples / SAMPLE_RATE);
        let hint = match self.selection {
            Some(_) => "Click or Esc to let go",
            None => "Shift and drag to select a part",
        };
        let about = match self.selection {
            Some((a, b)) => format!("{} selected", seconds((a - b).abs())),
            None => match self.view.part(total).1.min(total as f64) {
                shown if shown < total as f64 => {
                    format!("{} of {} in view", seconds(shown), seconds(total as f64))
                }
                all => seconds(all),
            },
        };
        [about, hint.into()]
    }

    /// Keys for the view on the recording and for its files.
    fn tools(&self, cx: &mut Context<Self>) -> gpui::Div {
        let key =
            |label, name, tooltip: &'static str| small_key(label, name, None).tooltip(tip(tooltip));
        div()
            .flex()
            .flex_none()
            .gap(px(6.))
            .child(
                key("\u{2212}", "Zoom out", "Zoom out (-)")
                    .on_click(cx.listener(|p, _, _, cx| p.zoom(2., cx))),
            )
            .child(
                key("+", "Zoom in", "Zoom in (+)")
                    .on_click(cx.listener(|p, _, _, cx| p.zoom(0.5, cx))),
            )
            .child(
                key("All", "Show all", "Show the whole recording (A)")
                    .on_click(cx.listener(|p, _, _, cx| p.look(|view, _, _| view.all(), cx))),
            )
            .child(div().w(px(8.)))
            .child(
                key(
                    "Save .wav",
                    "Save this part as .wav",
                    "Save what is selected, or else in view (S)",
                )
                .on_click(cx.listener(|p, _, _, cx| p.save("wav", cx))),
            )
            .child(
                key(
                    "Save .csv",
                    "Save this part as .csv",
                    "Save what is selected, or else in view (Shift+S)",
                )
                .on_click(cx.listener(|p, _, _, cx| p.save("csv", cx))),
            )
    }

    /// Name, connection and a switch between live and the recording, in the place of the title bar.
    fn title_bar(
        &self,
        state: &State,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let plays = self.plays(state);
        let views = self.switch(
            "Show",
            [("Live", !plays), ("Recording", plays)],
            |panel, i, _| panel.playback = i == 1,
            cx,
        );
        frame::title_bar()
            .child(
                frame::handle(cx)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(frame::before_title(window)))
                    .child(print("Labor Scope", 15.).font_weight(FontWeight::MEDIUM).pr(px(12.)))
                    .child(parts::led(state.connected().then_some(ORANGE)))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(FAINT))
                            .child(gpui::text!(id = "link", state.link_name())),
                    ),
            )
            .child(
                div()
                    .id("views")
                    .px(px(12.))
                    .tooltip(tip("Switch between live and the recording (V)"))
                    .child(views.w(px(180.))),
            )
            // As wide as the other side, so that the switch is in the middle.
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .child(frame::handle(cx).flex_1().h_full())
                    .children(frame::buttons(window)),
            )
    }
}

impl Drop for Panel {
    /// The window can close during a recording, or while a file is being written.
    fn drop(&mut self) {
        self.feed.stop_recording();
        self.saving.0 = None;
        for () in &self.saving.1 {}
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.feed.state();
        let take = state.take.clone().filter(|_| self.playback);
        // Over the screen only when there is nothing to see on it.
        let setup = Setup {
            time_ms: self.value(&state, Setting::Time).max(1) as u16,
            width: self.value(&state, Setting::Width).max(1) as usize,
            ..self.setup
        };
        let plays = take.is_some();
        let nothing = take.as_ref().is_some_and(|take| take.timeline().is_empty());
        // The other screens do not need the picture of the Scope.
        let quiet = state.connected() && (plays || !self.pictures()) || self.held().is_some();
        let message = match state.message(&setup).filter(|_| !quiet) {
            None if nothing && state.recording.is_none() => Some(if state.original {
                "The original firmware records to a .csv file, which cannot be shown here.".into()
            } else {
                "Nothing recorded yet. Press Record, or R.".into()
            }),
            message => message,
        };
        let empty = nothing
            || !plays
                && if self.pictures() {
                    self.held().is_none() && state.trace.is_none()
                } else {
                    state.readings.is_none()
                };
        let (message, hint) = if empty { (message, None) } else { (None, message) };
        let message = message.map(over_screen);
        let gaps = take.as_ref().and_then(|take| missing(&take.timeline()));
        let wrong = self.note.1 || hint.is_some() || gaps.is_some();
        let hint = hint.map(|text| text.trim_end_matches('.').to_owned());
        let notes = [hint, gaps, Some(self.note.0.to_string())];
        let notes: Vec<_> = notes.into_iter().flatten().filter(|note| !note.is_empty()).collect();

        let content = match &take {
            Some(_) if nothing => div().into_any_element(),
            Some(take) => self.lanes(take, cx).into_any_element(),
            None if self.pictures() => self.live(&state).into_any_element(),
            None => self.view(&state, window, cx),
        };
        let wide = window.viewport_size().width >= px(2100.);
        let table = match self.screen {
            _ if plays || self.pictures() => Some(self.measurements(&state, wide)),
            Screen::Spectrum => self.peaks(&state, wide),
            _ => None,
        };
        let about = take.as_ref().filter(|_| !nothing).map(|take| self.about(take));
        let screen = div()
            .relative()
            .flex_1()
            .min_h_0()
            .rounded(px(8.))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(INK))
            .child(content)
            .children(message);
        let body =
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .when(plays, |s| s.flex_col())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .px(px(16.))
                        .pt(px(2.))
                        // The screens of the Scope have nothing to do with the recording.
                        .children((!plays).then(|| self.tabs(&state, cx)))
                        .child(screen)
                        .children(table)
                        .child(
                            div()
                                // In the margin below the picture, which so never jumps.
                                .mt(px(-12.))
                                .min_h(px(24.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .text_size(px(12.5))
                                .text_color(rgb(FAINT))
                                .children(about.map(|[about, hint]| {
                                    div()
                                        .flex()
                                        .flex_none()
                                        .gap(px(12.))
                                        .child(div().text_color(rgb(PRINT)).child(gpui::text!(
                                            id = "part",
                                            SharedString::from(about)
                                        )))
                                        .child(hint)
                                }))
                                .child(
                                    div()
                                        .min_w_0()
                                        .when(wrong, |s| s.text_color(rgb(ORANGE)))
                                        .child(gpui::text!(id = "note", notes.join(". "))),
                                ),
                        ),
                )
                .child(match &take {
                    Some(take) => self.bar(&state, take, cx),
                    None => self.controls(&state, cx),
                });
        let root = div()
            .id("labor-scope")
            .role(Role::Application)
            .aria_label("Labor Scope")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::mouse_moved))
            .on_mouse_up(MouseButton::Left, cx.listener(|panel, _, _, cx| panel.mouse_up(cx)))
            .size_full()
            .font_family(FONT)
            // Numbers that change stay in their place.
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .text_color(rgb(PRINT))
            .bg(rgb(GROUND))
            .flex()
            .flex_col()
            .child(self.title_bar(&state, window, cx))
            .child(body)
            .children(self.knob_menu(&state, window, cx));
        frame::around(root, window)
    }
}

/// Values of the channels that show, with their names above them. In a `wide` window the channels are
/// beside each other, so that the numbers of one stay together.
fn table<const N: usize>(
    of: &'static str,
    head: [&'static str; N],
    rows: impl Iterator<Item = (usize, [String; N])>,
    wide: bool,
) -> gpui::Div {
    if wide {
        let channels =
            rows.map(|row| table(of, head, std::iter::once(row), false).flex_1().max_w(px(1240.)));
        return div().flex().flex_none().gap(px(32.)).children(channels);
    }
    let rows = rows.map(|(ch, cells)| {
        let spoken = head.iter().zip(&cells).map(|(name, value)| format!(", {name} {value}"));
        let spoken = format!("{}{}", INPUTS[ch], spoken.collect::<String>());
        let cell = |text| div().flex_1().text_right().child(SharedString::from(text));
        said(("channel", ch), spoken)
            .flex()
            .items_center()
            .h(px(28.))
            .border_t_1()
            .border_color(rgb(EDGE))
            .child(
                div()
                    .w(px(72.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(div().w(px(12.)).h(px(3.)).rounded_full().bg(channel_color(ch)))
                    .child(INPUTS[ch]),
            )
            .children(cells.map(cell))
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .text_size(px(14.))
        .child(
            div()
                .flex()
                .pb(px(5.))
                .text_size(px(12.5))
                .text_color(rgb(FAINT))
                .child(div().w(px(72.)).child(of))
                .children(head.map(|name| div().flex_1().text_right().child(name))),
        )
        .children(rows)
}

fn over_screen(message: SharedString) -> gpui::Div {
    div().absolute().inset_0().flex().flex_col().gap(px(12.)).items_center().justify_center().child(
        div()
            .max_w(px(420.))
            .px(px(20.))
            .py(px(14.))
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .text_size(px(15.))
            .text_center()
            .child(gpui::text!(id = "message", message)),
    )
}

/// White text on the panel.
fn print(text: impl Into<SharedString>, points: f32) -> gpui::Div {
    div().text_size(px(points)).whitespace_nowrap().child(text.into())
}

/// A part of the controls, below a line.
fn section() -> gpui::Div {
    div().flex().flex_none().flex_col().mx(px(18.)).py(px(10.)).border_t_1().border_color(rgb(EDGE))
}

/// Controls with their name before them.
fn row(name: &'static str) -> gpui::Div {
    let name = print(name, 12.5).w(px(NAMES)).flex_none().text_color(rgb(FAINT));
    div().flex().items_center().child(name)
}

/// Anything that can be pressed, by mouse, keyboard or screen reader.
fn button(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    on: impl Into<Option<bool>>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(name)
        .when_some(on.into(), |s, on| s.aria_toggled(on.into()))
        .cursor_pointer()
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(rgb(ORANGE)))
}

fn small_key(
    label: &'static str,
    name: &'static str,
    on: Option<bool>,
) -> gpui::Stateful<gpui::Div> {
    numbered_key(label, label, name, on)
}

/// The same with an `id` of its own, for a label that is there more than once.
fn numbered_key(
    id: impl Into<SharedString>,
    label: &'static str,
    name: impl Into<SharedString>,
    on: Option<bool>,
) -> gpui::Stateful<gpui::Div> {
    button(id, name, on)
        .flex()
        .justify_center()
        .px(px(11.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(rgb(0x28313a))
        .text_size(px(12.5))
        .whitespace_nowrap()
        .hover(|s| s.bg(rgb(GROOVE)))
        .active(|s| s.opacity(0.7))
        .when(on == Some(true), |s| s.bg(rgb(ORANGE)).text_color(rgb(PANEL)))
        .child(label)
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pt(px(8.)).pl(px(8.)).font_family(FONT).child(
            div()
                .px(px(9.))
                .py(px(5.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(GROOVE))
                .bg(rgb(0x222a31))
                .text_color(rgb(PRINT))
                .text_size(px(12.5))
                .child(self.0.clone()),
        )
    }
}

/// An explanation with the key that does the same.
fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

/// Text that a screen reader can find.
fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div().id(id.into()).role(Role::Label).aria_label(text)
}

/// One notch of a wheel is one step, whatever Windows makes of it in lines. A wheel that sends
/// parts of a notch gives parts of 3 lines, unless the user changed that number.
fn notches(delta: ScrollDelta) -> Point<f32> {
    let line = |lines: f32| if lines.abs() < 1.0 { lines / 3.0 } else { lines.clamp(-1.0, 1.0) };
    match delta {
        ScrollDelta::Lines(lines) => point(line(lines.x), line(lines.y)),
        ScrollDelta::Pixels(pixels) => point(pixels.x / px(20.), pixels.y / px(20.)),
    }
}

/// What is not in a recording.
fn missing(timeline: &Timeline) -> Option<String> {
    let lost = timeline.gaps.iter().filter_map(|gap| gap.lost).sum();
    let gaps = timeline.gaps.iter().filter(|gap| gap.lost.is_none()).count();
    gaps_note(lost, gaps)
}

fn gaps_note(lost: u64, gaps: usize) -> Option<String> {
    let lost = (lost > 0)
        .then(|| format!("{lost} samples are missing, as the computer was too busy to fetch them"));
    let gaps = (gaps > 0).then(|| {
        let places = if gaps == 1 { "1 place".into() } else { format!("{gaps} places") };
        format!("The Scope missed samples in {places}, as it does when it saves a file")
    });
    let notes: Vec<_> = lost.into_iter().chain(gaps).collect();
    (!notes.is_empty()).then(|| notes.join(". "))
}

fn saved_note(path: &Path, done: Done) -> String {
    let mut note = format!("Saved {}", path.display());
    match done {
        Done::Pictures(Recorded { pictures, torn, clipped }) => {
            if torn > 0 {
                note += &format!(". {torn} of {pictures} changed while they were read");
            }
            if clipped > 0 {
                note += &format!(". {clipped} of {pictures} over the range: choose a larger one");
            }
        }
        Done::Samples(Taped { lost, gaps, .. }) => {
            note += &gaps_note(lost, gaps).map(|gaps| format!(". {gaps}")).unwrap_or_default();
        }
    }
    note
}

/// The first free name in the folder.
fn new_file(folder: &Path, kind: &str, extension: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let mut names = (1..).map(|n| folder.join(format!("{kind} {n}.{extension}")));
    Ok(names.find(|path| !path.exists()).expect("the numbers do not run out"))
}

/// Without a terminal, as after a double click, Windows opens one just for this program. It would stay
/// behind the window, and end the program when it closes.
#[cfg(windows)]
fn leave_own_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut users = [0; 2];
    // SAFETY: the list has room for as many as it says. Nothing here keeps a handle of the console.
    unsafe {
        if GetConsoleProcessList(users.as_mut_ptr(), users.len() as u32) == 1 {
            FreeConsole();
        }
    }
}

/// Opens the window and waits until it is closed. Files go to `folder`.
pub fn run(connection: Connection, setup: Setup, folder: Option<PathBuf>) -> io::Result<()> {
    let folder = folder
        .or_else(|| Some(dirs::document_dir()?.join("Labor Scope")))
        .ok_or_else(|| io::Error::other("No Documents folder found. Use --folder."))?;
    #[cfg(windows)]
    leave_own_console();
    let failed = Rc::new(RefCell::new(None));
    let failure = failed.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        // High enough for all controls of the Scope screen, if the screen of the computer is.
        let high = cx.primary_display().map_or(px(800.), |d| d.bounds().size.height - px(80.));
        let opens = size(px(1240.), high.clamp(px(560.), px(900.)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, opens, cx)),
            window_min_size: Some(size(px(900.), px(560.))),
            titlebar: Some(frame::options()),
            // Only Linux asks this. The title bar of some desktops is light.
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some("labor-scope".into()),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            let panel = cx.new(|cx| Panel::new(connection, setup, folder, cx));
            let focus = panel.read(cx).focus.clone();
            window.focus(&focus, cx);
            // What had it can be gone, such as a tab once the recording shows. The keys go on.
            panel.update(cx, |_, cx| {
                cx.on_focus_lost(window, |panel, window, cx| window.focus(&panel.focus, cx))
                    .detach();
            });
            panel
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                *failure.borrow_mut() = Some(io::Error::other(e.to_string()));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
    failed.take().map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_go_step_by_step() {
        let time = |value, steps| Knob::Time.turned(value, steps, 512);
        assert_eq!([time(5, 1), time(5, -1), time(1, -3), time(2000, 9)], [10, 2, 1, 2000]);
        // Fine Time on the Scope gives any value between.
        assert_eq!([time(7, 1), time(7, -1), time(7, 2), time(1999, 1)], [10, 5, 20, 2000]);
        assert_eq!(Knob::Level.turned(19_950, 1, 512), 20_000);
        assert_eq!(Knob::Offset(0).turned(-20_000, -1, 512), -20_000);
        assert_eq!(Knob::Position.turned(60, 1, 128), 64);

        assert_eq!([1, 2000].map(|time| Knob::Time.place(time, 512)), [0., 1.]);
        let places = [5, 7, 10].map(|time| Knob::Time.place(time, 512));
        assert!(places[0] < places[1] && places[1] < places[2], "{places:?}");
        assert_eq!(Knob::Level.place(0, 512), 0.5);

        let figure = |value, steps| Knob::FigureTime.turned(value, steps, 512);
        assert_eq!([figure(10, 2), figure(60, 1), figure(8000, 1)], [52, 104, 8000]);
        for time in FIGURE_TIMES {
            let (count, span) = scope_meters::lissajous::points_for(time);
            assert_eq!(
                scope_meters::lissajous::time(count, span) as i16,
                time,
                "or the knob gets stuck"
            );
        }
        assert_eq!([Knob::Top.turned(1, -1, 512), Knob::Top.turned(9, 3, 512)], [1, 10]);
        assert_eq!(Knob::Brightness.turned(98, 1, 512), 100);
        assert_eq!([1, 10].map(|top| Knob::Top.place(top, 512)), [0., 1.]);

        let text = |knob: Knob, value| knob.text(value, 512);
        assert_eq!((text(Knob::Dim, 0), text(Knob::ScreenSaver, 4)), ("Off".into(), "2m".into()));
        assert_eq!(text(Knob::Level, -50), "-0.05 V");
        assert_eq!(text(Knob::Offset(1), 1500), "1.5 V");
        assert_eq!(
            (text(Knob::Range(0), 6), text(Knob::Range(0), 0)),
            ("200 mV".into(), "5 V".into())
        );
        assert_eq!(
            (text(Knob::Time, 1999), text(Knob::Position, 256)),
            ("1999 ms".into(), "50%".into())
        );
    }

    #[test]
    fn takes_only_values_that_the_knob_can_have() {
        let typed = |knob: Knob, text| knob.typed(text, 512);
        assert_eq!(typed(Knob::Offset(0), "1.25"), Some(1250));
        assert_eq!(typed(Knob::Offset(0), " -1,5 V "), Some(-1500), "also with a comma");
        assert_eq!(typed(Knob::Level, "300 mV"), Some(300));
        assert_eq!(typed(Knob::Range(2), "0.5"), Some(5));
        assert_eq!(typed(Knob::Range(2), "200mv"), Some(6));
        assert_eq!(typed(Knob::Time, "50 ms"), Some(50));
        assert_eq!(typed(Knob::Time, "2s"), Some(2000));
        assert_eq!(typed(Knob::Position, "25%"), Some(128));
        assert_eq!(Knob::Position.typed("100", 128), Some(128));
        for (knob, wrong) in [
            (Knob::Offset(0), "20.1"),
            (Knob::Offset(0), "nan"),
            (Knob::Level, ""),
            (Knob::Range(0), "7"),
            (Knob::Time, "0"),
            (Knob::Time, "2001"),
            (Knob::Time, "1.5"),
            (Knob::Position, "101"),
            (Knob::Position, "-1"),
            (Knob::Position, "abc"),
            (Knob::FigureTime, "9"),
            (Knob::FigureTime, "9s"),
            (Knob::Top, "0"),
            (Knob::Top, "11"),
            (Knob::Brightness, "101"),
            (Knob::Dim, "3m"),
        ] {
            assert_eq!(typed(knob, wrong), None, "{knob:?} {wrong}");
        }
        assert_eq!(typed(Knob::FigureRange(1), "0.5"), Some(5));
        assert_eq!(typed(Knob::FigureTime, "2s"), Some(2000));
        assert_eq!((typed(Knob::Top, "5 V"), typed(Knob::Brightness, "40%")), (Some(5), Some(40)));
        assert_eq!((typed(Knob::Dim, "Off"), typed(Knob::ScreenSaver, "30m")), (Some(0), Some(10)));
        for knob in [
            Knob::Range(0),
            Knob::Offset(1),
            Knob::Time,
            Knob::Level,
            Knob::Position,
            Knob::FigureRange(0),
            Knob::FigureOffset(2),
            Knob::FigureTime,
            Knob::Top,
            Knob::Brightness,
            Knob::Dim,
            Knob::ScreenSaver,
        ] {
            let start = knob.start(256);
            assert_eq!(knob.typed(&knob.text(start, 256), 256), Some(start), "{knob:?}");
        }
    }

    #[test]
    fn names_what_is_missing() {
        assert_eq!(gaps_note(0, 0), None);
        assert!(gaps_note(7, 0).unwrap().starts_with("7 samples are missing"));
        let both = gaps_note(7, 2).unwrap();
        assert!(both.contains("fetch them. The Scope missed samples in 2 places"), "{both}");
    }
}
