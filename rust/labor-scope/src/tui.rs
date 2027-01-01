//! The live view in the terminal. A thread of its own reads the Scope, so that a slow terminal
//! never costs a recording any samples.

mod screens;

use std::{
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use ratatui::{
    Frame,
    buffer::Buffer,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style, Stylize},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Paragraph, Wrap,
        canvas::{Canvas, Line as Stroke, Points},
    },
};

use crate::{
    cli::{Connection, hertz, missing, volts},
    link::Source,
    meters::Meters,
    record::Tape,
    settings::{self, STATES, Screen, Setting, Settings},
    timeline::Timeline,
    trace::{CHANNELS, COLUMNS, Measured, RANGES, SAMPLE_RATE, Setup, Trace, WIDTHS, joined},
};

// As in the window.
const BACK: Color = Color::from_u32(0x14181c);
/// Behind the signals.
const INK: Color = Color::from_u32(0x0a0c0f);
const PANEL: Color = Color::from_u32(0x1b2127);
const CHOSEN: Color = Color::from_u32(0x343e47);
const GRID: Color = Color::from_u32(0x2f3942);
const TEXT: Color = Color::from_u32(0xe9ecec);
const FAINT: Color = Color::from_u32(0x9aa5ad);
const ORANGE: Color = Color::from_u32(0xff9d2e);
const RED: Color = Color::from_u32(0xff5a48);
const COLORS: [Color; CHANNELS] = [Color::from_u32(0xffffff), ORANGE, RED];

/// The names on the Scope's inputs.
const INPUTS: [&str; CHANNELS] = ["CH 1", "CH 2", "CH 3"];

/// The screens in the order of their tabs, which is that of the Scope's menu.
const TABS: [(Screen, &str); 7] = [
    (Screen::Scope, "Scope"),
    (Screen::Lissajous, "Lissajous"),
    (Screen::Spectrum, "Spectrum"),
    (Screen::Voltmeter, "Voltmeter"),
    (Screen::Tuner, "Tuner"),
    (Screen::State, "State"),
    (Screen::Settings, "Settings"),
];

/// The place of a screen in [`TABS`].
fn tab(screen: Screen) -> usize {
    TABS.iter().position(|(one, _)| *one == screen).unwrap_or(0)
}

type Groups = &'static [(&'static str, &'static [Setting])];

const COUPLING: (&str, &[Setting]) =
    ("Coupling", &[Setting::Coupling(0), Setting::Coupling(1), Setting::Coupling(2)]);

/// The settings of a screen in the order of the panel.
fn groups(screen: Screen) -> Groups {
    match screen {
        Screen::Lissajous => &[
            (
                "Lissajous",
                &[
                    Setting::LissajousRun,
                    Setting::LissajousTime,
                    Setting::LissajousAxes,
                    Setting::LissajousDraw,
                    Setting::LissajousGrid,
                    Setting::LissajousChannel,
                ],
            ),
            (
                "CH 1",
                &[Setting::LissajousRange(0), Setting::LissajousOffset(0), Setting::Coupling(0)],
            ),
            (
                "CH 2",
                &[Setting::LissajousRange(1), Setting::LissajousOffset(1), Setting::Coupling(1)],
            ),
            (
                "CH 3",
                &[Setting::LissajousRange(2), Setting::LissajousOffset(2), Setting::Coupling(2)],
            ),
        ],
        Screen::Spectrum => &[
            (
                "Spectrum",
                &[
                    Setting::SpectrumRun,
                    Setting::SpectrumChannel,
                    Setting::SpectrumBlock,
                    Setting::SpectrumCursor,
                    Setting::SpectrumGrid,
                ],
            ),
            ("Height", &[Setting::SpectrumScale, Setting::SpectrumTop]),
            ("Frequency", &[Setting::SpectrumFrequency, Setting::SpectrumMax]),
            COUPLING,
        ],
        Screen::Voltmeter => &[("Voltmeter", &[Setting::VoltmeterChannel, Setting::VoltmeterMode])],
        Screen::Tuner => &[("Tuner", &[Setting::TunerChannel]), COUPLING],
        Screen::Settings => &[
            ("Display of the Scope", &[Setting::Brightness, Setting::Dim, Setting::ScreenSaver]),
            ("Scope screen", &[Setting::FineTime, Setting::NoTrigger]),
        ],
        Screen::State => &[],
        _ => &[
            ("Scope", &[Setting::Run, Setting::Time, Setting::Width]),
            (
                "Trigger",
                &[Setting::Mode, Setting::Edge, Setting::Level, Setting::Source, Setting::Position],
            ),
            ("CH 1", &[Setting::Range(0), Setting::Offset(0), Setting::Coupling(0)]),
            ("CH 2", &[Setting::Range(1), Setting::Offset(1), Setting::Coupling(1)]),
            ("CH 3", &[Setting::Range(2), Setting::Offset(2), Setting::Coupling(2)]),
            (
                "Screen",
                &[
                    Setting::Channel,
                    Setting::Show,
                    Setting::Scroll,
                    Setting::Grid,
                    Setting::Measure,
                ],
            ),
        ],
    }
}

/// What starts and stops a screen, if something does.
fn run_of(screen: Screen) -> Option<Setting> {
    match screen {
        Screen::Scope => Some(Setting::Run),
        Screen::Lissajous => Some(Setting::LissajousRun),
        Screen::Spectrum => Some(Setting::SpectrumRun),
        _ => None,
    }
}

/// The name for people, without its screen and channel, as those are above it.
fn label(setting: Setting) -> &'static str {
    use Setting::*;
    match setting {
        Run | LissajousRun | SpectrumRun => "Scope",
        Time | LissajousTime => "Time",
        Width => "Width",
        Mode => "Mode",
        Edge => "Edge",
        Level => "Level",
        Source => "Source",
        Position => "Position",
        Range(_) | LissajousRange(_) => "Range",
        Offset(_) | LissajousOffset(_) => "Offset",
        Coupling(_) => "Coupling",
        Channel | SpectrumChannel | VoltmeterChannel | TunerChannel => "Channel",
        Show => "Shows",
        Scroll => "Scroll",
        Grid | LissajousGrid | SpectrumGrid => "Grid",
        Measure => "Measures",
        LissajousAxes => "Axes",
        LissajousDraw => "Draw",
        LissajousChannel => "Knob",
        SpectrumBlock => "Block",
        SpectrumCursor => "Cursor",
        SpectrumScale => "Unit",
        SpectrumTop => "Top",
        SpectrumFrequency => "Scale",
        SpectrumMax => "Max",
        VoltmeterMode => "Value",
        Brightness => "Brightness",
        Dim => "Dim after",
        ScreenSaver => "Screen saver",
        FineTime => "Fine time",
        NoTrigger => "Trigger off at",
        // The tabs have it.
        _ => "Screen",
    }
}

/// The channel that a setting is of, if that has one of its own.
fn channel_of(setting: Setting) -> Option<usize> {
    use Setting::*;
    match setting {
        Range(ch) | Offset(ch) | Coupling(ch) | LissajousRange(ch) | LissajousOffset(ch) => {
            Some(ch as usize)
        }
        _ => None,
    }
}

/// The value for people.
fn value(settings: &Settings, setting: Setting) -> String {
    let (value, text) = (settings.get(setting), settings::text(setting, settings.get(setting)));
    match setting {
        Setting::Width => return format!("x{}", value / 128),
        Setting::Position => {
            let width = settings.get(Setting::Width).max(1) as f32;
            return format!("{:.0}%", value as f32 * 100.0 / width);
        }
        Setting::SpectrumMax => return format!("{} kHz", value as f32 / 1000.0),
        Setting::SpectrumScale => return if value == 0 { "Volts" } else { "dB" }.into(),
        Setting::Coupling(_) => return text.to_uppercase(),
        Setting::VoltmeterMode if value != 0 => return "RMS".into(),
        _ => {}
    }
    match text.find(|c: char| c.is_ascii_alphabetic()) {
        Some(0) => text[..1].to_uppercase() + &text[1..],
        Some(unit) => {
            let (number, unit) = text.split_at(unit);
            format!("{number} {}", if unit == "m" { "min" } else { unit })
        }
        None => text,
    }
}

const TIMES: [i16; 11] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000];
/// The Scope has no others near these.
const LISSAJOUS_TIMES: [i16; 10] = [10, 20, 52, 104, 208, 500, 1000, 2000, 4000, 8000];

/// From this size on there is room for the panel, and for the table.
const PANEL_FROM: u16 = 90;
const TABLE_FROM: u16 = 18;
/// And for the tabs.
const TABS_FROM: u16 = 10;

const RETRY: Duration = Duration::from_secs(1);
/// How often to draw.
const REDRAW: Duration = Duration::from_millis(33);
/// How often to ask for the settings during a recording.
const SYNC: Duration = Duration::from_millis(50);
/// The longest picture, in samples.
const LONGEST: usize = COLUMNS * 2000;

/// What the thread that reads the Scope gives to the view.
struct State {
    trace: Option<Trace>,
    settings: Option<Settings>,
    /// One of the [`TABS`]: what the Scope shows, or last did when that is its menu.
    screen: Screen,
    /// What the other measuring screens show, from the samples.
    meters: Option<Meters>,
    /// Why there is no connection, if so.
    lost: Option<String>,
    demo: bool,
    /// Keeps the picture as it is. Only for the original firmware, as another one can be stopped.
    held: bool,
    /// When the picture last changed.
    changed: Instant,
    recording: Option<Recording>,
    /// What the last key did, if that needs words.
    note: Option<String>,
}

struct Recording {
    seconds: f64,
    /// As the Scope shows it, so without DC where the coupling is AC. The file has it all.
    newest: Timeline,
    /// The DC so far, in millivolts.
    dc: Option<[f32; CHANNELS]>,
}

impl Recording {
    fn new() -> Self {
        Self { seconds: 0.0, newest: Timeline::default(), dc: None }
    }

    /// Does what the AC coupling of the Scope does.
    fn couple(&mut self, frames: &mut [[i16; CHANNELS]], settings: &Settings) {
        let Some(first) = frames.first() else { return };
        let dc = self.dc.get_or_insert(first.map(f32::from));
        let ac: [_; CHANNELS] =
            std::array::from_fn(|ch| settings.get(Setting::Coupling(ch as u8)) == 1);
        for frame in frames {
            for ((mv, dc), ac) in frame.iter_mut().zip(&mut *dc).zip(ac) {
                let without = *mv as f32 - *dc;
                *dc += without * 0.0005;
                if ac {
                    *mv = without as i16;
                }
            }
        }
    }
}

impl State {
    fn new() -> Self {
        Self {
            trace: None,
            settings: None,
            screen: Screen::Scope,
            meters: None,
            lost: Some("Looking for the Labor Scope...".into()),
            demo: false,
            held: false,
            changed: Instant::now(),
            recording: None,
            note: None,
        }
    }

    fn running(&self) -> bool {
        self.settings.map_or(!self.held, |settings| {
            run_of(self.screen).is_none_or(|run| settings.get(run) != 0)
        })
    }

    /// The settings of a Scope that has all screens.
    fn complete(&self) -> Option<&Settings> {
        self.settings.as_ref().filter(|settings| settings.is_complete())
    }

    /// Whether the screen needs samples instead of a picture.
    fn watches(&self) -> bool {
        use Screen::*;
        matches!(self.screen, Lissajous | Spectrum | Voltmeter | Tuner)
    }

    /// Takes over the settings of the Scope, and the screen that it shows.
    fn follow(&mut self, settings: Option<Settings>) {
        self.settings = settings;
        let screen = match self.complete() {
            Some(settings) => {
                let number = settings.get(Setting::Screen);
                // Its menu, calibration and screen saver are not here, so then all stays.
                TABS.iter().map(|(screen, _)| *screen).find(|screen| *screen as i16 == number)
            }
            None => Some(Screen::Scope),
        };
        if let Some(screen) = screen.filter(|screen| *screen != self.screen) {
            self.screen = screen;
            self.changed = Instant::now();
            // As the Scope does when it opens that.
            if let (Screen::Voltmeter, Some(meters)) = (screen, &mut self.meters) {
                meters.reset_voltmeter();
            }
        }
        if let (Some(settings), Some(meters)) = (&self.settings, &mut self.meters) {
            meters.set(settings);
        }
    }

    /// Why there is no new picture, if so.
    fn trouble(&self, setup: &Setup) -> Option<&str> {
        // A slow Time setting can take minutes for one picture.
        let picture = Duration::from_secs_f64(setup.width as f64 * setup.seconds_per_column());
        let late = self.changed.elapsed() > picture * 2 + RETRY * 3;
        self.lost.as_deref().or_else(|| {
            (late && !self.watches() && self.running() && self.recording.is_none()).then_some(
                "No new picture. Is the Scope screen open on the Labor Scope, is it running, and \
                 does the signal reach the level of the trigger?",
            )
        })
    }
}

/// What the keys ask of the Scope.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    /// One step up or down.
    Step(Setting, bool),
    Set(Setting, i16),
    /// A state, from 0.
    Load(u8),
    Save(u8),
    /// Starts the lowest and highest value of the voltmeter again.
    Reset,
    /// Starts or stops a recording.
    Record,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    // The data is whole after every step, so a panic elsewhere does not spoil it.
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The next value of a setting. More is always up: a longer time, and a larger range.
fn stepped(settings: &Settings, setting: Setting, up: bool) -> i16 {
    let (now, width) = (settings.get(setting), settings.get(Setting::Width));
    let next = |values: &[i16]| {
        let other = if up {
            values.iter().find(|value| **value > now)
        } else {
            values.iter().rev().find(|value| **value < now)
        };
        *other.unwrap_or(&now)
    };
    let along = |step: i16, low: i16, high: i16| {
        // To the next whole step, also from a value between two.
        let steps = if up { now.div_euclid(step) + 1 } else { (now - 1).div_euclid(step) };
        (steps * step).clamp(low, high)
    };
    let around = |count: i16| (now + if up { 1 } else { count - 1 }).rem_euclid(count);
    match setting {
        Setting::Time => next(&TIMES),
        Setting::Width => next(&WIDTHS.map(|width| width as i16)),
        Setting::Position => along(16, 0, width),
        Setting::Scroll => along(16, (128 - width) / 2, (width - 128) / 2),
        Setting::Level | Setting::Offset(_) | Setting::LissajousOffset(_) => {
            along(100, -20_000, 20_000)
        }
        // The list starts with the largest.
        Setting::Range(_) | Setting::LissajousRange(_) => {
            (now + if up { -1 } else { 1 }).clamp(0, RANGES.len() as i16 - 1)
        }
        Setting::Run | Setting::Coupling(_) => around(2),
        Setting::Channel | Setting::Source | Setting::Mode | Setting::Edge => around(3),
        Setting::Show | Setting::Grid | Setting::LissajousGrid => around(4),
        Setting::Measure => around(5),
        Setting::Screen => {
            let (first, count) = (TABS[0].0 as i16, TABS.len() as i16);
            first + (now - first + if up { 1 } else { -1 }).rem_euclid(count)
        }
        Setting::LissajousTime => next(&LISSAJOUS_TIMES),
        Setting::SpectrumMax => next(&[1500, 3000, 6000, 12_000, 24_000]),
        Setting::SpectrumBlock => next(&[256, 512, 1024, 2048, 4096]),
        Setting::SpectrumTop => along(1, 1, 10),
        Setting::SpectrumCursor => along(1, 0, 127),
        Setting::Brightness => along(10, 0, 100),
        Setting::Dim | Setting::ScreenSaver => along(1, 0, 10),
        Setting::NoTrigger => along(1, 0, 5),
        Setting::LissajousRun
        | Setting::LissajousDraw
        | Setting::SpectrumRun
        | Setting::SpectrumScale
        | Setting::SpectrumFrequency
        | Setting::SpectrumGrid
        | Setting::VoltmeterMode
        | Setting::FineTime => around(2),
        Setting::LissajousChannel
        | Setting::LissajousAxes
        | Setting::SpectrumChannel
        | Setting::VoltmeterChannel
        | Setting::TunerChannel => around(3),
        // One that is not in here yet.
        _ => now,
    }
}

/// Reads the Scope, and does what the keys ask of it.
struct Reader<F> {
    open: F,
    folder: PathBuf,
    source: Option<Source>,
    tape: Option<(PathBuf, Tape)>,
    /// Whether the Scope sends samples only to look at. Never during a recording.
    watching: bool,
    /// When the settings were last read between samples.
    synced: Instant,
    state: Arc<Mutex<State>>,
}

impl<F: FnMut() -> io::Result<Source>> Reader<F> {
    /// Goes on until the view is closed.
    fn work(mut self, orders: Receiver<Order>) {
        let mut wait = Duration::ZERO;
        loop {
            let mut result = Ok(());
            let closed = loop {
                match orders.recv_timeout(wait) {
                    Ok(order) => result = result.and_then(|()| self.obey(order)),
                    Err(e) => break e == RecvTimeoutError::Disconnected,
                }
                wait = Duration::ZERO;
            };
            if closed {
                if let (true, Some(source)) = (self.watching, &mut self.source) {
                    source.stop_recording().ok();
                }
                return self.finish(None);
            }
            wait = match result.and_then(|()| self.step()) {
                Ok(()) => Duration::ZERO,
                Err(e) => {
                    self.finish(Some(&e));
                    self.source = None;
                    let mut state = lock(&self.state);
                    (state.lost, state.held) = (Some(e.to_string()), false);
                    RETRY
                }
            };
        }
    }

    /// An error means that the Scope is gone.
    fn obey(&mut self, order: Order) -> io::Result<()> {
        let Some(source) = &mut self.source else {
            lock(&self.state).note = Some("There is no Scope to do that with.".into());
            return Ok(());
        };
        match order {
            Order::Step(setting, up) => {
                let mut now = source.settings()?;
                if let (Setting::Screen, Some(now)) = (setting, &mut now) {
                    // From the tab that is open, also when the Scope shows its menu.
                    now.set(setting, lock(&self.state).screen as i16);
                }
                let change = |now| source.change(&[(setting, stepped(&now, setting, up))]);
                let now = now.map(change).transpose()?;
                let mut state = lock(&self.state);
                state.held ^= now.is_none() && setting == Setting::Run;
                state.follow(now);
            }
            Order::Set(setting, value) => {
                let now = source.change(&[(setting, value)])?;
                lock(&self.state).follow(Some(now));
            }
            Order::Load(_) | Order::Save(_) if self.tape.is_some() => {
                let why = "End the recording first. A state would make the Scope miss samples.";
                lock(&self.state).note = Some(why.into());
            }
            Order::Load(slot) | Order::Save(slot) => {
                let (done, word) = match order {
                    Order::Load(_) => (source.load_state(slot), "Loaded"),
                    _ => (source.save_state(slot), "Saved"),
                };
                // If the Scope is gone, the next step finds out.
                let mut state = lock(&self.state);
                state.note = Some(done.map_or_else(
                    |e| e.to_string(),
                    |now| {
                        state.follow(Some(now));
                        format!("{word} state {}.", slot + 1)
                    },
                ));
            }
            Order::Reset => {
                source.reset_voltmeter()?;
                if let Some(meters) = &mut lock(&self.state).meters {
                    meters.reset_voltmeter();
                }
            }
            Order::Record if self.tape.is_some() => self.finish(None),
            Order::Record => {
                // The recording starts anew, so it does not matter what was only looked at.
                self.watching = false;
                // Before the file, as in `record::tape`.
                let started = match source.start_recording() {
                    Err(e) if e.kind() != io::ErrorKind::Unsupported => return Err(e),
                    Err(e) => Err(e),
                    Ok(()) => new_tape(&self.folder).inspect_err(|_| {
                        source.stop_recording().ok();
                    }),
                };
                let mut state = lock(&self.state);
                match started {
                    Ok(tape) => {
                        self.tape = Some(tape);
                        state.recording = Some(Recording::new());
                    }
                    Err(e) => state.note = Some(e.to_string()),
                }
            }
        }
        Ok(())
    }

    /// Reads a picture, or samples during a recording and for the screens that need them.
    fn step(&mut self) -> io::Result<()> {
        let source = match &mut self.source {
            Some(source) => source,
            None => {
                let source = self.source.insert((self.open)()?);
                // First, as it can be another Scope, which does not have the same screens.
                let settings = source.settings()?;
                self.watching = false;
                let mut state = lock(&self.state);
                state.demo = matches!(source, Source::Demo(_));
                state.follow(settings);
                source
            }
        };
        if self.tape.is_none() {
            let watches = lock(&self.state).watches();
            if watches && !self.watching {
                source.start_watching()?;
            } else if !watches && self.watching {
                source.stop_recording()?;
            }
            self.watching = watches;
            if !watches {
                let (trace, settings) = (source.read()?, source.settings()?);
                let mut state = lock(&self.state);
                (state.lost, state.meters) = (None, None);
                state.follow(settings);
                if !state.held && state.trace.as_ref() != Some(&trace) {
                    (state.trace, state.changed) = (Some(trace), Instant::now());
                }
                return Ok(());
            }
        }
        let mut batch = source.samples()?;
        if let Some((_, tape)) = &mut self.tape
            && let Err(e) = tape.add(&batch)
        {
            self.finish(Some(&e));
            return Ok(());
        }
        let seconds = self.tape.as_ref().map_or(0.0, |(_, tape)| tape.done.seconds());
        let settings = if self.synced.elapsed() > SYNC {
            self.synced = Instant::now();
            source.settings()?
        } else {
            None
        };
        let mut state = lock(&self.state);
        let settings = settings.or(state.settings);
        state.lost = None;
        state.follow(settings);
        if let Some(settings) = &settings {
            state.meters.get_or_insert_with(|| Meters::new(settings)).add(&batch.frames);
        }
        if let Some(recording) = &mut state.recording {
            recording.seconds = seconds;
            // After a long sleep of the computer more can be missing than is ever shown.
            batch.lost = batch.lost.min(LONGEST as u64);
            if let Some(settings) = &settings {
                recording.couple(&mut batch.frames, settings);
            }
            recording.newest.add(&batch);
            let frames = recording.newest.frames();
            if frames.len() > 2 * LONGEST {
                let frames = frames[frames.len() - LONGEST..].to_vec();
                recording.newest = Timeline::default();
                recording.newest.add(&crate::link::Batch { frames, ..Default::default() });
            }
        }
        Ok(())
    }

    /// Ends the recording, if there is one, and says what became of it.
    fn finish(&mut self, why: Option<&io::Error>) {
        let Some((path, tape)) = self.tape.take() else { return };
        if let Some(source) = &mut self.source {
            source.stop_recording().ok();
        }
        let saved = tape.finish().map_or_else(
            |e| e.to_string(),
            |done| {
                let saved = format!("Saved {:.1} seconds to {}", done.seconds(), path.display());
                let missing = missing(done);
                if missing.is_empty() { saved } else { format!("{saved}. {}", missing.join(" ")) }
            },
        );
        let mut state = lock(&self.state);
        state.note =
            Some(why.map_or(saved.clone(), |why| format!("Recording stopped: {why} {saved}")));
        (state.recording, state.changed) = (None, Instant::now());
    }
}

/// A new file with the first free number.
fn new_tape(folder: &Path) -> io::Result<(PathBuf, Tape)> {
    std::fs::create_dir_all(folder)?;
    let mut number = 1;
    loop {
        let path = folder.join(format!("recording {number}.wav"));
        match Tape::create(&path, false) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            tape => return Ok((path, tape?)),
        }
    }
}

/// The thread with the [`Reader`]. Finishes a running recording when it is dropped.
struct Feed {
    state: Arc<Mutex<State>>,
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    fn start(
        open: impl FnMut() -> io::Result<Source> + Send + 'static,
        folder: PathBuf,
    ) -> io::Result<Self> {
        let state = Arc::new(Mutex::new(State::new()));
        let (orders, receive) = channel();
        let shared = state.clone();
        let work = move || {
            let (source, tape, watching, synced) = (None, None, false, Instant::now());
            Reader { open, folder, source, tape, watching, synced, state: shared }.work(receive)
        };
        let thread = thread::Builder::new().spawn(work)?;
        Ok(Self { state, orders: Some(orders), thread: Some(thread) })
    }

    fn send(&self, order: Order) {
        if let Some(orders) = &self.orders {
            orders.send(order).ok();
        }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// What to look at, and how.
struct View {
    /// What the user says about a Scope that does not say it itself.
    setup: Setup,
    shown: [bool; CHANNELS],
    /// The chosen setting of each of the [`TABS`], counted in its [`groups`]. Or the chosen state.
    chosen: [usize; TABS.len()],
    /// The state to save over, if the answer is yes.
    asks: Option<u8>,
}

#[derive(Debug, PartialEq)]
enum Press {
    Nothing,
    Close,
    Send(Order),
}

impl View {
    fn new(setup: Setup) -> Self {
        // The time is what one changes most.
        Self { setup, shown: [true; CHANNELS], chosen: [1, 1, 1, 0, 0, 0, 0], asks: None }
    }

    fn setting(&self, screen: Screen) -> Option<Setting> {
        let mut all = groups(screen).iter().flat_map(|(_, settings)| *settings);
        all.nth(self.chosen[tab(screen)]).copied()
    }

    /// The state to save over, if that is the question now.
    fn question(&self, screen: Screen) -> Option<u8> {
        self.asks.filter(|_| screen == Screen::State)
    }

    fn press(&mut self, key: KeyEvent, state: &State) -> Press {
        if key.kind == KeyEventKind::Release {
            return Press::Nothing;
        }
        // The terminal sends Ctrl+C as a key during the live view.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            let closes = matches!(key.code, KeyCode::Char('c' | 'C'));
            return if closes { Press::Close } else { Press::Nothing };
        }
        let question = self.question(state.screen);
        self.asks = None;
        if let Some(slot) = question {
            // Any other key is a no.
            let yes = matches!(key.code, KeyCode::Char('y' | 'Y'));
            return if yes { Press::Send(Order::Save(slot)) } else { Press::Nothing };
        }
        let step = |setting, up| Press::Send(Order::Step(setting, up));
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Press::Close,
            KeyCode::Char('r' | 'R') => return Press::Send(Order::Record),
            KeyCode::Char(' ') => {
                return run_of(state.screen).map_or(Press::Nothing, |run| step(run, true));
            }
            _ => {}
        }
        if let Some(settings) = state.complete() {
            match key.code {
                KeyCode::Tab | KeyCode::BackTab => {
                    return step(Setting::Screen, key.code == KeyCode::Tab);
                }
                KeyCode::F(number @ 1..=7) => {
                    let (screen, _) = TABS[number as usize - 1];
                    return Press::Send(Order::Set(Setting::Screen, screen as i16));
                }
                KeyCode::Char('x' | 'X') if state.screen == Screen::Voltmeter => {
                    return Press::Send(Order::Reset);
                }
                KeyCode::Char(channel @ '1'..='3') if state.screen == Screen::Tuner => {
                    let channel = channel as i16 - '1' as i16;
                    return Press::Send(Order::Set(Setting::TunerChannel, channel));
                }
                _ if state.screen == Screen::State => return self.press_state(key, settings),
                _ => {}
            }
        }
        let lanes = matches!(state.screen, Screen::Scope | Screen::Spectrum | Screen::Voltmeter);
        if let (KeyCode::Char(lane @ '1'..='3'), true) = (key.code, lanes) {
            self.shown[lane as usize - '1' as usize] ^= true;
        }
        if let (Some(_), Some(setting)) = (&state.settings, self.setting(state.screen)) {
            let count: usize =
                groups(state.screen).iter().map(|(_, settings)| settings.len()).sum();
            let chosen = &mut self.chosen[tab(state.screen)];
            match key.code {
                KeyCode::Up => *chosen = (*chosen + count - 1) % count,
                KeyCode::Down => *chosen = (*chosen + 1) % count,
                KeyCode::Left | KeyCode::Right => {
                    return step(setting, key.code == KeyCode::Right);
                }
                _ => {}
            }
        }
        Press::Nothing
    }

    fn press_state(&mut self, key: KeyEvent, settings: &Settings) -> Press {
        let (slot, count) = (&mut self.chosen[tab(Screen::State)], STATES as usize);
        match key.code {
            KeyCode::Up => *slot = (*slot + count - 1) % count,
            KeyCode::Down => *slot = (*slot + 1) % count,
            KeyCode::Char(number @ '1'..='8') => *slot = number as usize - '1' as usize,
            KeyCode::Enter | KeyCode::Char('l' | 'L') => {
                return Press::Send(Order::Load(*slot as u8));
            }
            KeyCode::Char('s' | 'S') if settings.device.states >> *slot & 1 == 1 => {
                self.asks = Some(*slot as u8);
            }
            KeyCode::Char('s' | 'S') => return Press::Send(Order::Save(*slot as u8)),
            _ => {}
        }
        Press::Nothing
    }
}

/// Shows the live view until a key closes it. Recordings go to `folder`.
pub fn run(connection: Connection, setup: Setup, folder: PathBuf) -> io::Result<()> {
    if !io::stdout().is_terminal() {
        return Err(io::Error::other("The live view needs a terminal. For scripts: measure."));
    }
    let feed = Feed::start(move || connection.open(), folder)?;
    let state = feed.state.clone();
    let mut view = View::new(setup);
    // The Terminal of a Mac only knows more colours since macOS 26.
    let few_colors = std::env::var("TERM_PROGRAM").is_ok_and(|name| name == "Apple_Terminal")
        && std::env::var_os("COLORTERM").is_none();
    ratatui::run(|terminal| {
        loop {
            terminal.draw(|frame| {
                draw(frame, &lock(&state), &view);
                if few_colors {
                    reduce_colors(frame.buffer_mut());
                }
            })?;
            let mut wait = REDRAW;
            while event::poll(wait)? {
                wait = Duration::ZERO;
                let Event::Key(key) = event::read()? else { continue };
                let mut state = lock(&state);
                let pressed = view.press(key, &state);
                if key.kind != KeyEventKind::Release {
                    state.note = None;
                }
                match pressed {
                    Press::Nothing => {}
                    Press::Close => return io::Result::Ok(()),
                    Press::Send(order) => feed.send(order),
                }
            }
        }
    })?;
    drop(feed);
    // The view is gone by now, so say here where a running recording went.
    if let Some(saved) = &lock(&state).note {
        eprintln!("{saved}");
    }
    Ok(())
}

/// The nearest of the 256 colours that every terminal has.
fn reduce_colors(buffer: &mut Buffer) {
    let nearest = |color: Color| {
        let Color::Rgb(r, g, b) = color else { return color };
        // Six steps of each, or one of 24 greys.
        let step = |v: u8| if v < 48 { 0 } else { (v.max(75) - 35) / 40 };
        let value = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
        let grey = ((r as u16 + g as u16 + b as u16) / 3).saturating_sub(3).div_euclid(10).min(23);
        let distance = |to: [u8; 3]| {
            [r, g, b].iter().zip(to).map(|(a, b)| a.abs_diff(b) as u32).map(|d| d * d).sum::<u32>()
        };
        let cube = [r, g, b].map(step);
        if distance([8 + 10 * grey as u8; 3]) < distance(cube.map(value)) {
            Color::Indexed(232 + grey as u8)
        } else {
            Color::Indexed(16 + 36 * cube[0] + 6 * cube[1] + cube[2])
        }
    };
    for cell in &mut buffer.content {
        (cell.fg, cell.bg) = (nearest(cell.fg), nearest(cell.bg));
    }
}

/// The signals in the lanes.
struct Signals {
    setup: Setup,
    /// Lowest and highest volts per column.
    columns: [Vec<(f32, f32)>; CHANNELS],
    measured: [Measured; CHANNELS],
}

impl Signals {
    fn new(state: &State, view: &View) -> Option<Self> {
        if let (Some(recording), Some(settings)) = (&state.recording, &state.settings)
            && !recording.newest.is_empty()
        {
            return Some(Self::newest(&recording.newest, settings));
        }
        let trace = state.trace.as_ref()?;
        let setup = view.setup.fitted(trace);
        Some(Self {
            setup,
            columns: std::array::from_fn(|ch| trace.volts(ch, &setup).collect()),
            measured: std::array::from_fn(|ch| Measured::new(trace, ch, &setup)),
        })
    }

    /// The end of a recording, as wide as a picture of the Scope.
    fn newest(timeline: &Timeline, settings: &Settings) -> Self {
        let setup = Setup::from(settings);
        let (time, start) = (setup.time_ms as usize, start(timeline, settings, &setup));
        let volts = |mv: i16| mv as f32 / 1000.0;
        let columns = |ch| {
            (0..setup.width)
                .map_while(|i| timeline.extremes(ch, start + i * time..start + (i + 1) * time))
                .map(|(low, high)| (volts(low), volts(high)))
                .collect()
        };
        let whole = start..start + setup.width * time;
        let measured =
            |ch| timeline.measure(ch, whole.clone()).unwrap_or_else(|| Measured::span(0.0, 0.0));
        Self {
            setup,
            columns: std::array::from_fn(columns),
            measured: std::array::from_fn(measured),
        }
    }
}

/// Where to start with the newest samples: with the trigger at its position, so that the signal
/// stands still as on the Scope. Without one in the last tenth of a second: as late as possible.
fn start(timeline: &Timeline, settings: &Settings, setup: &Setup) -> usize {
    let (frames, time) = (timeline.frames(), setup.time_ms as usize);
    let last = frames.len().saturating_sub(setup.width * time);
    let before = settings.get(Setting::Position).max(0) as usize * time;
    let source = (settings.get(Setting::Source).max(0) as usize).min(CHANNELS - 1);
    let (level, edge) = (settings.get(Setting::Level), settings.get(Setting::Edge));
    let crosses = |start: &usize| {
        let at = start + before;
        if at == 0 || at >= frames.len() {
            return false;
        }
        let (old, new) = (frames[at - 1][source], frames[at][source]);
        (edge != 1 && old < level && new >= level) || (edge != 0 && old > level && new <= level)
    };
    let first = last.saturating_sub(SAMPLE_RATE as usize / 10);
    (first..=last).rev().find(crosses).unwrap_or(last)
}

fn draw(frame: &mut Frame, state: &State, view: &View) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().fg(TEXT).bg(BACK)), area);
    let (screen, complete) = (state.screen, state.complete());
    let tabs = (complete.is_some() && area.height >= TABS_FROM) as u16;
    let [head, tabs, middle, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(tabs),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    draw_head(frame, head, state);
    draw_tabs(frame, tabs, screen);
    draw_keys(frame, foot, state, view);

    let with_panel = area.width >= PANEL_FROM && state.settings.is_some();
    // These two are nothing but their panel.
    let only_panel = !with_panel && matches!(screen, Screen::State | Screen::Settings);
    let [left, right] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(match (with_panel, only_panel) {
            (true, _) => 30,
            (_, true) => middle.width,
            _ => 0,
        }),
    ])
    .areas(middle);
    let signals = (!state.watches()).then(|| Signals::new(state, view)).flatten();
    let setup = signals.as_ref().map_or(view.setup, |signals| signals.setup);
    let trouble = state.trouble(&setup);
    let status = status(state, view, &setup, with_panel || only_panel);
    // Without a picture the lines go below the panel.
    let left = if only_panel { middle } else { left };
    let room = left.width.saturating_sub(2);
    let has_table = !matches!(screen, Screen::Lissajous | Screen::Voltmeter);
    let table = if has_table && area.height >= TABLE_FROM { 1 + CHANNELS as u16 } else { 0 };
    // The large digits need every row.
    let empty = screen == Screen::Voltmeter && status.width() == 0;
    let below = if empty { 0 } else { height(&status.to_string(), room) };
    let [banner, body, table, below] = Layout::vertical([
        Constraint::Length(trouble.map_or(0, |text| height(text, room))),
        Constraint::Fill(1),
        Constraint::Length(table),
        Constraint::Length(below),
    ])
    .areas(left);
    let wrapped = |line| Paragraph::new(line).wrap(Wrap { trim: true });
    if let Some(trouble) = trouble {
        let line = Line::from(trouble).fg(ORANGE);
        frame.render_widget(wrapped(line), banner.inner(Margin::new(1, 0)));
    }
    frame.render_widget(wrapped(status), below.inner(Margin::new(1, 0)));
    if let Some(settings) = &state.settings {
        let area = if only_panel { body.union(table) } else { right };
        draw_panel(frame, area, settings, screen, view);
        if only_panel {
            return;
        }
    }
    let (Some(settings), true) = (complete, state.watches()) else {
        draw_lanes(frame, body, signals.as_ref(), state.settings.as_ref(), view);
        draw_table(frame, table, signals.as_ref(), view);
        return;
    };
    let meters = state.meters.as_ref();
    match screen {
        Screen::Lissajous => screens::lissajous(frame, body, settings, meters),
        Screen::Spectrum => screens::spectrum(frame, body, table, settings, meters, view.shown),
        Screen::Voltmeter => screens::voltmeter(frame, body, settings, meters, view.shown),
        _ => screens::tuner(frame, body, table, settings, meters),
    }
}

/// The rows that a text takes, at most three.
fn height(text: &str, width: u16) -> u16 {
    let (mut rows, mut used) = (1, 0);
    for word in text.split(' ') {
        let word = word.chars().count();
        if used > 0 && used + 1 + word > width as usize {
            (rows, used) = (rows + 1, word);
        } else {
            used += word + (used > 0) as usize;
        }
    }
    rows.min(3)
}

fn draw_head(frame: &mut Frame, area: Rect, state: &State) {
    let (dot, link) = match (&state.lost, state.demo) {
        (Some(_), _) => (FAINT, "No Scope"),
        (None, true) => (ORANGE, "Demo signals"),
        (None, false) => (ORANGE, "Connected"),
    };
    let name = Span::from(" Labor Scope").fg(TEXT).bold();
    let left = Line::from(vec![name, "   ● ".fg(dot), link.fg(FAINT)]);
    let right = match &state.recording {
        Some(Recording { seconds, .. }) => {
            let seconds = *seconds as u64;
            Line::from(format!("● REC {}:{:02} ", seconds / 60, seconds % 60)).fg(RED).bold()
        }
        None if state.lost.is_some() => Line::default(),
        None if run_of(state.screen).is_none() => Line::default(),
        // Whether the original firmware runs is not known.
        None if state.settings.is_none() && !state.held => Line::from("Live ").fg(FAINT),
        None if state.held => Line::from("Held ").fg(ORANGE),
        None if state.running() => Line::from("Running ").fg(FAINT),
        None => Line::from("Stopped ").fg(ORANGE),
    };
    let [rest, end] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right.width() as u16)])
            .areas(area);
    frame.render_widget(left, rest);
    frame.render_widget(right, end);
}

fn draw_tabs(frame: &mut Frame, area: Rect, open: Screen) {
    // With their keys if there is room.
    let keys = area.width >= PANEL_FROM;
    let (mut spans, mut before) = (Vec::new(), 0);
    for (i, (screen, name)) in TABS.iter().enumerate() {
        let (fg, bg) = if *screen == open { (ORANGE, BACK) } else { (FAINT, PANEL) };
        let key = if keys { format!("  F{} ", i + 1) } else { " ".into() };
        let end = if keys { "  " } else { " " };
        let style = Style::new().fg(fg).bg(bg);
        let name = Span::styled(*name, if *screen == open { style.bold() } else { style });
        spans.extend([key.fg(FAINT).bg(bg), name, end.bg(bg)]);
        if i <= tab(open) {
            before = spans.iter().map(Span::width).sum();
        }
    }
    // The open one is always in sight.
    let hidden = (before as u16).saturating_sub(area.width);
    let line = Line::from(spans);
    frame.render_widget(Paragraph::new(line).bg(PANEL).scroll((0, hidden)), area);
}

/// One line about what is not in sight otherwise.
fn status<'a>(state: &'a State, view: &View, setup: &Setup, with_panel: bool) -> Line<'a> {
    if let Some(slot) = view.question(state.screen) {
        let question = format!("State {} is in use. Save over it? ", slot + 1);
        return Line::from(vec![
            question.fg(ORANGE),
            "y".bold(),
            " yes, any other key no".fg(FAINT),
        ]);
    }
    if let Some(note) = &state.note {
        return Line::from(note.as_str());
    }
    match &state.settings {
        Some(_) if with_panel => Line::default(),
        // Without the panel the chosen setting is here.
        Some(settings) => view.setting(state.screen).map_or_else(Line::default, |setting| {
            let value = value(settings, setting);
            let channel =
                channel_of(setting).map_or(String::new(), |ch| format!("{} ", INPUTS[ch]));
            Line::from(vec![
                channel.fg(FAINT),
                label(setting).fg(FAINT),
                "  ‹ ".fg(ORANGE),
                value.fg(TEXT),
                " ›".fg(ORANGE),
            ])
        }),
        None if state.trace.is_some() => {
            let Setup { time_ms, width, .. } = setup;
            Line::from(format!(
                "The original firmware does not send its settings. These are from --range, \
                 --offset, --time ({time_ms}ms) and --width ({width})."
            ))
            .fg(FAINT)
        }
        None => Line::default(),
    }
}

fn draw_keys(frame: &mut Frame, area: Rect, state: &State, view: &View) {
    let space = match (state.settings.is_some(), state.running()) {
        (true, true) => "stop",
        (true, false) => "run",
        (false, true) => "hold",
        (false, false) => "live",
    };
    let mut keys = Vec::new();
    if run_of(state.screen).is_some() {
        keys.push(("space", space));
    }
    match state.screen {
        Screen::Scope | Screen::Spectrum | Screen::Voltmeter => keys.push(("1-3", "channels")),
        Screen::Tuner => keys.push(("1-3", "channel")),
        Screen::State => keys.extend([("↑↓", "choose"), ("enter", "load"), ("s", "save")]),
        _ => {}
    }
    if state.screen == Screen::Voltmeter {
        keys.push(("x", "reset"));
    }
    if state.settings.is_some() {
        if view.setting(state.screen).is_some() {
            keys.push(("↑↓←→", "settings"));
        }
        keys.push(("r", if state.recording.is_some() { "end" } else { "record" }));
    }
    if state.complete().is_some() {
        keys.push(("tab", "screens"));
    }
    let spans = |(key, what): (&'static str, &'static str)| {
        [" ".into(), key.fg(TEXT).bold(), " ".into(), what.fg(FAINT), " ".into()]
    };
    let close = ("q", "close");
    let wide = |keys: &[_]| Line::from_iter(keys.iter().copied().flat_map(spans)).width();
    // How to close it comes last, and the others make room for it.
    while !keys.is_empty() && wide(&keys) + wide(&[close]) > area.width as usize {
        keys.pop();
    }
    keys.push(close);
    let line = Line::from_iter(keys.into_iter().flat_map(spans));
    frame.render_widget(line.style(Style::new().bg(PANEL)), area);
}

fn draw_panel(frame: &mut Frame, area: Rect, settings: &Settings, screen: Screen, view: &View) {
    frame.render_widget(Block::new().style(Style::new().bg(PANEL)), area);
    let area = area.inner(Margin::new(1, 0));
    // The values stay near their names if the panel is all there is.
    let area = Rect { width: area.width.min(44), ..area };
    let width = area.width as usize;
    let (mut lines, mut at) = (Vec::new(), 0);
    let title = |title: &str, color| Line::from(format!(" {title}")).fg(color).bold();
    // The blank lines go first when it is small.
    let groups = groups(screen);
    let rows: usize = groups.iter().map(|(_, group)| group.len() + 2).sum();
    let blanks = area.height as usize + 1 >= rows;
    for (name, group) in groups {
        if blanks && !lines.is_empty() {
            lines.push(Line::default());
        }
        let color = match group[0] {
            Setting::Coupling(_) => TEXT,
            setting => channel_of(setting).map_or(TEXT, |ch| COLORS[ch]),
        };
        lines.push(title(name, color));
        for &setting in *group {
            let name = match (group[0], setting) {
                (Setting::Coupling(_), Setting::Coupling(ch)) => INPUTS[ch as usize],
                _ => label(setting),
            };
            let value = value(settings, setting);
            let chosen = Some(setting) == view.setting(screen);
            if chosen {
                at = lines.len();
            }
            let arrows = if chosen { ["‹ ", " ›"] } else { ["  ", "  "] };
            let gap = width.saturating_sub(name.len() + value.len() + 7);
            let line = Line::from(vec![
                format!("  {name}{:gap$}", "").fg(FAINT),
                arrows[0].fg(ORANGE),
                value.fg(TEXT),
                arrows[1].fg(ORANGE),
                " ".into(),
            ]);
            lines.push(if chosen { line.bg(CHOSEN) } else { line });
        }
    }
    let settings::Device { board, version: [major, minor], states } = settings.device;
    let about = match screen {
        Screen::State => {
            lines.push(title("State", TEXT));
            for slot in 0..STATES as usize {
                let (dot, word, color) = match states >> slot & 1 {
                    1 => (ORANGE, "In use", TEXT),
                    _ => (GRID, "Empty", FAINT),
                };
                let line = Line::from(vec![
                    format!("  {}  ", slot + 1).fg(color),
                    "● ".fg(dot),
                    format!("{word:<w$}", w = width.saturating_sub(7)).fg(color),
                ]);
                let chosen = slot == view.chosen[tab(screen)];
                if chosen {
                    at = lines.len();
                }
                lines.push(if chosen { line.bg(CHOSEN) } else { line });
            }
            "A state keeps how the screens from Scope to Tuner are set, and which of them was open. \
             Loading one opens that screen again."
        }
        Screen::Settings => {
            let board = if board == 0 { "?".into() } else { format!("V{board}") };
            lines.extend([Line::default(), title("This Scope", TEXT)]);
            for (name, value) in [("Hardware", board), ("Firmware", format!("{major}.{minor}"))] {
                let gap = width.saturating_sub(name.len() + value.len() + 5);
                let name = format!("  {name}{:gap$}", "").fg(FAINT);
                lines.push(Line::from(vec![name, value.fg(TEXT)]));
            }
            "Calibrating and the factory reset are only on the Scope itself. Hold its knob for the \
             menu, and choose Settings."
        }
        _ => "",
    };
    let count = lines.len() as u16;
    let most = count.saturating_sub(area.height);
    let hidden = (at as u16).saturating_sub(area.height / 2).min(most);
    frame.render_widget(Paragraph::new(lines).scroll((hidden, 0)), area);
    let below = Rect { y: area.y.saturating_add(count + 1), ..area };
    let below = below.intersection(area).inner(Margin::new(1, 0));
    frame.render_widget(Paragraph::new(about).fg(FAINT).wrap(Wrap { trim: true }), below);
}

/// Room for the volts at the left of a lane.
const SCALE: u16 = 9;

fn draw_lanes(
    frame: &mut Frame,
    area: Rect,
    signals: Option<&Signals>,
    settings: Option<&Settings>,
    view: &View,
) {
    let shown: Vec<_> = (0..CHANNELS).filter(|&ch| view.shown[ch]).collect();
    if shown.is_empty() {
        return;
    }
    let [area, ruler] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let setup = signals.map_or(view.setup, |signals| signals.setup);
    let length = setup.width as f64 * setup.seconds_per_column();
    let step = tick(length, ruler.width.saturating_sub(SCALE));
    draw_ruler(frame, ruler, length, step);

    let rows = Layout::vertical(shown.iter().map(|_| Constraint::Fill(1))).split(area);
    for (&ch, &row) in shown.iter().zip(rows.iter()) {
        let [title, plot] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(row);
        let input = setup.inputs[ch];
        let mut words = vec![name(ch), format!("   {}", per_line(input.range)).fg(COLORS[ch])];
        if let Some(settings) = settings {
            words.push(format!("   {}", value(settings, Setting::Coupling(ch as u8))).fg(FAINT));
        }
        if input.offset != 0.0 {
            words.push(format!("   offset {} V", input.offset).fg(FAINT));
        }
        frame.render_widget(Line::from(words), title);

        let [scale, plot] =
            Layout::horizontal([Constraint::Length(SCALE), Constraint::Fill(1)]).areas(plot);
        let edge = |grid_lines: f32| {
            (grid_lines * input.range - input.offset * input.range / RANGES[0]) as f64
        };
        let (bottom, middle, top) = (edge(-2.0), edge(0.0), edge(2.0));
        // Each at the row of its line.
        let labels = match scale.height {
            0 | 1 => vec![],
            2 => vec![(top, 0), (bottom, 1)],
            rows => vec![(top, 0), (middle, rows / 2), (bottom, rows - 1)],
        };
        for (volts, y) in labels {
            let row = Rect { y: scale.y + y, height: 1, ..scale };
            let label = format!("{} V ", rounded(volts));
            frame.render_widget(Line::from(label).fg(FAINT).right_aligned(), row);
        }
        // A low lane has no room for all lines.
        let lines = if plot.height < 6 { 2 } else { 1 };
        let columns = signals.map_or(&[][..], |signals| &signals.columns[ch]);
        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .background_color(INK)
            .x_bounds([0.0, length])
            .y_bounds([bottom, top])
            .paint(|ctx| {
                let dots = (plot.width as usize * 2, plot.height as usize * 4);
                let spot = |i: usize, count: usize, from: f64, to: f64| {
                    from + (to - from) * i as f64 / (count.max(2) - 1) as f64
                };
                let across = (0..dots.0)
                    .step_by(4)
                    .flat_map(|x| (-2..=2).step_by(lines).map(move |line| (x, line as f32)))
                    .map(|(x, line)| (spot(x, dots.0, 0.0, length), edge(line)));
                let ticks = (1..).map(|i| i as f64 * step).take_while(|x| *x < length);
                let down = ticks.flat_map(|x| {
                    (0..dots.1).step_by(2).map(move |y| (x, spot(y, dots.1, bottom, top)))
                });
                let grid: Vec<_> = across.chain(down).collect();
                ctx.draw(&Points { coords: &grid, color: GRID });
                ctx.layer();
                // A bar at each dot, from the lowest to the highest of its columns.
                let columns: Vec<_> = joined(columns.iter().copied()).collect();
                let first = |x: usize| x * setup.width / dots.0.max(1);
                for x in 0..dots.0 {
                    let part = first(x)..first(x + 1).max(first(x) + 1).min(columns.len());
                    let Some(part) = columns.get(part).filter(|part| !part.is_empty()) else {
                        break;
                    };
                    let low = part.iter().map(|column| column.0).fold(f32::MAX, f32::min);
                    let high = part.iter().map(|column| column.1).fold(f32::MIN, f32::max);
                    let [low, high] = [low, high].map(|volts| (volts as f64).clamp(bottom, top));
                    let x = spot(x, dots.0, 0.0, length);
                    ctx.draw(&Stroke::new(x, low, x, high, COLORS[ch]));
                }
            });
        frame.render_widget(canvas, plot);
    }
}

/// A channel as it is called on the Scope.
fn name(channel: usize) -> Span<'static> {
    format!(" {}", INPUTS[channel]).fg(COLORS[channel]).bold()
}

/// A range as it is above a signal.
fn per_line(range: f32) -> String {
    if range < 1.0 { format!("{} mV/div", range * 1000.0) } else { format!("{range} V/div") }
}

/// Up to two decimals, without zeros at the end.
fn rounded(value: f64) -> f64 {
    // Adding zero turns -0 into 0.
    (value * 100.0).round() / 100.0 + 0.0
}

/// A round number of seconds between two lines, with room for its label.
fn tick(length: f64, width: u16) -> f64 {
    let least = length * 12.0 / width.max(1) as f64;
    let power = 10f64.powf(least.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().find(|step| step * power >= least);
    step.unwrap_or(10.0) * power
}

fn draw_ruler(frame: &mut Frame, area: Rect, length: f64, step: f64) {
    let plot = area.width.saturating_sub(SCALE);
    let (unit, scale) = if length < 1.0 { ("ms", 1000.0) } else { ("s", 1.0) };
    for i in 0.. {
        let seconds = i as f64 * step;
        let x = SCALE + (seconds / length * plot as f64) as u16;
        let label = format!("{} {unit}", rounded(seconds * scale));
        if seconds >= length || x + label.len() as u16 > area.width {
            break;
        }
        let spot = Rect { x: area.x + x, width: area.width - x, ..area };
        frame.render_widget(Line::from(label).fg(FAINT), spot);
    }
}

fn draw_table(frame: &mut Frame, area: Rect, signals: Option<&Signals>, view: &View) {
    let cells = |ch: usize| {
        let Some(signals) = signals else { return std::array::from_fn(|_| "-".into()) };
        let m = signals.measured[ch];
        let all = [Some(m.min), Some(m.max), m.mean, Some(m.peak_to_peak), m.rms];
        let [min, max, mean, peak, rms] = all.map(|v| volts(v, m.clipped, 2));
        // Without a decimal it fits beside the settings in a terminal of 90 columns.
        let high = m.frequency.filter(|f| *f >= 1000.0).map(|f| format!("{f:.0} Hz"));
        [min, max, mean, peak, rms, high.unwrap_or_else(|| hertz(m.frequency))]
    };
    let head = ["Vmin", "Vmax", "Vavg", "Vpp", "Vrms", "Freq"].map(String::from);
    draw_rows(frame, area, head, cells, view.shown);
}

/// Values of the channels below their names, over the whole width.
fn draw_rows<const N: usize>(
    frame: &mut Frame,
    area: Rect,
    head: [String; N],
    cells: impl Fn(usize) -> [String; N],
    shown: [bool; CHANNELS],
) {
    let cell = (area.width as usize).saturating_sub(6) / N;
    let row =
        |cells: [String; N]| cells.iter().map(|text| format!("{text:>cell$}")).collect::<String>();
    let mut lines = vec![Line::from(format!("      {}", row(head))).fg(FAINT)];
    for (ch, shown) in shown.into_iter().enumerate() {
        let line = Line::from(vec![name(ch), " ".into(), row(cells(ch)).fg(TEXT)]);
        lines.push(if shown { line } else { line.add_modifier(Modifier::DIM) });
    }
    frame.render_widget(Paragraph::new(lines), area);
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    use ratatui::{Terminal, backend::TestBackend};
    use serialport::{
        ClearBuffer, DataBits, FlowControl, Parity, Result as Serial, SerialPort, StopBits,
    };

    use super::*;
    use crate::link::{Batch, Link};

    /// A Scope with its original firmware, until it is unplugged.
    struct Original {
        answer: usize,
        unplugged: Arc<AtomicBool>,
    }

    impl Read for Original {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            if self.unplugged.load(Ordering::Relaxed) {
                return Err(io::Error::other("Unplugged."));
            }
            if self.answer == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let count = to.len().min(self.answer);
            // 257 millivolts everywhere.
            to[..count].fill(1);
            self.answer -= count;
            Ok(count)
        }
    }

    impl Write for Original {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // It does not answer what it does not know.
            if matches!(bytes, [.., 1 | 2, 0]) {
                self.answer = 768;
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[rustfmt::skip]
    impl SerialPort for Original {
        fn name(&self) -> Option<String> { None }
        fn baud_rate(&self) -> Serial<u32> { unimplemented!() }
        fn data_bits(&self) -> Serial<DataBits> { unimplemented!() }
        fn flow_control(&self) -> Serial<FlowControl> { unimplemented!() }
        fn parity(&self) -> Serial<Parity> { unimplemented!() }
        fn stop_bits(&self) -> Serial<StopBits> { unimplemented!() }
        fn timeout(&self) -> Duration { unimplemented!() }
        fn set_baud_rate(&mut self, _: u32) -> Serial<()> { unimplemented!() }
        fn set_data_bits(&mut self, _: DataBits) -> Serial<()> { unimplemented!() }
        fn set_flow_control(&mut self, _: FlowControl) -> Serial<()> { unimplemented!() }
        fn set_parity(&mut self, _: Parity) -> Serial<()> { unimplemented!() }
        fn set_stop_bits(&mut self, _: StopBits) -> Serial<()> { unimplemented!() }
        fn set_timeout(&mut self, _: Duration) -> Serial<()> { unimplemented!() }
        fn write_request_to_send(&mut self, _: bool) -> Serial<()> { unimplemented!() }
        fn write_data_terminal_ready(&mut self, _: bool) -> Serial<()> { unimplemented!() }
        fn read_clear_to_send(&mut self) -> Serial<bool> { unimplemented!() }
        fn read_data_set_ready(&mut self) -> Serial<bool> { unimplemented!() }
        fn read_ring_indicator(&mut self) -> Serial<bool> { unimplemented!() }
        fn read_carrier_detect(&mut self) -> Serial<bool> { unimplemented!() }
        fn bytes_to_read(&self) -> Serial<u32> { unimplemented!() }
        fn bytes_to_write(&self) -> Serial<u32> { unimplemented!() }
        fn clear(&self, _: ClearBuffer) -> Serial<()> { unimplemented!() }
        fn try_clone(&self) -> Serial<Box<dyn SerialPort>> { unimplemented!() }
        fn set_break(&self) -> Serial<()> { unimplemented!() }
        fn clear_break(&self) -> Serial<()> { unimplemented!() }
    }

    fn original() -> (Arc<AtomicBool>, Source) {
        let unplugged = Arc::new(AtomicBool::new(false));
        let port = Original { answer: 0, unplugged: unplugged.clone() };
        (unplugged, Source::Usb(Link::new(Box::new(port))))
    }

    fn demo(folder: PathBuf) -> Feed {
        let feed = Feed::start(|| Ok(Source::demo()), folder).unwrap();
        wait_for(&feed, |state| state.trace.is_some());
        feed
    }

    fn folder(name: &str) -> PathBuf {
        let folder = format!("labor-scope-tui-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[track_caller]
    fn wait_for(feed: &Feed, what: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !what(&lock(&feed.state)) {
            assert!(start.elapsed() < Duration::from_secs(5), "waited too long");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn drawn(width: u16, height: u16, state: &State, view: &View) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, state, view)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn text(buffer: &Buffer) -> String {
        let rows = buffer.content.chunks(buffer.area.width.max(1) as usize);
        rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n").collect()
    }

    /// The narrowest table: beside the settings in a terminal of 90 columns.
    #[test]
    fn values_do_not_touch() {
        let mut terminal = Terminal::new(TestBackend::new(60, 4)).unwrap();
        let cells = |_| ["-12.00 V"; 5].into_iter().chain(["24000 Hz"]).map(String::from);
        let cells = |ch| -> [String; 6] { std::array::from_fn(|i| cells(ch).nth(i).unwrap()) };
        let draw = |frame: &mut Frame| {
            draw_rows(frame, frame.area(), [const { String::new() }; 6], cells, [true; CHANNELS]);
        };
        terminal.draw(draw).unwrap();
        let row = format!(" CH 1 {}", " -12.00 V".repeat(5) + " 24000 Hz");
        assert_eq!(text(terminal.backend().buffer()).lines().nth(1), Some(row.as_str()));
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn number(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    /// As the Demo starts, but on this screen.
    fn known(screen: Screen) -> State {
        let mut settings = Source::demo().settings().unwrap().unwrap();
        settings.set(Setting::Screen, screen as i16);
        let mut state = State::new();
        state.follow(Some(settings));
        state
    }

    /// Opens a screen, and waits until the demo has shown enough for all of it.
    fn open(feed: &Feed, screen: Screen) {
        feed.send(Order::Set(Setting::Screen, screen as i16));
        wait_for(feed, |state| {
            let full = |meters: &Meters| meters.ready() && meters.note(0).is_some();
            state.screen == screen && (!state.watches() || state.meters.as_ref().is_some_and(full))
        });
    }

    #[test]
    fn keys() {
        let (mut view, state) = (View::new(Setup::default()), known(Screen::Scope));
        let step = |setting, up| Press::Send(Order::Step(setting, up));
        for code in [KeyCode::Char('q'), KeyCode::Char('Q'), KeyCode::Esc] {
            assert_eq!(view.press(key(code), &state), Press::Close);
        }
        let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert_eq!(view.press(control('c'), &state), Press::Close);
        assert_eq!(view.press(control('r'), &state), Press::Nothing);
        assert_eq!(view.press(key(KeyCode::Char('c')), &state), Press::Nothing);
        let released = KeyEvent { kind: KeyEventKind::Release, ..key(KeyCode::Char('q')) };
        assert_eq!(view.press(released, &state), Press::Nothing);

        assert_eq!(view.press(key(KeyCode::Char(' ')), &state), step(Setting::Run, true));
        assert_eq!(view.press(key(KeyCode::Char('r')), &state), Press::Send(Order::Record));
        assert_eq!(view.press(key(KeyCode::Right), &state), step(Setting::Time, true));
        view.press(key(KeyCode::Down), &state);
        assert_eq!(view.press(key(KeyCode::Left), &state), step(Setting::Width, false));
        for _ in 0..3 {
            view.press(key(KeyCode::Up), &state);
        }
        assert_eq!(view.setting(Screen::Scope), Some(Setting::Measure), "goes around");
        view.press(key(KeyCode::Char('2')), &state);
        assert_eq!(view.shown, [true, false, true]);

        // The original firmware has no settings to choose and no other screens.
        let unknown = State::new();
        for code in [KeyCode::Left, KeyCode::Down, KeyCode::Tab, KeyCode::F(3)] {
            assert_eq!(view.press(key(code), &unknown), Press::Nothing);
        }
        assert_eq!(view.setting(Screen::Scope), Some(Setting::Measure));
    }

    #[test]
    fn keys_of_the_other_screens() {
        let mut view = View::new(Setup::default());
        let mut press = |code, screen| view.press(key(code), &known(screen));
        let set = |setting, value| Press::Send(Order::Set(setting, value));
        let step = |setting, up| Press::Send(Order::Step(setting, up));
        assert_eq!(press(KeyCode::Tab, Screen::Scope), step(Setting::Screen, true));
        assert_eq!(press(KeyCode::BackTab, Screen::State), step(Setting::Screen, false));
        for (i, (screen, _)) in TABS.into_iter().enumerate() {
            let code = KeyCode::F(i as u8 + 1);
            assert_eq!(press(code, Screen::Tuner), set(Setting::Screen, screen as i16));
        }
        let space = KeyCode::Char(' ');
        assert_eq!(press(space, Screen::Lissajous), step(Setting::LissajousRun, true));
        assert_eq!(press(space, Screen::Spectrum), step(Setting::SpectrumRun, true));
        assert_eq!(press(space, Screen::Tuner), Press::Nothing);
        assert_eq!(press(KeyCode::Right, Screen::Spectrum), step(Setting::SpectrumChannel, true));
        assert_eq!(press(KeyCode::Char('3'), Screen::Tuner), set(Setting::TunerChannel, 2));
        assert_eq!(press(KeyCode::Char('x'), Screen::Voltmeter), Press::Send(Order::Reset));

        // The states.
        let send = |order| Press::Send(order);
        assert_eq!(press(KeyCode::Char('x'), Screen::State), Press::Nothing);
        assert_eq!(press(KeyCode::Char('l'), Screen::State), send(Order::Load(0)));
        press(KeyCode::Up, Screen::State);
        assert_eq!(press(KeyCode::Enter, Screen::State), send(Order::Load(7)));
        press(KeyCode::Up, Screen::State);
        assert_eq!(press(KeyCode::Char('s'), Screen::State), send(Order::Save(6)), "it is empty");
        press(KeyCode::Char('2'), Screen::State);
        let mut state = known(Screen::State);
        state.settings.as_mut().unwrap().device.states = 0b10;
        for (answer, then) in [('n', Press::Nothing), ('y', send(Order::Save(1)))] {
            assert_eq!(view.press(key(KeyCode::Char('s')), &state), Press::Nothing);
            let screen = text(&drawn(80, 24, &state, &view));
            assert!(screen.contains("State 2 is in use. Save over it? y yes"), "{screen}");
            assert_eq!(view.press(key(KeyCode::Char(answer)), &state), then);
            assert!(!text(&drawn(80, 24, &state, &view)).contains("Save over it?"));
        }
        assert_eq!(view.press(key(KeyCode::Char('y')), &state), Press::Nothing, "only once");
    }

    /// Only the coupling of a channel is on more than one screen.
    #[test]
    fn the_panel_has_every_setting_once() {
        let all = TABS.iter().flat_map(|(screen, _)| groups(*screen));
        let mut all: Vec<_> = all.flat_map(|(_, settings)| settings.iter().copied()).collect();
        all.push(Setting::Screen); // The tabs.
        for setting in Setting::ALL {
            let count = all.iter().filter(|one| **one == setting).count();
            let several = matches!(setting, Setting::Coupling(_));
            assert!(count == 1 || several && count > 1, "{setting:?} {count}");
        }
    }

    #[test]
    fn steps() {
        let mut settings = Source::demo().settings().unwrap().unwrap();
        let mut check = |setting, from, down, up| {
            settings.set(setting, from);
            let steps = [false, true].map(|up| stepped(&settings, setting, up));
            assert_eq!(steps, [down, up], "{setting:?} {from}");
        };
        check(Setting::Time, 1, 1, 2);
        check(Setting::Time, 7, 5, 10);
        check(Setting::Time, 2000, 1000, 2000);
        check(Setting::Level, 0, -100, 100);
        check(Setting::Level, -150, -200, -100);
        check(Setting::Offset(1), 20_000, 19_900, 20_000);
        check(Setting::Range(2), 0, 1, 0);
        check(Setting::Range(2), 7, 7, 6);
        check(Setting::Run, 1, 0, 0);
        check(Setting::Measure, 4, 3, 0);
        check(Setting::Width, 512, 256, 512);
        check(Setting::Position, 512, 496, 512);
        check(Setting::Scroll, -192, -192, -176);
        check(Setting::Width, 128, 128, 256);
        check(Setting::Scroll, 0, 0, 0);
        check(Setting::LissajousTime, 10, 10, 20);
        check(Setting::LissajousRange(1), 3, 4, 2);
        check(Setting::LissajousOffset(2), 50, 0, 100);
        check(Setting::SpectrumMax, 6000, 3000, 12_000);
        check(Setting::SpectrumBlock, 256, 256, 512);
        check(Setting::SpectrumTop, 1, 1, 2);
        check(Setting::SpectrumCursor, 127, 126, 127);
        check(Setting::Brightness, 75, 70, 80);
        check(Setting::NoTrigger, 5, 4, 5);
        check(Setting::TunerChannel, 0, 2, 1);
        // The first and the last tab are neighbours.
        check(Setting::Screen, 2, 8, 3);
        check(Setting::Screen, 8, 7, 2);
        // Wherever they start, all stay inside what the Scope takes.
        for setting in Setting::ALL {
            for up in [false, true] {
                let mut source = Source::demo();
                for _ in 0..30 {
                    let wanted = stepped(&source.settings().unwrap().unwrap(), setting, up);
                    let got = source.change(&[(setting, wanted)]).unwrap();
                    assert_eq!(got.get(setting), wanted, "{setting:?}");
                }
            }
        }
    }

    /// Every size, also those at which nothing fits.
    #[test]
    fn draws_at_any_size() {
        let feed = demo(folder("sizes"));
        wait_for(&feed, |state| state.settings.is_some());
        let mut view = View::new(Setup::default());
        let mut state = lock(&feed.state);
        for shown in [[true; 3], [false, true, false], [false; 3]] {
            view.shown = shown;
            for note in [None, Some("A long note, with many words in it. ".repeat(9))] {
                state.note = note;
                for width in [0, 1, 3, 9, 20, 33, 60, 89, 90, 400] {
                    for height in (0..20).chain([150]) {
                        drawn(width, height, &state, &view);
                    }
                }
            }
        }
        state.note = None;
        view.shown = [true; 3];
        for (width, height, panel, table) in
            [(60, 20, false, true), (89, 17, false, false), (90, 24, true, true)]
        {
            let buffer = drawn(width, height, &state, &view);
            let text = text(&buffer);
            assert_eq!(text.contains("Trigger"), panel, "{text}");
            assert_eq!(text.contains("Freq"), table, "{text}");
            // Without the panel the chosen setting still shows.
            assert!(text.contains("Time") && text.contains("‹ 1 ms ›"), "{text}");
            assert!(text.contains("Demo signals") && text.contains("q close"), "{text}");
            assert!(text.contains(" CH 3   5 V/div   DC") && text.contains("-10 V"), "{text}");
            // Dark everywhere, also in a light terminal.
            assert!(buffer.content.iter().all(|cell| cell.bg != Color::Reset), "{text}");
        }
        drop(state);
    }

    #[test]
    fn other_screens_draw_at_any_size() {
        let feed = demo(folder("screens"));
        let mut view = View::new(Setup::default());
        for (screen, name) in TABS {
            open(&feed, screen);
            let mut state = lock(&feed.state);
            let meters = state.meters.take();
            // Also before the first samples, and with every way to draw.
            for (meters, way) in [(None, 0), (meters, 1)] {
                state.meters = meters;
                let settings = state.settings.as_mut().unwrap();
                for setting in Setting::ALL {
                    use Setting::*;
                    if matches!(
                        setting,
                        SpectrumScale | SpectrumFrequency | LissajousDraw | VoltmeterMode
                    ) {
                        settings.set(setting, way);
                    }
                }
                settings.set(Setting::SpectrumCursor, 127 * way);
                settings.device.states = 0b101;
                for shown in [[true; 3], [false, true, false], [false; 3]] {
                    view.shown = shown;
                    for width in [0, 1, 2, 3, 9, 20, 33, 60, 80, 90, 120, 400] {
                        for height in (0..30).chain([36, 150]) {
                            drawn(width, height, &state, &view);
                        }
                    }
                }
            }
            view.shown = [true; 3];
            for (width, height) in [(40, 12), (80, 24), (120, 36)] {
                let buffer = drawn(width, height, &state, &view);
                let text = text(&buffer);
                assert!(text.contains(name) && text.contains("q close"), "{text}");
                assert!(buffer.content.iter().all(|cell| cell.bg != Color::Reset), "{text}");
            }
        }
    }

    #[test]
    fn the_other_screens_measure() {
        let feed = demo(folder("measure"));
        let view = View::new(Setup::default());
        let shown = |screen| {
            open(&feed, screen);
            text(&drawn(120, 36, &lock(&feed.state), &view))
        };
        let spectrum = shown(Screen::Spectrum);
        let near = [" 43", " 44"].iter().any(|hertz| spectrum.contains(hertz));
        assert!(spectrum.contains("Peak") && near, "{spectrum}");
        assert!(spectrum.contains("10 V") && spectrum.contains("20 kHz"), "{spectrum}");
        let tuner = shown(Screen::Tuner);
        assert!(tuner.contains("A4") && tuner.contains("In tune"), "{tuner}");
        let voltmeter = shown(Screen::Voltmeter);
        assert!(voltmeter.contains("Max") && voltmeter.contains("-12 V"), "{voltmeter}");
        let lissajous = shown(Screen::Lissajous);
        assert!(lissajous.contains("10 V") && lissajous.contains("X CH 1"), "{lissajous}");
        let settings = shown(Screen::Settings);
        assert!(settings.contains("Brightness") && settings.contains("V4"), "{settings}");
        assert!(settings.contains("2.0"), "{settings}");
        shown(Screen::Scope);
        wait_for(&feed, |state| state.meters.is_none());
    }

    #[test]
    fn follows_the_screen_of_the_scope() {
        let mut state = known(Screen::Spectrum);
        let mut settings = state.settings.unwrap();
        for other in [Screen::Menu, Screen::Calibration, Screen::ScreenSaver] {
            settings.set(Setting::Screen, other as i16);
            state.follow(Some(settings));
            assert_eq!(state.screen, Screen::Spectrum, "stays");
        }
        settings.set(Setting::Screen, Screen::Tuner as i16);
        state.follow(Some(settings));
        assert_eq!(state.screen, Screen::Tuner);
        // An older version 2 only tells about its scope screen, and the original nothing at all.
        settings.set(Setting::Screen, 0);
        for older in [Some(settings), None] {
            state.screen = Screen::Tuner;
            state.follow(older);
            assert_eq!(state.screen, Screen::Scope);
            let screen = text(&drawn(120, 36, &state, &View::new(Setup::default())));
            assert!(!screen.contains("Lissajous") && !screen.contains("tab screens"), "{screen}");
        }

        // From the menu, the next tab is the one next to what the view shows.
        let feed = demo(folder("follows"));
        open(&feed, Screen::Voltmeter);
        feed.send(Order::Set(Setting::Screen, Screen::Menu as i16));
        feed.send(Order::Step(Setting::Screen, true));
        wait_for(&feed, |state| state.screen == Screen::Tuner);
    }

    #[test]
    fn saves_and_loads_states() {
        let feed = demo(folder("states"));
        let note = |note: &str| wait_for(&feed, |state| state.note.as_deref() == Some(note));
        feed.send(Order::Load(1));
        note("State 2 of the Scope is empty.");
        assert!(lock(&feed.state).lost.is_none(), "that is not a lost Scope");
        feed.send(Order::Save(1));
        note("Saved state 2.");
        feed.send(Order::Step(Setting::Time, true));
        feed.send(Order::Load(1));
        note("Loaded state 2.");
        let settings = lock(&feed.state).settings.unwrap();
        assert_eq!((settings.device.states, settings.get(Setting::Time)), (0b10, 1));
    }

    #[test]
    fn changes_show_at_once() {
        let feed = demo(folder("changes"));
        for _ in 0..2 {
            feed.send(Order::Step(Setting::Time, true));
        }
        feed.send(Order::Step(Setting::Range(1), false));
        wait_for(&feed, |state| {
            state.trace.as_ref().and_then(|trace| trace.setup).is_some_and(|setup| {
                setup.time_ms == 5 && setup.inputs.map(|input| input.range) == [5.0, 4.0, 5.0]
            })
        });
        let text = text(&drawn(120, 40, &lock(&feed.state), &View::new(Setup::default())));
        assert!(text.contains("‹ 5 ms ›") && text.contains(" CH 2   4 V/div   DC"), "{text}");
        feed.send(Order::Step(Setting::Run, true));
        wait_for(&feed, |state| !state.running());
    }

    #[test]
    fn records() {
        let folder = folder("records");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("recording 1.wav"), "mine").unwrap();
        let feed = demo(folder.clone());
        let view = View::new(Setup::default());
        let seconds = |state: &State| state.recording.as_ref().map(|r| r.seconds);
        feed.send(Order::Record);
        wait_for(&feed, |state| seconds(state) > Some(0.3));
        let screen = text(&drawn(100, 30, &lock(&feed.state), &view));
        assert!(screen.contains("● REC 0:00") && screen.contains("440."), "{screen}");
        // Settings stay in sync during a recording.
        feed.send(Order::Step(Setting::Time, true));
        wait_for(&feed, |state| {
            Signals::new(state, &view).is_some_and(|signals| signals.setup.time_ms == 2)
        });
        feed.send(Order::Record);
        wait_for(&feed, |state| state.recording.is_none());
        let note = lock(&feed.state).note.clone().unwrap();
        assert!(note.starts_with("Saved 0.") && note.ends_with("recording 2.wav"), "{note}");
        assert!(text(&drawn(200, 30, &lock(&feed.state), &view)).contains("recording 2.wav"));

        // Closing the view finishes a recording too.
        feed.send(Order::Record);
        wait_for(&feed, |state| seconds(state) > Some(0.05));
        let state = feed.state.clone();
        drop(feed);
        assert!(lock(&state).note.as_ref().unwrap().ends_with("recording 3.wav"));
        assert_eq!(std::fs::read(folder.join("recording 1.wav")).unwrap(), b"mine");
        for name in ["recording 2.wav", "recording 3.wav"] {
            let bytes = std::fs::read(folder.join(name)).unwrap();
            assert_eq!(number(&bytes, 40), bytes.len() - 44, "{name}");
            assert!(bytes.len() > 44 + 12 * 48_048 / 20, "{name}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Other screens use the samples of the recording, and do not start them anew.
    #[test]
    fn records_through_all_screens() {
        let folder = folder("through");
        let feed = demo(folder.clone());
        open(&feed, Screen::Tuner);
        feed.send(Order::Record);
        wait_for(&feed, |state| state.recording.is_some());
        for (screen, _) in TABS {
            open(&feed, screen);
        }
        for order in [Order::Save(0), Order::Load(0)] {
            feed.send(order);
            wait_for(&feed, |state| state.note.as_ref().is_some_and(|n| n.contains("End the")));
            lock(&feed.state).note = None;
        }
        open(&feed, Screen::Spectrum);
        let seconds = lock(&feed.state).recording.as_ref().unwrap().seconds;
        feed.send(Order::Record);
        wait_for(&feed, |state| state.recording.is_none());
        let bytes = std::fs::read(folder.join("recording 1.wav")).unwrap();
        let volts = |i: usize| f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let first: Vec<_> = (44..bytes.len()).step_by(12).map(volts).collect();
        assert!(first.len() as f64 >= seconds * 48_048.0 - 1.0);
        // The sine has no jump anywhere.
        assert!(first.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.3));
        // And the screen goes on after it.
        let hertz = |state: &State| state.meters.as_ref().is_some_and(Meters::ready);
        wait_for(&feed, hertz);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_recording_stands_still_at_its_trigger() {
        let mut settings = Source::demo().settings().unwrap().unwrap();
        let mut timeline = Timeline::default();
        let sawtooth = |i: usize| [(i % 100) as i16 * 10 - 500, 0, 0];
        timeline.add(&Batch { frames: (0..3000).map(sawtooth).collect(), ..Default::default() });
        let setup = Setup::from(&settings);
        let at = start(&timeline, &settings, &setup);
        assert_eq!((at + 256) % 100, 50);
        assert!(at + setup.width <= 3000 && at + setup.width > 2900);
        // Nothing crosses this level.
        settings.set(Setting::Level, 5000);
        assert_eq!(start(&timeline, &settings, &setup), 3000 - setup.width);
        timeline = Timeline::default();
        assert_eq!(start(&timeline, &settings, &setup), 0);
    }

    #[test]
    fn a_recording_shows_ac_coupling_as_the_scope_does() {
        let mut settings = Source::demo().settings().unwrap().unwrap();
        settings.set(Setting::Coupling(0), 1);
        let setup = Setup::from(&settings);
        let signal = |i: usize| {
            let mv = (3000.0 + 50.0 * (i as f32 * 0.0575).sin()) as i16;
            [mv, mv, 0]
        };
        let phase = |samples: usize| {
            let mut recording = Recording::new();
            let mut frames: Vec<_> = (0..samples).map(signal).collect();
            frames.chunks_mut(126).for_each(|part| recording.couple(part, &settings));
            let end = frames[samples - 2000..].iter();
            assert!(end.clone().all(|f| f[0].abs() < 60 && f[1] > 2900), "only channel 1");
            recording.newest.add(&Batch { frames, ..Default::default() });
            (start(&recording.newest, &settings, &setup) as f32 * 0.0575 / std::f32::consts::TAU)
                .fract()
        };
        let (one, other) = (phase(30_000), phase(30_100));
        let apart = (one - other).abs();
        assert!(apart.min(1.0 - apart) < 0.02, "{one} {other}");
    }

    #[test]
    fn the_original_firmware() {
        let folder = folder("original");
        let feed = Feed::start(|| Ok(original().1), folder.clone()).unwrap();
        wait_for(&feed, |state| state.trace.is_some());
        let mut view = View::new(Setup { time_ms: 20, ..Setup::default() });
        view.setup.inputs[1].range = 0.5;
        view.setup.inputs[2].offset = 1.5;
        let screen = text(&drawn(120, 30, &lock(&feed.state), &view));
        assert!(screen.contains("original firmware") && screen.contains("20ms"), "{screen}");
        assert!(
            screen.contains(" CH 2   500 mV/div") && screen.contains("offset 1.5 V"),
            "{screen}"
        );
        assert!(screen.contains("0.03 V"), "0.257 V at a tenth of the range: {screen}");
        assert!(!screen.contains("Trigger") && !screen.contains("Coupling"), "{screen}");

        feed.send(Order::Record);
        wait_for(&feed, |state| state.note.is_some());
        assert!(lock(&feed.state).note.as_ref().unwrap().contains("cannot record without gaps"));
        assert!(lock(&feed.state).lost.is_none() && !folder.exists());
        // It cannot be stopped from here, but the picture can.
        for running in [false, true] {
            feed.send(Order::Step(Setting::Run, true));
            wait_for(&feed, |state| state.running() == running);
        }
        drop(feed);
    }

    #[test]
    fn finds_a_lost_scope_again() {
        let (unplugged, scope) = original();
        let (mut scope, tries) = (Some(scope), Arc::new(AtomicUsize::new(0)));
        let count = tries.clone();
        let open = move || match count.fetch_add(1, Ordering::Relaxed) {
            0 => Err(io::Error::other("No Labor Scope found.")),
            1 => Ok(scope.take().unwrap()),
            _ => Ok(Source::demo()),
        };
        let feed = Feed::start(open, PathBuf::new()).unwrap();
        let view = View::new(Setup::default());
        wait_for(&feed, |state| state.lost.as_deref() == Some("No Labor Scope found."));
        let screen = text(&drawn(60, 20, &lock(&feed.state), &view));
        assert!(screen.contains("No Scope") && screen.contains("No Labor Scope found."));
        wait_for(&feed, |state| state.lost.is_none());
        unplugged.store(true, Ordering::Relaxed);
        wait_for(&feed, |state| state.lost.as_deref() == Some("Unplugged."));
        feed.send(Order::Record);
        wait_for(&feed, |state| state.lost.is_none() && state.demo && state.settings.is_some());
        assert_eq!(tries.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn says_when_the_picture_stands_still() {
        let (mut state, setup) = (State::new(), Setup::default());
        assert_eq!(state.trouble(&setup), Some("Looking for the Labor Scope..."));
        state.lost = None;
        assert_eq!(state.trouble(&setup), None);
        state.changed -= Duration::from_secs(4);
        assert!(state.trouble(&setup).unwrap().starts_with("No new picture."));
        // One picture takes 11 seconds here.
        assert_eq!(state.trouble(&Setup { time_ms: 1000, ..setup }), None);
        state.held = true;
        assert_eq!(state.trouble(&setup), None);
    }

    #[test]
    fn colors_for_old_terminals() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 3, 1));
        for (cell, color) in buffer.content.iter_mut().zip([ORANGE, FAINT, COLORS[0]]) {
            cell.set_fg(color).set_bg(BACK);
        }
        reduce_colors(&mut buffer);
        let colors: Vec<_> = buffer.content.iter().map(|cell| (cell.fg, cell.bg)).collect();
        assert_eq!(colors, [214, 248, 231].map(|fg| (Color::Indexed(fg), Color::Indexed(234))));
    }

    /// Writes the buffers for a script that makes pictures of them.
    #[test]
    #[ignore = "only to look at"]
    fn pictures() {
        let to = PathBuf::from(std::env::var("PICTURES").unwrap());
        let save = |name: &str, width, height, state: &State, view: &View| {
            let buffer = drawn(width, height, state, view);
            let color = |color| match color {
                Color::Rgb(r, g, b) => format!("{r:02x}{g:02x}{b:02x}"),
                other => panic!("{other}"),
            };
            let cells: Vec<_> = buffer
                .content
                .iter()
                .map(|c| {
                    let bits = c.modifier.bits();
                    serde_json::json!([c.symbol(), color(c.fg), color(c.bg), bits])
                })
                .collect();
            let json = serde_json::json!({"width": width, "height": height, "cells": cells});
            std::fs::write(to.join(format!("{name}.json")), json.to_string()).unwrap();
        };
        let mut view = View::new(Setup::default());
        let feed = demo(to.clone());
        save("small", 60, 20, &lock(&feed.state), &view);
        save("usual", 120, 40, &lock(&feed.state), &view);
        save("low", 90, 24, &lock(&feed.state), &view);
        save("large", 220, 70, &lock(&feed.state), &view);
        save("tiny", 30, 9, &lock(&feed.state), &view);
        for _ in 0..3 {
            feed.send(Order::Step(Setting::Time, true));
        }
        feed.send(Order::Record);
        wait_for(&feed, |state| state.recording.as_ref().is_some_and(|r| r.seconds > 1.5));
        view.shown[1] = false;
        save("recording", 120, 36, &lock(&feed.state), &view);
        feed.send(Order::Record);
        wait_for(&feed, |state| state.recording.is_none());
        save("saved", 60, 20, &lock(&feed.state), &view);
        view.shown[1] = true;
        open(&feed, Screen::Spectrum);
        for (setting, value) in [
            (Setting::SpectrumBlock, 4096),
            (Setting::SpectrumScale, 1),
            (Setting::SpectrumFrequency, 1),
        ] {
            feed.send(Order::Set(setting, value));
        }
        std::thread::sleep(Duration::from_secs(1));
        lock(&feed.state).note = None;
        save("spectrum", 120, 36, &lock(&feed.state), &view);
        let feed = Feed::start(|| Ok(original().1), to.clone()).unwrap();
        wait_for(&feed, |state| state.trace.is_some());
        save("original", 80, 24, &lock(&feed.state), &view);
        save("lost", 80, 24, &State::new(), &view);
    }
}
