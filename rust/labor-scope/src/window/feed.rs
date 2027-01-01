//! Talks to the Scope on a thread of its own, so that the window never waits for it.

use std::{
    io,
    ops::Range,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use gpui::SharedString;

use crate::{
    cli::Connection,
    link::{Batch, Source},
    meters::{Amplitudes, Level, Meters, Note},
    record::{Recorded, Recorder, Tape, Taped},
    settings::{Device, Screen, Setting, Settings},
    timeline::Timeline,
    trace::{CHANNELS, SAMPLE_RATE, Setup, Trace},
};

const RETRY: Duration = Duration::from_secs(1);
/// How often to look at the picture and the settings during a recording. The samples go first.
const LOOK: Duration = Duration::from_millis(100);
/// The longest recording that stays in memory: 20 minutes take 350 MB.
pub const LONGEST: usize = 20 * 60 * SAMPLE_RATE as usize;

/// What the thread needs of a Scope, so that the tests can do without one.
trait Scope {
    fn demo(&self) -> bool;
    fn read(&mut self) -> io::Result<Trace>;
    fn settings(&mut self) -> io::Result<Option<Settings>>;
    fn change(&mut self, changes: &[(Setting, i16)]) -> io::Result<Settings>;
    fn load_state(&mut self, slot: u8) -> io::Result<Settings>;
    fn save_state(&mut self, slot: u8) -> io::Result<Settings>;
    fn reset_voltmeter(&mut self) -> io::Result<()>;
    fn start_recording(&mut self) -> io::Result<()>;
    fn start_watching(&mut self) -> io::Result<()>;
    fn samples(&mut self) -> io::Result<Batch>;
    fn stop_recording(&mut self) -> io::Result<()>;
}

impl Scope for Source {
    fn demo(&self) -> bool {
        matches!(self, Source::Demo(_))
    }

    fn read(&mut self) -> io::Result<Trace> {
        self.read()
    }

    fn settings(&mut self) -> io::Result<Option<Settings>> {
        self.settings()
    }

    fn change(&mut self, changes: &[(Setting, i16)]) -> io::Result<Settings> {
        self.change(changes)
    }

    fn load_state(&mut self, slot: u8) -> io::Result<Settings> {
        self.load_state(slot)
    }

    fn save_state(&mut self, slot: u8) -> io::Result<Settings> {
        self.save_state(slot)
    }

    fn reset_voltmeter(&mut self) -> io::Result<()> {
        self.reset_voltmeter()
    }

    fn start_recording(&mut self) -> io::Result<()> {
        self.start_recording()
    }

    fn start_watching(&mut self) -> io::Result<()> {
        self.start_watching()
    }

    fn samples(&mut self) -> io::Result<Batch> {
        self.samples()
    }

    fn stop_recording(&mut self) -> io::Result<()> {
        self.stop_recording()
    }
}

#[derive(Clone)]
enum Link {
    Searching,
    Lost(SharedString),
    Connected { demo: bool },
}

/// How far a recording is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Of the original firmware: seconds and pictures so far.
    Pictures(u64, usize),
    Samples(usize),
}

/// A recording without gaps, in memory. It stays after the end, until the next one.
#[derive(Clone)]
pub struct Take {
    timeline: Arc<Mutex<Timeline>>,
}

impl Take {
    /// The reader needs it too, so only for a moment.
    pub fn timeline(&self) -> MutexGuard<'_, Timeline> {
        lock(&self.timeline)
    }

    /// Writes a part to a new file, in steps that do not keep the reader waiting.
    pub fn save(&self, mut part: Range<usize>, path: PathBuf) -> io::Result<(PathBuf, Done)> {
        let mut tape = Tape::create(&path, false)?;
        // For a part that starts where samples are missing.
        tape.last = self.timeline().frames().get(part.start).copied().unwrap_or_default();
        let mut result = Ok(());
        while result.is_ok() && !part.is_empty() {
            let batch = next_batch(&self.timeline(), part.clone());
            part.start += batch.lost as usize + batch.frames.len();
            result = tape.add(&batch);
        }
        Ok((path, Done::Samples(tape.end(result)?)))
    }
}

/// The first samples of a part, up to a gap, so that the file gets the same gaps.
fn next_batch(timeline: &Timeline, part: Range<usize>) -> Batch {
    const MOST: usize = 1 << 16;
    let filled = |lost: Option<u64>| lost.unwrap_or(0) as usize;
    // Two gaps can be at the same place: one that the computer knows of, and one of the Scope.
    let after = |at| timeline.gaps.iter().find(move |gap| gap.at > at);
    let lost = match after(part.start) {
        Some(gap) if gap.at - filled(gap.lost) <= part.start => gap.at.min(part.end) - part.start,
        _ => 0,
    };
    let start = part.start + lost;
    let until = after(start).map_or(part.end, |gap| gap.at - filled(gap.lost));
    let end = until.min(part.end).min(start + MOST);
    let gap = timeline.gaps.iter().any(|gap| gap.at == start && gap.lost.is_none());
    Batch { frames: timeline.frames()[start..end].to_vec(), lost: lost as u64, gap }
}

/// What the other measuring screens show, for all channels.
pub struct Readings {
    pub amplitudes: [Amplitudes; CHANNELS],
    /// Right and up, from old to new: one line of the grid is 5.
    pub figure: Vec<[f32; 2]>,
    pub mean: [Level; CHANNELS],
    pub rms: [Level; CHANNELS],
    pub notes: [Option<Note>; CHANNELS],
}

impl Readings {
    fn of(meters: &Meters) -> Self {
        use std::array::from_fn;
        Self {
            amplitudes: from_fn(|ch| meters.amplitudes(ch).clone()),
            figure: meters.lissajous().collect(),
            mean: from_fn(|ch| meters.mean(ch)),
            rms: from_fn(|ch| meters.rms(ch)),
            notes: from_fn(|ch| meters.note(ch)),
        }
    }
}

/// What the Scope can do besides changing a setting. The slots of its states count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Load(u8),
    Save(u8),
    ResetVoltmeter,
}

/// What the window shows.
#[derive(Clone)]
pub struct State {
    pub trace: Option<Trace>,
    link: Link,
    /// When the picture last changed.
    changed: Instant,
    /// As the Scope said last. None with the original firmware, or before the first connection.
    settings: Option<Settings>,
    /// The Scope has its original firmware, which does not send its settings.
    pub original: bool,
    /// Changes that the Scope has not answered yet.
    wanted: Vec<(Setting, i16)>,
    pub recording: Option<Progress>,
    /// Empty until the first one.
    pub take: Option<Take>,
    /// None until a screen needed them.
    pub readings: Option<Arc<Readings>>,
}

impl State {
    fn new() -> Self {
        Self {
            trace: None,
            link: Link::Searching,
            changed: Instant::now(),
            settings: None,
            original: false,
            wanted: Vec::new(),
            recording: None,
            take: Some(Take { timeline: Arc::default() }),
            readings: None,
        }
    }

    pub fn connected(&self) -> bool {
        matches!(self.link, Link::Connected { .. })
    }

    pub fn link_name(&self) -> &'static str {
        match self.link {
            Link::Connected { demo: true } => "Demo signals",
            Link::Connected { demo: false } => "Connected",
            _ => "No Scope",
        }
    }

    /// What a setting is, or will be as soon as the Scope has answered.
    pub fn value(&self, setting: Setting) -> Option<i16> {
        let wanted = self.wanted.iter().find(|(wanted, _)| *wanted == setting);
        wanted.map(|(_, value)| *value).or_else(|| Some(self.settings?.get(setting)))
    }

    /// The newest version 2, which has all screens of the Scope.
    pub fn complete(&self) -> bool {
        self.settings.is_some_and(|settings| settings.is_complete())
    }

    pub fn device(&self) -> Option<Device> {
        Some(self.settings.filter(Settings::is_complete)?.device)
    }

    /// Why there is no new picture, if so.
    pub fn message(&self, setup: &Setup) -> Option<SharedString> {
        match &self.link {
            Link::Searching => return Some("Looking for the Labor Scope...".into()),
            Link::Lost(why) => return Some(why.clone()),
            Link::Connected { .. } => {}
        }
        // A slow Time setting can take minutes for one picture.
        let picture = Duration::from_secs_f64(setup.width as f64 * setup.seconds_per_column());
        if self.changed.elapsed() <= picture * 2 + RETRY * 3 {
            return None;
        }
        // The newest version 2 makes its pictures on every screen.
        let complete = self.complete();
        let text = match (self.value(Setting::Run), self.value(Setting::Mode)) {
            // The window shows that it is stopped.
            (Some(0), _) => return None,
            (Some(_), Some(1 | 2)) if complete => {
                "Waiting for the trigger. For a live picture, choose the mode Auto."
            }
            (Some(_), _) if complete => "No new picture from the Scope.",
            (Some(_), Some(1 | 2)) => {
                "Waiting for the trigger. For a live picture, choose the mode Auto, or open the \
                 Scope screen on the Labor Scope."
            }
            (Some(_), _) => {
                "No new picture. For a live one, open the Scope screen on the Labor Scope."
            }
            (None, _) => {
                "No new picture. For a live one, open the Scope screen on the Labor Scope and set \
                 Run to Running."
            }
        };
        Some(text.into())
    }
}

/// What a recording became.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Pictures(Recorded),
    Samples(Taped),
}

/// Where a recording goes.
enum Writer {
    Pictures(Recorder),
    /// A thread writes the file, so that a slow disk does not keep the samples waiting.
    Samples(Sender<Batch>, JoinHandle<io::Result<Taped>>),
}

fn write(mut tape: Tape, batches: Receiver<Batch>) -> io::Result<Taped> {
    let result = batches.into_iter().try_for_each(|batch| tape.add(&batch));
    tape.end(result)
}

struct Shared {
    state: Mutex<State>,
    /// Apart from the state, so that the window does not wait for a slow disk.
    writer: Mutex<Option<(PathBuf, Writer)>>,
    /// What happened by itself or after a job, and whether that went wrong.
    news: Mutex<Option<(String, bool)>>,
    jobs: Mutex<Vec<Job>>,
    /// The window shows something that needs all samples.
    watched: AtomicBool,
    /// Goes up with every change.
    version: AtomicU64,
    longest: usize,
}

/// A handle to the connection. The thread behind it ends with the last handle.
#[derive(Clone)]
pub struct Feed(Arc<Shared>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The data is whole after every step, so a panic elsewhere does not spoil it.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Feed {
    pub fn start(connection: Connection) -> Self {
        Self::reading(move || connection.open(), LONGEST)
    }

    fn reading<S: Scope + 'static>(
        open: impl Fn() -> io::Result<S> + Send + 'static,
        longest: usize,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new()),
            writer: Mutex::new(None),
            news: Mutex::new(None),
            jobs: Mutex::default(),
            watched: AtomicBool::new(false),
            version: AtomicU64::new(1),
            longest,
        });
        let thread = Arc::downgrade(&shared);
        thread::spawn(move || {
            let mut reader = None;
            // Ends as soon as the window is gone.
            while let Some(shared) = thread.upgrade() {
                let result = match &mut reader {
                    Some(reader) => shared.step(reader),
                    None => open().and_then(|scope| {
                        shared.step(reader.insert(Reader {
                            scope,
                            mode: Mode::Idle,
                            looked: None,
                            screen: 0,
                            meters: None,
                        }))
                    }),
                };
                if let Err(why) = &result {
                    shared.lose(why);
                }
                shared.version.fetch_add(1, Ordering::Relaxed);
                drop(shared);
                if result.is_err() {
                    reader = None;
                    thread::sleep(RETRY);
                }
            }
        });
        Self(shared)
    }

    pub fn version(&self) -> u64 {
        self.0.version.load(Ordering::Relaxed)
    }

    pub fn state(&self) -> State {
        lock(&self.0.state).clone()
    }

    pub fn recording(&self) -> bool {
        lock(&self.0.state).recording.is_some()
    }

    /// Asks the Scope for a change. False if this is not for the Scope, as it does not send its
    /// settings.
    pub fn change(&self, setting: Setting, value: i16) -> bool {
        let mut state = lock(&self.0.state);
        if state.settings.is_none() {
            return false;
        }
        if state.connected() {
            // Only the newest one counts when a knob turns faster than the Scope answers.
            state.wanted.retain(|(wanted, _)| *wanted != setting);
            state.wanted.push((setting, value));
        }
        true
    }

    /// What happened by itself or after a job, and whether that went wrong. Says it once.
    pub fn news(&self) -> Option<(String, bool)> {
        lock(&self.0.news).take()
    }

    /// Whether to keep the [`Readings`] up to date.
    pub fn watch(&self, on: bool) {
        self.0.watched.store(on, Ordering::Relaxed);
    }

    /// Asks the Scope for something, if there is one.
    pub fn ask(&self, job: Job) {
        if lock(&self.0.state).connected() {
            lock(&self.0.jobs).push(job);
        }
    }

    /// Asks `path` for a new file with this extension. Can wait for the disk.
    pub fn start_recording(
        &self,
        path: impl FnOnce(&str) -> io::Result<PathBuf>,
        setup: Setup,
    ) -> io::Result<()> {
        let mut writer = lock(&self.0.writer);
        if writer.is_some() {
            return Err(io::Error::other("Already recording."));
        }
        let state = self.state();
        if !state.connected() {
            return Err(io::Error::other("There is no Scope to record from."));
        }
        let path = path(if state.original { "csv" } else { "wav" })?;
        let (new, progress) = if state.original {
            (Writer::Pictures(Recorder::create(&path, setup, false)?), Progress::Pictures(0, 0))
        } else {
            let tape = Tape::create(&path, false)?;
            let (send, batches) = channel();
            let thread = thread::spawn(move || write(tape, batches));
            (Writer::Samples(send, thread), Progress::Samples(0))
        };
        *writer = Some((path, new));
        let mut state = lock(&self.0.state);
        state.recording = Some(progress);
        if !state.original {
            state.take = Some(Take { timeline: Arc::default() });
        }
        Ok(())
    }

    /// Can wait for the disk. None if there is no recording any more.
    pub fn stop_recording(&self) -> Option<io::Result<(PathBuf, Done)>> {
        self.0.stop_recording()
    }
}

/// An open Scope.
struct Reader<S> {
    scope: S,
    mode: Mode,
    looked: Option<Instant>,
    /// What the Scope showed last.
    screen: i16,
    /// They stay, so that a stopped one still has something to show.
    meters: Option<Meters>,
}

/// What the Scope keeps its samples for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    /// Only to look at, so it may miss some while it saves a file.
    Watching,
    Taping,
}

impl Shared {
    fn step(&self, reader: &mut Reader<impl Scope>) -> io::Result<()> {
        let wanted = lock(&self.state).wanted.clone();
        if !wanted.is_empty() {
            let settings = reader.scope.change(&wanted)?;
            let mut state = lock(&self.state);
            state.settings = Some(settings);
            // What came in meanwhile goes next time.
            state.wanted.retain(|change| !wanted.contains(change));
        }

        self.work(reader)?;

        // Not those of the Scope before this one, which can have had other firmware.
        let settings =
            lock(&self.state).settings.filter(|s| reader.looked.is_some() && s.is_complete());
        if let Some(settings) = settings {
            self.entered(reader, settings.get(Setting::Screen));
        }
        let taping = matches!(&*lock(&self.writer), Some((_, Writer::Samples(..))));
        let mode = match settings {
            _ if taping => Mode::Taping,
            Some(_) if self.watched.load(Ordering::Relaxed) => Mode::Watching,
            _ => Mode::Idle,
        };
        let scope = &mut reader.scope;
        if mode != reader.mode {
            // Both start anew, so a recording has no gap of before it.
            match mode {
                Mode::Idle => scope.stop_recording()?,
                Mode::Watching => scope.start_watching()?,
                Mode::Taping => scope.start_recording()?,
            }
            reader.mode = mode;
        }
        if mode != Mode::Idle {
            let batch = scope.samples()?;
            // A picture takes time, and the Scope cannot wait for more than half a second.
            let late = batch.frames.len() > SAMPLE_RATE as usize / 10;
            if let Some(settings) = settings.filter(|_| !batch.frames.is_empty()) {
                let meters = reader.meters.get_or_insert_with(|| Meters::new(&settings));
                meters.set(&settings);
                meters.add(&batch.frames);
                lock(&self.state).readings = Some(Arc::new(Readings::of(meters)));
            }
            if taping {
                self.tape(batch);
            }
            if late || taping && reader.looked.is_some_and(|at| at.elapsed() < LOOK) {
                return Ok(());
            }
        }
        reader.looked = Some(Instant::now());
        let (trace, settings) = (scope.read()?, scope.settings()?);
        self.take(trace, settings, scope.demo());
        Ok(())
    }

    /// Does what was asked for. What the Scope refuses is news, and no reason to let go of it.
    fn work(&self, reader: &mut Reader<impl Scope>) -> io::Result<()> {
        let scope = &mut reader.scope;
        for job in std::mem::take(&mut *lock(&self.jobs)) {
            let (done, news) = match job {
                Job::Load(slot) => {
                    (scope.load_state(slot).map(Some), format!("Loaded state {}", slot + 1))
                }
                Job::Save(slot) => {
                    (scope.save_state(slot).map(Some), format!("Saved state {}", slot + 1))
                }
                Job::ResetVoltmeter => {
                    reader.meters.iter_mut().for_each(Meters::reset_voltmeter);
                    (scope.reset_voltmeter().map(|()| None), String::new())
                }
            };
            let news = match done {
                Ok(settings) => {
                    if settings.is_some() {
                        lock(&self.state).settings = settings;
                    }
                    (news, false)
                }
                Err(why) => match why.kind() {
                    io::ErrorKind::NotFound | io::ErrorKind::Unsupported | io::ErrorKind::Other => {
                        (why.to_string(), true)
                    }
                    _ => return Err(why),
                },
            };
            *lock(&self.news) = Some(news);
        }
        Ok(())
    }

    /// Does what belongs to another screen on the Scope.
    fn entered(&self, reader: &mut Reader<impl Scope>, screen: i16) {
        if std::mem::replace(&mut reader.screen, screen) == screen {
            return;
        }
        if screen == Screen::Voltmeter as i16 {
            // The Scope also does.
            reader.meters.iter_mut().for_each(Meters::reset_voltmeter);
        } else if screen == Screen::Scope as i16 {
            // Its first picture needs some time.
            lock(&self.state).changed = Instant::now();
        }
    }

    fn take(&self, trace: Trace, settings: Option<Settings>, demo: bool) {
        if let Err(e) = self.record(&trace) {
            self.stop_with(&format!("{e}"));
        }
        let mut state = lock(&self.state);
        if !state.trace.as_ref().is_some_and(|old| old.same_picture(&trace)) {
            state.changed = Instant::now();
        }
        state.trace = Some(trace);
        (state.original, state.settings) = (settings.is_none(), settings);
        state.link = Link::Connected { demo };
    }

    fn lose(&self, why: &io::Error) {
        // The Scope can come back with other settings.
        self.stop_with(&why.to_string());
        lock(&self.jobs).clear();
        let mut state = lock(&self.state);
        state.wanted.clear();
        state.link = Link::Lost(why.to_string().into());
    }

    fn record(&self, trace: &Trace) -> io::Result<()> {
        let mut writer = lock(&self.writer);
        let Some((_, Writer::Pictures(recorder))) = &mut *writer else { return Ok(()) };
        recorder.add(trace)?;
        let progress = Progress::Pictures(recorder.elapsed().as_secs(), recorder.done.pictures);
        lock(&self.state).recording = Some(progress);
        Ok(())
    }

    /// Adds samples to the memory and the file.
    fn tape(&self, mut batch: Batch) {
        let mut writer = lock(&self.writer);
        let Some((_, Writer::Samples(send, _))) = &mut *writer else { return };
        let Some(take) = lock(&self.state).take.clone() else { return };
        let len = {
            let mut timeline = take.timeline();
            let room = self.longest - timeline.len();
            batch.lost = batch.lost.min(room as u64);
            batch.frames.truncate(room - batch.lost as usize);
            timeline.add(&batch);
            timeline.len()
        };
        lock(&self.state).recording = Some(Progress::Samples(len));
        // The thread is gone after an error, and stopping tells which.
        let failed = send.send(batch).is_err();
        drop(writer);
        if failed {
            self.stop_with("");
        } else if len == self.longest {
            self.stop_with(
                "This is the longest for the window: 20 minutes. The command line can record \
                 longer, with labor-scope record.",
            );
        }
    }

    fn stop_recording(&self) -> Option<io::Result<(PathBuf, Done)>> {
        // Kept until the file is done, so that the window does not close before that.
        let mut writer = lock(&self.writer);
        lock(&self.state).recording = None;
        let (path, writer) = writer.take()?;
        let done = match writer {
            Writer::Pictures(recorder) => recorder.finish().map(Done::Pictures),
            Writer::Samples(send, thread) => {
                drop(send);
                let done = thread.join().unwrap_or_else(|_| Err(io::Error::other("Not saved.")));
                match done {
                    Ok(Taped { samples: 0, .. }) => {
                        std::fs::remove_file(&path).ok();
                        Err(io::Error::other("Nothing was recorded."))
                    }
                    done => done.map(Done::Samples),
                }
            }
        };
        Some(done.map(|done| (path, done)))
    }

    fn stop_with(&self, why: &str) {
        let trouble = match self.stop_recording() {
            None => return,
            Some(Ok((path, Done::Pictures(done)))) => {
                format!("Saved {} pictures to {}", done.pictures, path.display())
            }
            Some(Ok((path, Done::Samples(done)))) => {
                format!("Saved {:.1} seconds to {}", done.seconds(), path.display())
            }
            Some(Err(e)) => e.to_string(),
        };
        let space = if why.is_empty() { "" } else { " " };
        let trouble = format!("Recording stopped: {why}{space}{trouble}");
        *lock(&self.news) = Some((trouble, true));
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, sync::mpsc};

    use scope_protocol::{Device, Picture};

    use super::*;
    use crate::trace::{BYTES, CHANNELS, COLUMNS};

    fn wait_for(feed: &Feed, what: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !what(&feed.state()) {
            assert!(start.elapsed() < Duration::from_secs(5), "waited too long");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Comes once the file is done.
    fn trouble(feed: &Feed) -> String {
        let found = std::cell::OnceCell::new();
        wait_for(feed, |_| feed.news().is_some_and(|news| found.set(news).is_ok()));
        let (trouble, wrong) = found.into_inner().unwrap();
        assert!(wrong);
        trouble
    }

    fn folder(name: &str) -> PathBuf {
        let name = format!("labor-scope-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn rows(path: &PathBuf) -> usize {
        std::fs::read_to_string(path).unwrap().lines().count() - 1
    }

    /// The demo signals of a Scope with the original firmware.
    struct Original(Source);

    /// A Scope with the original firmware that gives what the test sends, and is unplugged at an
    /// error.
    #[derive(Clone)]
    struct Script(Arc<Mutex<Receiver<io::Result<Trace>>>>);

    macro_rules! original {
        ($name:ty, $read:expr) => {
            impl Scope for $name {
                fn demo(&self) -> bool {
                    false
                }
                fn read(&mut self) -> io::Result<Trace> {
                    $read(self)
                }
                fn settings(&mut self) -> io::Result<Option<Settings>> {
                    Ok(None)
                }
                fn change(&mut self, _: &[(Setting, i16)]) -> io::Result<Settings> {
                    panic!("it cannot")
                }
                fn load_state(&mut self, _: u8) -> io::Result<Settings> {
                    panic!("it cannot")
                }
                fn save_state(&mut self, _: u8) -> io::Result<Settings> {
                    panic!("it cannot")
                }
                fn reset_voltmeter(&mut self) -> io::Result<()> {
                    panic!("it cannot")
                }
                fn start_watching(&mut self) -> io::Result<()> {
                    panic!("it cannot")
                }
                fn start_recording(&mut self) -> io::Result<()> {
                    panic!("it cannot")
                }
                fn samples(&mut self) -> io::Result<Batch> {
                    panic!("it cannot")
                }
                fn stop_recording(&mut self) -> io::Result<()> {
                    panic!("it cannot")
                }
            }
        };
    }
    original!(Original, |s: &mut Original| {
        let mut trace = s.0.read()?;
        trace.setup = None;
        Ok(trace)
    });
    original!(Script, |s: &mut Script| {
        lock(&s.0).recv().unwrap_or_else(|_| Err(io::Error::other("Gone.")))
    });

    /// What the test sees and changes of a Scope with version 2.
    struct Inside {
        settings: Settings,
        changes: Vec<(Setting, i16)>,
        /// Keeps the answer to a change back.
        busy: bool,
        batches: VecDeque<Batch>,
        recording: bool,
        watching: bool,
        /// How often the voltmeter was reset.
        resets: usize,
        gone: bool,
        /// Has the original firmware from now on.
        original: bool,
    }

    #[derive(Clone)]
    struct Synced(Arc<Mutex<Inside>>);

    impl Synced {
        fn new() -> Self {
            let (ranges, offsets) = ([0; CHANNELS], [0; CHANNELS]);
            let picture = Picture { count: 0, time: 1, width: 512, ranges, offsets };
            Self(Arc::new(Mutex::new(Inside {
                settings: Settings::new(
                    |s| (s == Setting::Time) as i16,
                    picture,
                    Device::default(),
                ),
                changes: Vec::new(),
                busy: false,
                batches: VecDeque::new(),
                recording: false,
                watching: false,
                resets: 0,
                gone: false,
                original: false,
            })))
        }

        /// With the newest version 2, which has all screens.
        fn complete() -> Self {
            let scope = Self::new();
            {
                let settings = &mut lock(&scope.0).settings;
                for (setting, value) in [
                    (Setting::Screen, Screen::Scope as i16),
                    (Setting::LissajousRun, 1),
                    (Setting::LissajousTime, 10),
                    (Setting::SpectrumRun, 1),
                    (Setting::SpectrumBlock, 1024),
                ] {
                    settings.set(setting, value);
                }
            }
            scope
        }

        fn feed(&self, longest: usize) -> Feed {
            let scope = self.clone();
            let feed = Feed::reading(move || Ok(scope.clone()), longest);
            wait_for(&feed, State::connected);
            feed
        }
    }

    impl Scope for Synced {
        fn demo(&self) -> bool {
            false
        }

        fn read(&mut self) -> io::Result<Trace> {
            thread::sleep(Duration::from_millis(1));
            if lock(&self.0).gone { Err(io::Error::other("Unplugged.")) } else { Ok(flat(0)) }
        }

        fn settings(&mut self) -> io::Result<Option<Settings>> {
            let inside = lock(&self.0);
            Ok((!inside.original).then_some(inside.settings))
        }

        /// It has no longer Time than 1000.
        fn change(&mut self, changes: &[(Setting, i16)]) -> io::Result<Settings> {
            while lock(&self.0).busy {
                thread::sleep(Duration::from_millis(1));
            }
            let mut inside = lock(&self.0);
            for &(setting, value) in changes {
                inside.changes.push((setting, value));
                inside.settings.set(setting, value.min(1000));
            }
            Ok(inside.settings)
        }

        /// The first state is empty.
        fn load_state(&mut self, slot: u8) -> io::Result<Settings> {
            if slot == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "State 1 is empty."));
            }
            let mut inside = lock(&self.0);
            inside.settings.set(Setting::Screen, Screen::Spectrum as i16);
            Ok(inside.settings)
        }

        fn save_state(&mut self, slot: u8) -> io::Result<Settings> {
            let mut inside = lock(&self.0);
            inside.settings.device.states |= 1 << slot;
            Ok(inside.settings)
        }

        fn reset_voltmeter(&mut self) -> io::Result<()> {
            lock(&self.0).resets += 1;
            Ok(())
        }

        /// As the Scope, without what it still had from before.
        fn start_recording(&mut self) -> io::Result<()> {
            let mut inside = lock(&self.0);
            inside.batches.clear();
            (inside.recording, inside.watching) = (true, false);
            Ok(())
        }

        fn start_watching(&mut self) -> io::Result<()> {
            let mut inside = lock(&self.0);
            if inside.original {
                return Err(io::ErrorKind::Unsupported.into());
            }
            inside.batches.clear();
            (inside.recording, inside.watching) = (false, true);
            Ok(())
        }

        fn samples(&mut self) -> io::Result<Batch> {
            thread::sleep(Duration::from_millis(1));
            Ok(lock(&self.0).batches.pop_front().unwrap_or_default())
        }

        fn stop_recording(&mut self) -> io::Result<()> {
            let mut inside = lock(&self.0);
            (inside.recording, inside.watching) = (false, false);
            Ok(())
        }
    }

    fn batch(values: Range<i16>, lost: u64, gap: bool) -> Batch {
        Batch { frames: values.map(|v| [v, -v, 7]).collect(), lost, gap }
    }

    #[test]
    fn a_change_shows_at_once_and_the_answer_counts() {
        let scope = Synced::new();
        let feed = scope.feed(LONGEST);
        let value = |setting| feed.state().value(setting);
        assert_eq!((value(Setting::Time), feed.state().original), (Some(1), false));

        lock(&scope.0).busy = true;
        for time in [5, 20, 2000] {
            assert!(feed.change(Setting::Time, time));
        }
        assert_eq!(value(Setting::Time), Some(2000), "before the Scope has answered");
        lock(&scope.0).busy = false;
        wait_for(&feed, |state| state.wanted.is_empty());
        assert_eq!(value(Setting::Time), Some(1000), "the Scope knows better");
        let sent = lock(&scope.0).changes.clone();
        assert!(sent.len() < 3 && sent.last() == Some(&(Setting::Time, 2000)), "{sent:?}");

        lock(&scope.0).settings.set(Setting::Range(1), 4);
        wait_for(&feed, |state| state.value(Setting::Range(1)) == Some(4));
    }

    #[test]
    fn a_lost_scope_forgets_what_was_wanted() {
        let scope = Synced::new();
        let feed = scope.feed(LONGEST);
        lock(&scope.0).gone = true;
        wait_for(&feed, |state| !state.connected());
        assert!(feed.change(Setting::Time, 9), "still not for the window itself");
        assert_eq!(feed.state().value(Setting::Time), Some(1));
        lock(&scope.0).gone = false;
        wait_for(&feed, State::connected);
        assert!(lock(&scope.0).changes.is_empty());
    }

    #[test]
    fn a_scope_can_come_back_with_the_original_firmware() {
        let scope = Synced::complete();
        let feed = scope.feed(LONGEST);
        feed.watch(true);
        wait_for(&feed, |_| lock(&scope.0).watching);
        (lock(&scope.0).gone, lock(&scope.0).original) = (true, true);
        wait_for(&feed, |state| !state.connected());
        lock(&scope.0).gone = false;
        wait_for(&feed, |state| state.connected() && state.original);
        thread::sleep(Duration::from_millis(50));
        assert!(feed.state().connected(), "and stays");
    }

    #[test]
    fn the_original_firmware_keeps_its_settings_to_itself() {
        let feed = Feed::reading(|| Ok(Original(Source::demo())), LONGEST);
        assert!(!feed.change(Setting::Time, 5) && !feed.state().original, "not known yet");
        wait_for(&feed, State::connected);
        assert!(!feed.change(Setting::Time, 5));
        assert!(feed.state().original && feed.state().value(Setting::Time).is_none());
    }

    #[test]
    fn records_every_sample() {
        let folder = folder("tape");
        let (path, part) = (folder.join("take.wav"), folder.join("part.csv"));
        let scope = Synced::new();
        let feed = scope.feed(LONGEST);
        feed.start_recording(|kind| Ok(folder.join(format!("take.{kind}"))), Setup::default())
            .unwrap();
        wait_for(&feed, |_| lock(&scope.0).recording);
        let batches = [batch(0..1000, 0, false), batch(0..50, 30, true), batch(5..9, 0, true)];
        lock(&scope.0).batches.extend(batches);
        wait_for(&feed, |state| state.recording == Some(Progress::Samples(1084)));
        // The knobs and the picture go on.
        feed.change(Setting::Time, 7);
        wait_for(&feed, |state| state.wanted.is_empty());
        let (saved, done) = feed.stop_recording().unwrap().unwrap();
        let taped = Taped { samples: 1084, lost: 30, gaps: 2 };
        assert_eq!((&saved, done), (&path, Done::Samples(taped)));
        wait_for(&feed, |_| !lock(&scope.0).recording);

        let take = feed.state().take.unwrap();
        let frames = take.timeline().frames().to_vec();
        let volts = |path: &std::path::Path| -> Vec<i16> {
            let bytes = std::fs::read(path).unwrap();
            let values = bytes[44..].as_chunks().0.iter().map(|b| f32::from_le_bytes(*b) * 1e4);
            values.map(|mv| mv.round() as i16).collect()
        };
        assert_eq!(volts(&path), frames.as_flattened());

        // A part has the same gaps: it starts in the first one, and has the second one. The Scope
        // missed some at both.
        let (_, done) = take.save(1010..1083, part.clone()).unwrap();
        assert_eq!(done, Done::Samples(Taped { samples: 73, lost: 20, gaps: 2 }));
        assert_eq!(rows(&part), 53);
        assert!(take.save(0..9, part).is_err(), "never over an existing file");
        // Missing samples look the same in the file as in the window.
        let wav = folder.join("part.wav");
        take.save(1010..1083, wav.clone()).unwrap();
        assert_eq!(volts(&wav), frames[1010..1083].as_flattened());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// 440 Hz of 5 V on the first channel, and 3 V on the second.
    fn tone(frames: usize) -> Batch {
        let wave = |i| (i as f64 * 440.0 / SAMPLE_RATE * std::f64::consts::TAU).sin() * 5000.0;
        let frames = (0..frames).map(|i| [wave(i) as i16, 3000, 0]).collect();
        Batch { frames, ..Batch::default() }
    }

    #[test]
    fn watches_for_the_screens_that_need_it() {
        let scope = Synced::complete();
        let feed = scope.feed(LONGEST);
        assert!(feed.state().complete() && feed.state().readings.is_none());
        assert!(!lock(&scope.0).watching, "the scope screen does without");
        feed.watch(true);
        wait_for(&feed, |_| lock(&scope.0).watching);
        lock(&scope.0).batches.push_back(tone(48_000));
        wait_for(&feed, |state| state.readings.is_some());
        let readings = feed.state().readings.unwrap();
        let (hertz, _) = readings.amplitudes[0].peak().unwrap();
        assert!((hertz - 440.0).abs() < 12.0, "{hertz}");
        assert_eq!(readings.notes[0].as_ref().unwrap().name, "A4");
        assert!((readings.mean[1].now - 3.0).abs() < 0.01 && !readings.figure.is_empty());

        // The lowest and highest start again by hand, and when the Scope opens its voltmeter.
        let lowest = |feed: &Feed| feed.state().readings.unwrap().mean[1].min;
        let give = |mv: i16| {
            let frames = vec![[0, mv, 0]; 24_000];
            let before = feed.state().readings.unwrap();
            lock(&scope.0).batches.push_back(Batch { frames, ..Batch::default() });
            wait_for(&feed, |state| !Arc::ptr_eq(state.readings.as_ref().unwrap(), &before));
        };
        give(1000);
        give(4000);
        assert!(lowest(&feed) < 1.1);
        feed.ask(Job::ResetVoltmeter);
        wait_for(&feed, |_| lock(&scope.0).resets == 1);
        give(4000);
        assert!(lowest(&feed) > 3.9, "{}", lowest(&feed));
        give(1000);
        assert!(lowest(&feed) < 1.1);
        give(4000);
        feed.change(Setting::Screen, Screen::Voltmeter as i16);
        wait_for(&feed, |state| state.wanted.is_empty());
        give(4000);
        assert!(lowest(&feed) > 3.9, "{}", lowest(&feed));

        feed.watch(false);
        wait_for(&feed, |_| !lock(&scope.0).watching);
        assert!(feed.state().readings.is_some(), "what is stopped still shows");
    }

    #[test]
    fn a_recording_starts_clean_while_watching() {
        let folder = folder("watch");
        let scope = Synced::complete();
        let feed = scope.feed(LONGEST);
        feed.watch(true);
        wait_for(&feed, |_| lock(&scope.0).watching);
        lock(&scope.0).batches.push_back(batch(0..500, 20, true));
        wait_for(&feed, |state| state.readings.is_some());
        let before = feed.state().readings.unwrap();
        feed.start_recording(|_| Ok(folder.join("take.wav")), Setup::default()).unwrap();
        wait_for(&feed, |_| lock(&scope.0).recording);
        lock(&scope.0).batches.push_back(tone(4800));
        wait_for(&feed, |state| state.recording == Some(Progress::Samples(4800)));
        let after = feed.state().readings.unwrap();
        assert!(!Arc::ptr_eq(&before, &after), "the same samples also show");
        let (_, done) = feed.stop_recording().unwrap().unwrap();
        assert_eq!(done, Done::Samples(Taped { samples: 4800, lost: 0, gaps: 0 }));
        wait_for(&feed, |_| lock(&scope.0).watching);
        assert_eq!(feed.state().take.unwrap().timeline().len(), 4800, "watching adds nothing");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn loads_and_saves_states() {
        let scope = Synced::complete();
        let feed = scope.feed(LONGEST);
        let news = |job| {
            feed.ask(job);
            let found = std::cell::OnceCell::new();
            wait_for(&feed, |_| feed.news().is_some_and(|news| found.set(news).is_ok()));
            found.into_inner().unwrap()
        };
        assert_eq!(news(Job::Save(2)), ("Saved state 3".into(), false));
        assert_eq!(feed.state().device().unwrap().states, 0b100);
        assert_eq!(news(Job::Load(2)), ("Loaded state 3".into(), false));
        let screen = |state: &State| state.value(Setting::Screen);
        assert_eq!(screen(&feed.state()), Some(Screen::Spectrum as i16));
        assert_eq!(news(Job::Load(0)), ("State 1 is empty.".into(), true));
        assert!(feed.state().connected(), "a refusal is no reason to let go");
    }

    #[test]
    fn a_recording_ends_with_the_scope_or_at_the_limit() {
        let folder = folder("limit");
        let scope = Synced::new();
        let feed = scope.feed(100);
        let start = |name: &str| {
            feed.start_recording(|_| Ok(folder.join(name)), Setup::default()).unwrap();
            wait_for(&feed, |_| lock(&scope.0).recording);
        };
        let stopped = |why: &str| {
            let trouble = trouble(&feed);
            assert!(trouble.contains(why), "{trouble}");
            feed.state().take.unwrap().timeline().len()
        };
        start("long.wav");
        lock(&scope.0).batches.push_back(batch(0..90, 0, false));
        lock(&scope.0).batches.push_back(batch(0..90, 0, false));
        assert_eq!(stopped("20 minutes"), 100);
        assert_eq!(std::fs::metadata(folder.join("long.wav")).unwrap().len(), 44 + 100 * 12);

        wait_for(&feed, |_| !lock(&scope.0).recording);
        start("lost.wav");
        lock(&scope.0).batches.push_back(batch(0..40, 0, false));
        wait_for(&feed, |state| state.recording == Some(Progress::Samples(40)));
        lock(&scope.0).gone = true;
        assert_eq!(stopped("Unplugged. Saved"), 40);
        assert_eq!(std::fs::metadata(folder.join("lost.wav")).unwrap().len(), 44 + 40 * 12);

        lock(&scope.0).recording = false;
        lock(&scope.0).gone = false;
        wait_for(&feed, State::connected);
        start("empty.wav");
        assert!(feed.stop_recording().unwrap().is_err());
        assert!(!folder.join("empty.wav").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn records_while_showing() {
        let folder = folder("feed");
        let path = folder.join("take.csv");
        let feed = Feed::reading(|| Ok(Original(Source::demo())), LONGEST);
        assert!(feed.stop_recording().is_none());
        wait_for(&feed, State::connected);

        feed.start_recording(|_| Ok(path.clone()), Setup::default()).unwrap();
        let again = feed.start_recording(|_| panic!("a second file"), Setup::default());
        assert_eq!(again.unwrap_err().to_string(), "Already recording.");
        wait_for(&feed, |state| matches!(state.recording, Some(Progress::Pictures(_, 3..))));
        let Some(Ok((saved, Done::Pictures(done)))) = feed.stop_recording() else { panic!() };
        assert_eq!((saved, done.torn), (path.clone(), 0));
        assert!(!feed.recording());
        assert!(done.pictures >= 3 && rows(&path) == done.pictures * COLUMNS);
        // Never over an existing recording.
        assert!(feed.start_recording(|_| Ok(path), Setup::default()).is_err());
        assert!(!feed.recording() && feed.news().is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A Scope that gives what the test sends, and is unplugged at an error.
    fn scripted() -> (mpsc::Sender<io::Result<Trace>>, Feed) {
        let (send, receive) = mpsc::channel();
        let scope = Script(Arc::new(Mutex::new(receive)));
        (send, Feed::reading(move || Ok(scope.clone()), LONGEST))
    }

    fn flat(value: u8) -> Trace {
        Trace::from_bytes(&[value; BYTES])
    }

    #[test]
    fn a_lost_scope_ends_the_recording() {
        let folder = folder("lost");
        let path = folder.join("take.csv");
        let (scope, feed) = scripted();
        scope.send(Ok(flat(0))).unwrap();
        wait_for(&feed, State::connected);
        feed.start_recording(|_| Ok(path.clone()), Setup::default()).unwrap();
        for i in 1..=2 {
            scope.send(Ok(flat(i))).unwrap();
        }
        scope.send(Err(io::Error::other("Unplugged."))).unwrap();
        let trouble = trouble(&feed);
        assert!(!feed.recording());
        assert!(trouble.starts_with("Recording stopped: Unplugged. Saved 2 pictures"), "{trouble}");
        assert!(feed.news().is_none(), "says it once");
        scope.send(Ok(flat(9))).unwrap();
        wait_for(&feed, State::connected);
        assert_eq!(rows(&path), 2 * COLUMNS, "nothing after it came back");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_that_is_still_drawn_is_saved_at_the_end() {
        let folder = folder("slow");
        let path = folder.join("take.csv");
        let (scope, feed) = scripted();
        scope.send(Ok(flat(0))).unwrap();
        wait_for(&feed, State::connected);
        let slow = Setup { time_ms: 1000, ..Setup::default() };
        feed.start_recording(|_| Ok(path.clone()), slow).unwrap();
        scope.send(Ok(flat(1))).unwrap();
        wait_for(&feed, |state| state.trace == Some(flat(1)));
        assert_eq!(rows(&path), 0);
        let Some(Ok((_, Done::Pictures(done)))) = feed.stop_recording() else { panic!() };
        assert_eq!(done.pictures, 1);
        assert_eq!(rows(&path), COLUMNS);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn connects_again_and_ends_with_the_window() {
        let (send, receive) = mpsc::channel();
        let (scope, opened) = (Script(Arc::new(Mutex::new(receive))), Arc::new(AtomicU64::new(0)));
        let count = opened.clone();
        let open = move || {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(scope.clone())
        };
        let feed = Feed::reading(open, LONGEST);
        let give = |what: io::Result<Trace>| {
            let before = feed.version();
            send.send(what).unwrap();
            wait_for(&feed, |_| feed.version() != before);
            feed.state()
        };
        let first = give(Ok(flat(1)));
        assert_eq!((first.link_name(), first.message(&Setup::default())), ("Connected", None));
        let changed = first.changed;
        assert_eq!(give(Ok(flat(1))).changed, changed, "the same picture is no change");
        assert!(give(Ok(flat(2))).changed > changed);
        let lost = give(Err(io::Error::other("Unplugged.")));
        assert_eq!(lost.link_name(), "No Scope");
        assert_eq!(lost.message(&Setup::default()), Some("Unplugged.".into()));
        assert!(give(Ok(flat(3))).connected());
        assert_eq!(opened.load(Ordering::Relaxed), 2);

        drop(feed);
        let start = Instant::now();
        // The thread waits for one more picture at most.
        while send.send(Ok(flat(4))).is_ok() {
            assert!(start.elapsed() < Duration::from_secs(5), "still reading");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn says_when_the_picture_stands_still() {
        let changed = Instant::now() - Duration::from_secs(4);
        let link = Link::Connected { demo: false };
        let mut state = State { link, changed, ..State::new() };
        let text = |state: &State| state.message(&Setup::default()).unwrap();
        assert!(text(&state).starts_with("No new picture."));
        // One picture takes 11 seconds here.
        assert_eq!(state.message(&Setup { time_ms: 1000, ..Setup::default() }), None);
        // Version 2 tells why.
        state.settings = Some(lock(&Synced::new().0).settings);
        assert_eq!(state.message(&Setup::default()), None, "it is stopped");
        state.wanted = vec![(Setting::Run, 1), (Setting::Mode, 1)];
        assert!(text(&state).starts_with("Waiting for the trigger."));
        assert!(text(&state).contains("open the Scope screen"), "it does not say what it shows");

        // The newest one goes on whatever it shows.
        state.settings = Some(lock(&Synced::complete().0).settings);
        assert!(text(&state).ends_with("choose the mode Auto."));
        state.changed = Instant::now();
        assert_eq!(state.message(&Setup::default()), None);
        state.wanted.push((Setting::Screen, Screen::Menu as i16));
        assert_eq!(state.message(&Setup::default()), None);
    }
}
