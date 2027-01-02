//! Gets the samples from the Scope. All plugins in a music program share one connection.

use std::{
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use labor_scope::{
    Frame,
    link::{self, Source},
};
use rtrb::{Consumer, Producer, RingBuffer};

/// Half a second, for a music program that is busy.
const WAITING: usize = 24_000;
const RETRY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NotFound,
    Connected,
    InUse,
    /// On Linux, where the user must be in a group for this.
    NotAllowed,
    MoreThanOne,
    /// The original firmware sends no samples.
    NeedsVersion2,
}

impl State {
    pub const ALL: [Self; 6] = [
        Self::NotFound,
        Self::Connected,
        Self::InUse,
        Self::NotAllowed,
        Self::MoreThanOne,
        Self::NeedsVersion2,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Self::NotFound => "Not found",
            Self::Connected => "Connected",
            Self::InUse => "In use by another program",
            Self::NotAllowed => "No right to use the port",
            Self::MoreThanOne => "More than one Scope",
            Self::NeedsVersion2 => "Needs firmware version 2",
        }
    }
}

#[derive(Default)]
struct Shared {
    listeners: Mutex<Vec<Producer<Frame>>>,
    state: AtomicU8,
    stop: AtomicBool,
}

pub struct Feed {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// The feed that runs already, or a new one. It ends with the last one that holds it, and then the
    /// port is free again.
    pub fn get() -> io::Result<Arc<Self>> {
        static FEED: Mutex<Weak<Feed>> = Mutex::new(Weak::new());
        let mut feed = lock(&FEED);
        if let Some(feed) = feed.upgrade() {
            return Ok(feed);
        }
        let new = Arc::new(Self::start(|| Source::open(None))?);
        *feed = Arc::downgrade(&new);
        Ok(new)
    }

    fn start(open: impl Fn() -> io::Result<Source> + Send + 'static) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let work = {
            let shared = Arc::clone(&shared);
            move || {
                while !shared.stop.load(Relaxed) {
                    let error = run(&shared, &open).err();
                    let state = error.map_or(State::NotFound, |e| reason(&e));
                    let before = shared.state.swap(state as u8, Relaxed);
                    let pause = match state {
                        // Each try takes the port for a moment, and another program may want that
                        // Scope.
                        State::NeedsVersion2 => 10 * RETRY,
                        // The program that shared the Scope has closed, so its port is free.
                        _ if before == State::Connected as u8 => RETRY / 20,
                        _ => RETRY,
                    };
                    if !shared.stop.load(Relaxed) {
                        thread::park_timeout(pause);
                    }
                }
            }
        };
        let thread = thread::Builder::new().name("Labor Scope".into()).spawn(work)?;
        Ok(Self { shared, thread: Some(thread) })
    }

    /// All samples from now on.
    pub fn listen(&self) -> Consumer<Frame> {
        let (producer, consumer) = RingBuffer::new(WAITING);
        lock(&self.shared.listeners).push(producer);
        consumer
    }

    pub fn state(&self) -> State {
        State::ALL[self.shared.state.load(Relaxed) as usize]
    }
}

impl Drop for Feed {
    /// Waits for the thread, as the music program may unload the plugin right after this.
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            thread.join().ok();
        }
    }
}

fn run(shared: &Shared, open: impl Fn() -> io::Result<Source>) -> io::Result<()> {
    let mut scope = open()?;
    if shared.stop.load(Relaxed) {
        return Ok(()); // the next line can take a second
    }
    scope.start_recording()?;
    shared.state.store(State::Connected as u8, Relaxed);
    while !shared.stop.load(Relaxed) {
        let batch = scope.next_samples()?;
        lock(&shared.listeners).retain_mut(|listener| {
            for frame in &batch.frames {
                listener.push(*frame).ok(); // a music program that stands still misses them
            }
            !listener.is_abandoned()
        });
    }
    scope.stop_recording()
}

fn reason(error: &io::Error) -> State {
    match error.kind() {
        io::ErrorKind::PermissionDenied => State::NotAllowed,
        io::ErrorKind::InvalidInput => State::MoreThanOne,
        io::ErrorKind::Unsupported => State::NeedsVersion2,
        // A port that is in use gives the same error as none.
        io::ErrorKind::NotFound if link::find().is_ok_and(|ports| !ports.is_empty()) => {
            State::InUse
        }
        _ => State::NotFound,
    }
}

/// Nothing in here can be left half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_each_listener_the_same_and_stops() {
        let feed = Feed::start(|| Ok(Source::demo())).unwrap();
        let (mut first, second) = (feed.listen(), feed.listen());
        drop(second);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(feed.state(), State::Connected);
        let count = first.slots();
        assert!((7_000..24_000).contains(&count), "{count}");
        assert!((0..count).any(|_| first.pop().unwrap() != [0; 3]));
        assert_eq!(lock(&feed.shared.listeners).len(), 1);
        drop(feed);
        assert!(first.is_abandoned());
    }

    #[test]
    fn tells_why_there_is_nothing() {
        for (kind, state) in [
            (io::ErrorKind::PermissionDenied, State::NotAllowed),
            (io::ErrorKind::InvalidInput, State::MoreThanOne),
            (io::ErrorKind::Unsupported, State::NeedsVersion2),
        ] {
            let feed = Feed::start(move || Err(kind.into())).unwrap();
            thread::sleep(Duration::from_millis(100));
            assert_eq!(feed.state(), state);
        }
    }
}
