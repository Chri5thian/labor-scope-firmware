//! The live view in the terminal. A thread of its own reads the Scope, so that a slow terminal
//! never costs a recording any samples.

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
    record::Tape,
    settings::{self, Setting, Settings},
    timeline::Timeline,
    trace::{CHANNELS, COLUMNS, Measured, RANGES, SAMPLE_RATE, Setup, Trace, WIDTHS},
};

const BACK: Color = Color::from_u32(0x12161b);
const PANEL: Color = Color::from_u32(0x1b2127);
const CHOSEN: Color = Color::from_u32(0x343e47);
const GRID: Color = Color::from_u32(0x38424c);
const TEXT: Color = Color::from_u32(0xe9ecec);
const FAINT: Color = Color::from_u32(0x9aa5ad);
const ORANGE: Color = Color::from_u32(0xff9d2e);
const RED: Color = Color::from_u32(0xff5a48);
const COLORS: [Color; CHANNELS] = [Color::from_u32(0xffffff), ORANGE, RED];

/// The settings in the order of the panel.
const GROUPS: [(&str, &[Setting]); 6] = [
    ("Scope", &[Setting::Run, Setting::Time, Setting::Width]),
    (
        "Trigger",
        &[Setting::Mode, Setting::Edge, Setting::Level, Setting::Source, Setting::Position],
    ),
    ("Channel 1", &[Setting::Range(0), Setting::Offset(0), Setting::Coupling(0)]),
    ("Channel 2", &[Setting::Range(1), Setting::Offset(1), Setting::Coupling(1)]),
    ("Channel 3", &[Setting::Range(2), Setting::Offset(2), Setting::Coupling(2)]),
    (
        "Screen",
        &[Setting::Channel, Setting::Show, Setting::Scroll, Setting::Grid, Setting::Measure],
    ),
];

const TIMES: [i16; 11] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000];

/// From this size on there is room for the panel, and for the table.
const PANEL_FROM: u16 = 90;
const TABLE_FROM: u16 = 18;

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
            lost: Some("Looking for the Labor Scope...".into()),
            demo: false,
            held: false,
            changed: Instant::now(),
            recording: None,
            note: None,
        }
    }

    fn running(&self) -> bool {
        self.settings.map_or(!self.held, |settings| settings.get(Setting::Run) != 0)
    }

    /// Why there is no new picture, if so.
    fn trouble(&self, setup: &Setup) -> Option<&str> {
        // A slow Time setting can take minutes for one picture.
        let picture = Duration::from_secs_f64(setup.width as f64 * setup.seconds_per_column());
        let late = self.changed.elapsed() > picture * 2 + RETRY * 3;
        self.lost.as_deref().or_else(|| {
            (late && self.running() && self.recording.is_none()).then_some(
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
        Setting::Level | Setting::Offset(_) => along(100, -20_000, 20_000),
        // The list starts with the largest.
        Setting::Range(_) => (now + if up { -1 } else { 1 }).clamp(0, RANGES.len() as i16 - 1),
        Setting::Run | Setting::Coupling(_) => around(2),
        Setting::Channel | Setting::Source | Setting::Mode | Setting::Edge => around(3),
        Setting::Show | Setting::Grid => around(4),
        Setting::Measure => around(5),
        _ => now,
    }
}

/// Reads the Scope, and does what the keys ask of it.
struct Reader<F> {
    open: F,
    folder: PathBuf,
    source: Option<Source>,
    tape: Option<(PathBuf, Tape)>,
    /// When the settings were last read during a recording.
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
                let now = source.settings()?;
                let change = |now| source.change(&[(setting, stepped(&now, setting, up))]);
                let now = now.map(change).transpose()?;
                let mut state = lock(&self.state);
                state.held ^= now.is_none() && setting == Setting::Run;
                state.settings = now;
            }
            Order::Record if self.tape.is_some() => self.finish(None),
            Order::Record => {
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

    /// Reads a picture, or samples during a recording.
    fn step(&mut self) -> io::Result<()> {
        let source = match &mut self.source {
            Some(source) => source,
            None => self.source.insert((self.open)()?),
        };
        let Some((_, tape)) = &mut self.tape else {
            let (trace, settings) = (source.read()?, source.settings()?);
            let mut state = lock(&self.state);
            (state.lost, state.demo) = (None, matches!(source, Source::Demo(_)));
            state.settings = settings;
            if !state.held && state.trace.as_ref() != Some(&trace) {
                (state.trace, state.changed) = (Some(trace), Instant::now());
            }
            return Ok(());
        };
        let mut batch = source.samples()?;
        if let Err(e) = tape.add(&batch) {
            self.finish(Some(&e));
            return Ok(());
        }
        let seconds = tape.done.seconds();
        let settings = if self.synced.elapsed() > SYNC {
            self.synced = Instant::now();
            source.settings()?
        } else {
            None
        };
        let mut state = lock(&self.state);
        let settings = settings.or(state.settings);
        state.settings = settings;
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
            let (source, tape, synced) = (None, None, Instant::now());
            Reader { open, folder, source, tape, synced, state: shared }.work(receive)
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
    /// The chosen setting, counted in [`GROUPS`].
    chosen: usize,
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
        Self { setup, shown: [true; CHANNELS], chosen: 1 }
    }

    fn setting(&self) -> Setting {
        let mut all = GROUPS.iter().flat_map(|(_, settings)| *settings);
        *all.nth(self.chosen).unwrap_or(&Setting::Time)
    }

    /// Settings can only be changed if they are `known`.
    fn press(&mut self, key: KeyEvent, known: bool) -> Press {
        let count = Setting::ALL.len();
        if key.kind == KeyEventKind::Release {
            return Press::Nothing;
        }
        // The terminal sends Ctrl+C as a key during the live view.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            let closes = matches!(key.code, KeyCode::Char('c' | 'C'));
            return if closes { Press::Close } else { Press::Nothing };
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Press::Close,
            KeyCode::Char(' ') => return Press::Send(Order::Step(Setting::Run, true)),
            KeyCode::Char('r' | 'R') => return Press::Send(Order::Record),
            KeyCode::Char(lane @ '1'..='3') => self.shown[lane as usize - '1' as usize] ^= true,
            KeyCode::Up if known => self.chosen = (self.chosen + count - 1) % count,
            KeyCode::Down if known => self.chosen = (self.chosen + 1) % count,
            KeyCode::Left | KeyCode::Right if known => {
                return Press::Send(Order::Step(self.setting(), key.code == KeyCode::Right));
            }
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
                let pressed = view.press(key, state.settings.is_some());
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
    let signals = Signals::new(state, view);
    let setup = signals.as_ref().map_or(view.setup, |signals| signals.setup);
    let with_panel = area.width >= PANEL_FROM && state.settings.is_some();
    let [head, middle, foot] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)])
            .areas(area);
    draw_head(frame, head, state);
    draw_keys(frame, foot, state);

    let panel = if with_panel { 30 } else { 0 };
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(panel)]).areas(middle);
    if let Some(settings) = &state.settings {
        draw_panel(frame, right, settings, view);
    }

    let trouble = state.trouble(&setup);
    let status = status(state, view, &setup, with_panel);
    let room = left.width.saturating_sub(2);
    let table = if area.height >= TABLE_FROM { 1 + CHANNELS as u16 } else { 0 };
    let [banner, lanes, table, below] = Layout::vertical([
        Constraint::Length(trouble.map_or(0, |text| height(text, room))),
        Constraint::Fill(1),
        Constraint::Length(table),
        Constraint::Length(height(&status.to_string(), room)),
    ])
    .areas(left);
    let wrapped = |line| Paragraph::new(line).wrap(Wrap { trim: true });
    if let Some(trouble) = trouble {
        let line = Line::from(trouble).fg(ORANGE);
        frame.render_widget(wrapped(line), banner.inner(Margin::new(1, 0)));
    }
    draw_lanes(frame, lanes, signals.as_ref(), state.settings.as_ref(), view);
    draw_table(frame, table, signals.as_ref(), view);
    frame.render_widget(wrapped(status), below.inner(Margin::new(1, 0)));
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

/// One line about what is not in sight otherwise.
fn status<'a>(state: &'a State, view: &View, setup: &Setup, with_panel: bool) -> Line<'a> {
    if let Some(note) = &state.note {
        return Line::from(note.as_str());
    }
    match &state.settings {
        Some(_) if with_panel => Line::default(),
        // Without the panel the chosen setting is here.
        Some(settings) => {
            let setting = view.setting();
            let value = settings::text(setting, settings.get(setting));
            let name = settings::name(setting);
            Line::from(vec![name.fg(FAINT), "  ‹ ".fg(ORANGE), value.fg(TEXT), " ›".fg(ORANGE)])
        }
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

fn draw_keys(frame: &mut Frame, area: Rect, state: &State) {
    let space = match (state.settings.is_some(), state.running()) {
        (true, true) => "stop",
        (true, false) => "run",
        (false, true) => "hold",
        (false, false) => "live",
    };
    let mut keys = vec![("space", space), ("1-3", "lanes")];
    if state.settings.is_some() {
        keys.push(("↑↓←→", "settings"));
        keys.push(("r", if state.recording.is_some() { "end" } else { "record" }));
    }
    keys.push(("q", "close"));
    let spans = keys.into_iter().flat_map(|(key, what)| {
        [" ".into(), key.fg(TEXT).bold(), " ".into(), what.fg(FAINT), " ".into()]
    });
    frame.render_widget(Line::from_iter(spans).style(Style::new().bg(PANEL)), area);
}

fn draw_panel(frame: &mut Frame, area: Rect, settings: &Settings, view: &View) {
    frame.render_widget(Block::new().style(Style::new().bg(PANEL)), area);
    let area = area.inner(Margin::new(1, 0));
    let width = area.width as usize;
    let (mut lines, mut at) = (Vec::new(), 0);
    // The blank lines go first when it is small.
    let blanks = area.height as usize >= Setting::ALL.len() + 2 * GROUPS.len() - 1;
    for (title, group) in GROUPS {
        if blanks && !lines.is_empty() {
            lines.push(Line::default());
        }
        let color = match group[0] {
            Setting::Range(ch) => COLORS[ch as usize],
            _ => TEXT,
        };
        lines.push(Line::from(format!(" {title}")).fg(color).bold());
        for &setting in group {
            let (name, value) =
                (settings::name(setting), settings::text(setting, settings.get(setting)));
            let chosen = setting == view.setting();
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
    let most = lines.len().saturating_sub(area.height as usize);
    let hidden = at.saturating_sub(area.height as usize / 2).min(most);
    frame.render_widget(Paragraph::new(lines).scroll((hidden as u16, 0)), area);
}

/// Room for the volts at the left of a lane.
const SCALE: u16 = 8;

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
        let range = RANGES.iter().position(|range| *range == input.range).unwrap_or(0);
        let mut words = vec![
            format!(" {} ", ch + 1).fg(BACK).bg(COLORS[ch]).bold(),
            format!("  {}", settings::text(Setting::Range(0), range as i16)).fg(TEXT),
        ];
        if let Some(settings) = settings {
            let coupling = Setting::Coupling(ch as u8);
            let coupling = settings::text(coupling, settings.get(coupling));
            words.push(format!("  {coupling}").fg(FAINT));
        }
        if input.offset != 0.0 {
            words.push(format!("  offset {}V", input.offset).fg(FAINT));
        }
        frame.render_widget(Line::from(words).style(Style::new().bg(PANEL)), title);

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
            // Adding zero turns -0 into 0.
            let volts = (volts * 100.0).round() / 100.0 + 0.0;
            frame.render_widget(Line::from(format!("{volts}V ")).fg(FAINT).right_aligned(), row);
        }
        // A low lane has no room for all lines.
        let lines = if plot.height < 6 { 2 } else { 1 };
        let columns = signals.map_or(&[][..], |signals| &signals.columns[ch]);
        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .background_color(BACK)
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
                // Through both ends of each column, so that dense signals show as a band.
                let ends = columns.iter().enumerate().flat_map(|(i, &(low, high))| {
                    let x = (i as f64 + 0.5) * setup.seconds_per_column();
                    [low, high].map(|v| (x, (v as f64).clamp(bottom, top)))
                });
                for ((x1, y1), (x2, y2)) in ends.clone().zip(ends.skip(1)) {
                    ctx.draw(&Stroke::new(x1, y1, x2, y2, COLORS[ch]));
                }
            });
        frame.render_widget(canvas, plot);
    }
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
        // Up to two decimals, without zeros at the end.
        let label = format!("{}{unit}", (seconds * scale * 100.0).round() / 100.0);
        if seconds >= length || x + label.len() as u16 > area.width {
            break;
        }
        let spot = Rect { x: area.x + x, width: area.width - x, ..area };
        frame.render_widget(Line::from(label).fg(FAINT), spot);
    }
}

fn draw_table(frame: &mut Frame, area: Rect, signals: Option<&Signals>, view: &View) {
    let row = |first: &str, cells: [String; 6]| {
        let [min, max, mean, peak, rms, frequency] = cells;
        format!("{first:>3}{min:>9}{max:>9}{mean:>9}{peak:>9}{rms:>9}{frequency:>11}")
    };
    let head = row("", ["min", "max", "mean", "p-p", "rms", "frequency"].map(String::from));
    let mut lines = vec![Line::from(head).fg(FAINT)];
    for (ch, color) in COLORS.into_iter().enumerate() {
        let cells = signals.map_or_else(
            || std::array::from_fn(|_| "-".into()),
            |signals| {
                let m = signals.measured[ch];
                let all = [Some(m.min), Some(m.max), m.mean, Some(m.peak_to_peak), m.rms];
                let [min, max, mean, peak, rms] = all.map(|v| volts(v, m.clipped, 2));
                [min, max, mean, peak, rms, hertz(m.frequency)]
            },
        );
        let line = Line::from(row(&(ch + 1).to_string(), cells)).fg(color);
        lines.push(if view.shown[ch] { line } else { line.add_modifier(Modifier::DIM) });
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

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn number(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn keys() {
        let mut view = View::new(Setup::default());
        let step = |setting, up| Press::Send(Order::Step(setting, up));
        for code in [KeyCode::Char('q'), KeyCode::Char('Q'), KeyCode::Esc] {
            assert_eq!(view.press(key(code), true), Press::Close);
        }
        let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert_eq!(view.press(control('c'), true), Press::Close);
        assert_eq!(view.press(control('r'), true), Press::Nothing);
        assert_eq!(view.press(key(KeyCode::Char('c')), true), Press::Nothing);
        let released = KeyEvent { kind: KeyEventKind::Release, ..key(KeyCode::Char('q')) };
        assert_eq!(view.press(released, true), Press::Nothing);

        assert_eq!(view.press(key(KeyCode::Char(' ')), true), step(Setting::Run, true));
        assert_eq!(view.press(key(KeyCode::Char('r')), true), Press::Send(Order::Record));
        assert_eq!(view.press(key(KeyCode::Right), true), step(Setting::Time, true));
        view.press(key(KeyCode::Down), true);
        assert_eq!(view.press(key(KeyCode::Left), true), step(Setting::Width, false));
        for _ in 0..3 {
            view.press(key(KeyCode::Up), true);
        }
        assert_eq!(view.setting(), Setting::Measure, "goes around");
        assert_eq!(view.press(key(KeyCode::Left), false), Press::Nothing);
        view.press(key(KeyCode::Down), false);
        assert_eq!(view.setting(), Setting::Measure);

        view.press(key(KeyCode::Char('2')), true);
        assert_eq!(view.shown, [true, false, true]);
    }

    #[test]
    fn the_panel_has_every_setting_once() {
        let all: Vec<_> = GROUPS.iter().flat_map(|(_, settings)| *settings).collect();
        assert_eq!(all.len(), Setting::ALL.len());
        assert!(Setting::ALL.iter().all(|setting| all.contains(&setting)));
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
            assert_eq!(text.contains("frequency"), table, "{text}");
            // Without the panel the chosen setting still shows.
            assert!(text.contains("time") && text.contains("‹ 1ms ›"), "{text}");
            assert!(text.contains("Demo signals") && text.contains("q close"), "{text}");
            assert!(text.contains(" 3   5V  dc") && text.contains("-10V"), "{text}");
            // Dark everywhere, also in a light terminal.
            assert!(buffer.content.iter().all(|cell| cell.bg != Color::Reset), "{text}");
        }
        drop(state);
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
        assert!(text.contains("‹ 5ms ›") && text.contains(" 2   4V  dc"), "{text}");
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
        assert!(screen.contains(" 2   500mV") && screen.contains("offset 1.5V"), "{screen}");
        assert!(screen.contains("0.03 V"), "0.257 V at a tenth of the range: {screen}");
        assert!(!screen.contains("Trigger") && !screen.contains("coupling"), "{screen}");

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
        assert_eq!(colors, [214, 248, 231].map(|fg| (Color::Indexed(fg), Color::Indexed(233))));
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
        let feed = Feed::start(|| Ok(original().1), to.clone()).unwrap();
        wait_for(&feed, |state| state.trace.is_some());
        save("original", 80, 24, &lock(&feed.state), &view);
        save("lost", 80, 24, &State::new(), &view);
    }
}
