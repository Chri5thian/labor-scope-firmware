//! Reads the Scope on a thread of its own, so that the window never waits for it.

use std::{
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use gpui::SharedString;

use crate::{
    cli::Connection,
    link::Source,
    record::{Recorded, Recorder},
    trace::{Setup, Trace},
};

const RETRY: Duration = Duration::from_secs(1);

#[derive(Clone)]
enum Link {
    Searching,
    Lost(SharedString),
    Connected { demo: bool },
}

/// What the window shows.
#[derive(Clone)]
pub struct State {
    pub trace: Option<Trace>,
    link: Link,
    /// When the picture last changed.
    changed: Instant,
    /// Seconds and pictures so far.
    pub recording: Option<(u64, usize)>,
}

impl State {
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

    /// Why there is no new picture, if so.
    pub fn message(&self, setup: &Setup) -> Option<SharedString> {
        // A slow Time setting can take minutes for one picture.
        let picture = Duration::from_secs_f64(setup.width as f64 * setup.seconds_per_column());
        match &self.link {
            Link::Searching => Some("Looking for the Labor Scope...".into()),
            Link::Lost(why) => Some(why.clone()),
            Link::Connected { .. } if self.changed.elapsed() > picture * 2 + RETRY * 3 => Some(
                "No new picture. For a live one, open the Scope screen on the Labor Scope and set Run to Running."
                    .into(),
            ),
            Link::Connected { .. } => None,
        }
    }
}

struct Shared {
    state: Mutex<State>,
    /// Apart from the state, so that the window does not wait for a slow disk.
    recorder: Mutex<Option<(PathBuf, Recorder)>>,
    /// Why a recording ended by itself.
    trouble: Mutex<Option<String>>,
    /// Goes up with every change.
    version: AtomicU64,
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
        Self::reading(move || connection.open(), Source::read, |s| matches!(s, Source::Demo(_)))
    }

    fn reading<S: 'static>(
        open: impl Fn() -> io::Result<S> + Send + 'static,
        read: impl Fn(&mut S) -> io::Result<Trace> + Send + 'static,
        demo: impl Fn(&S) -> bool + Send + 'static,
    ) -> Self {
        let state =
            State { trace: None, link: Link::Searching, changed: Instant::now(), recording: None };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            recorder: Mutex::new(None),
            trouble: Mutex::new(None),
            version: AtomicU64::new(1),
        });
        let thread = Arc::downgrade(&shared);
        thread::spawn(move || {
            let mut source = None;
            // Ends as soon as the window is gone.
            while thread.strong_count() > 0 {
                let result = match &mut source {
                    Some(open) => read(open),
                    None => open().and_then(|new| read(source.insert(new))),
                };
                let Some(shared) = thread.upgrade() else { return };
                let demo = source.as_ref().is_some_and(&demo);
                let failed = result.is_err();
                shared.take(result, demo);
                drop(shared);
                if failed {
                    source = None;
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

    /// Why a recording ended by itself. Says it once.
    pub fn trouble(&self) -> Option<String> {
        lock(&self.0.trouble).take()
    }

    /// Can wait for the disk.
    pub fn start_recording(
        &self,
        path: impl FnOnce() -> io::Result<PathBuf>,
        setup: Setup,
    ) -> io::Result<()> {
        let mut recorder = lock(&self.0.recorder);
        if recorder.is_some() {
            return Err(io::Error::other("Already recording."));
        }
        if !self.state().connected() {
            return Err(io::Error::other("There is no Scope to record from."));
        }
        let path = path()?;
        *recorder = Some((path.clone(), Recorder::create(&path, setup, false)?));
        lock(&self.0.state).recording = Some((0, 0));
        Ok(())
    }

    /// Can wait for the disk. None if there is no recording any more.
    pub fn stop_recording(&self) -> Option<io::Result<(PathBuf, Recorded)>> {
        self.0.stop_recording()
    }
}

impl Shared {
    fn take(&self, result: io::Result<Trace>, demo: bool) {
        let result = result.map(|trace| {
            if let Err(e) = self.record(&trace) {
                self.stop_with(&e);
            }
            let mut state = lock(&self.state);
            if !state.trace.as_ref().is_some_and(|old| old.same_picture(&trace)) {
                state.changed = Instant::now();
            }
            state.trace = Some(trace);
        });
        let link = match result {
            Ok(()) => Link::Connected { demo },
            Err(e) => {
                // The Scope can come back with other settings.
                self.stop_with(&e);
                Link::Lost(e.to_string().into())
            }
        };
        lock(&self.state).link = link;
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    fn record(&self, trace: &Trace) -> io::Result<()> {
        let mut recorder = lock(&self.recorder);
        let Some((_, recorder)) = &mut *recorder else { return Ok(()) };
        recorder.add(trace)?;
        let progress = (recorder.elapsed().as_secs(), recorder.done.pictures);
        lock(&self.state).recording = Some(progress);
        Ok(())
    }

    fn stop_recording(&self) -> Option<io::Result<(PathBuf, Recorded)>> {
        let mut recorder = lock(&self.recorder);
        lock(&self.state).recording = None;
        let (path, recorder) = recorder.take()?;
        Some(recorder.finish().map(|done| (path, done)))
    }

    fn stop_with(&self, why: &io::Error) {
        let trouble = match self.stop_recording() {
            None => return,
            Some(Ok((path, done))) => {
                format!("{why} Saved {} pictures to {}", done.pictures, path.display())
            }
            Some(Err(e)) => format!("{why} {e}"),
        };
        *lock(&self.trouble) = Some(format!("Recording stopped: {trouble}"));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::trace::{BYTES, COLUMNS};

    fn wait_for(feed: &Feed, what: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !what(&feed.state()) {
            assert!(start.elapsed() < Duration::from_secs(5), "waited too long");
            thread::sleep(Duration::from_millis(5));
        }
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

    #[test]
    fn records_while_showing() {
        let folder = folder("feed");
        let path = folder.join("take.csv");
        let feed = Feed::start(Connection::demo());
        assert!(feed.stop_recording().is_none());
        wait_for(&feed, State::connected);

        feed.start_recording(|| Ok(path.clone()), Setup::default()).unwrap();
        let again = feed.start_recording(|| panic!("a second file"), Setup::default());
        assert_eq!(again.unwrap_err().to_string(), "Already recording.");
        wait_for(&feed, |state| state.recording.is_some_and(|(_, pictures)| pictures >= 3));
        let (saved, done) = feed.stop_recording().unwrap().unwrap();
        assert_eq!((saved, done.torn), (path.clone(), 0));
        assert!(!feed.recording());
        assert!(done.pictures >= 3 && rows(&path) == done.pictures * COLUMNS);
        // Never over an existing recording.
        assert!(feed.start_recording(|| Ok(path), Setup::default()).is_err());
        assert!(!feed.recording() && feed.trouble().is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A Scope that gives what the test sends, and is unplugged at an error.
    fn scripted() -> (mpsc::Sender<io::Result<Trace>>, Feed) {
        let (send, receive) = mpsc::channel();
        let receive = Arc::new(Mutex::new(receive));
        let open = move || Ok(receive.clone());
        let read = |from: &mut Arc<Mutex<mpsc::Receiver<_>>>| {
            lock(from).recv().unwrap_or_else(|_| Err(io::Error::other("Gone.")))
        };
        (send, Feed::reading(open, read, |_| false))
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
        feed.start_recording(|| Ok(path.clone()), Setup::default()).unwrap();
        for i in 1..=2 {
            scope.send(Ok(flat(i))).unwrap();
        }
        scope.send(Err(io::Error::other("Unplugged."))).unwrap();
        wait_for(&feed, |state| !state.connected());
        assert!(!feed.recording());
        let trouble = feed.trouble().unwrap();
        assert!(trouble.starts_with("Recording stopped: Unplugged. Saved 2 pictures"), "{trouble}");
        assert!(feed.trouble().is_none(), "says it once");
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
        feed.start_recording(|| Ok(path.clone()), slow).unwrap();
        scope.send(Ok(flat(1))).unwrap();
        wait_for(&feed, |state| state.trace == Some(flat(1)));
        assert_eq!(rows(&path), 0);
        assert_eq!(feed.stop_recording().unwrap().unwrap().1.pictures, 1);
        assert_eq!(rows(&path), COLUMNS);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn connects_again_and_ends_with_the_window() {
        let (send, receive) = mpsc::channel();
        let (receive, opened) = (Arc::new(Mutex::new(receive)), Arc::new(AtomicU64::new(0)));
        let count = opened.clone();
        let open = move || {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(receive.clone())
        };
        let read = |from: &mut Arc<Mutex<mpsc::Receiver<_>>>| {
            lock(from).recv().unwrap_or_else(|_| Err(io::Error::other("Gone.")))
        };
        let feed = Feed::reading(open, read, |_| false);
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
        let state = State { trace: None, link, changed, recording: None };
        assert!(state.message(&Setup::default()).unwrap().starts_with("No new picture."));
        // One picture takes 11 seconds here.
        assert_eq!(state.message(&Setup { time_ms: 1000, ..Setup::default() }), None);
    }
}
