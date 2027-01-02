//! Lets several programs use one Scope. Only one can open its port, so that one also serves the
//! others on this computer, which send it the requests that they would send to the Scope.

use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{Receiver, Sender, SyncSender, channel, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use scope_protocol::{PART, Picture, Request, Samples, Settings};

use super::{BYTES, Link, strange};

/// Only for programs on this computer.
/// shortcut: programs share one Scope, a second one is for one program. Give each its own number once
/// somebody has two.
pub const ADDRESS: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 24_048);
/// What a program says first. The last byte but one is for changes in here.
const HELLO: [u8; 8] = *b"LSCOPE\x01\n";
const GREETING: Duration = Duration::from_millis(500);
/// The Scope takes long to save a state. After this it is gone.
const PATIENCE: Duration = Duration::from_secs(3);
/// Parts that wait for a program: one to five seconds.
const WAITING: usize = 2000;

/// The connection to the program that has the port, which can be this one.
pub struct Shared {
    stream: TcpStream,
    // After the stream, as it waits for the end of all connections.
    _hub: Option<Hub>,
}

impl Shared {
    /// Joins the program that has the Scope on `port`.
    pub fn join(stream: TcpStream, port: &str, hub: Option<Hub>) -> io::Result<Link<Self>> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(super::MOMENT))?;
        let mut shared = Self { stream, _hub: hub };
        shared.write_all(&HELLO)?;
        let mut len = [0];
        shared.read_exact(&mut len)?;
        let mut name = vec![0; len[0] as usize];
        shared.read_exact(&mut name)?;
        if !name.eq_ignore_ascii_case(port.as_bytes()) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "It has another Scope."));
        }
        // It ends the connection when the Scope does not answer, so this is only for its own trouble.
        shared.stream.set_read_timeout(Some(PATIENCE + GREETING))?;
        let mut link = Link::new(shared);
        link.dirty = false;
        Ok(link)
    }
}

pub fn connect() -> io::Result<TcpStream> {
    TcpStream::connect_timeout(&ADDRESS, GREETING)
}

/// A port can have more names. All programs must use the same one.
pub fn plain_name(name: &str) -> String {
    // Not on Windows, where this would open the port.
    let real = if cfg!(unix) { std::fs::canonicalize(name).ok() } else { None };
    let name = real.as_ref().and_then(|path| path.to_str()).unwrap_or(name);
    // On Windows, and on a Mac.
    name.trim_start_matches(r"\\.\").replace("/dev/tty.", "/dev/cu.")
}

impl Read for Shared {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        match self.stream.read(to) {
            Ok(0) => Err(gone()),
            result => result.map_err(plain),
        }
    }
}

impl Write for Shared {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes).map_err(plain)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn plain(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::Interrupted => error,
        // Each system has its own for this.
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => io::ErrorKind::TimedOut.into(),
        _ => gone(),
    }
}

fn gone() -> io::Error {
    let why = "The connection to the Scope has ended. It is off or unplugged, or the program that \
               shared it has closed.";
    io::Error::new(io::ErrorKind::ConnectionAborted, why)
}

enum Message {
    Join(u32, Arc<TcpStream>),
    Ask(u32, Request),
    Leave(u32),
    Stop,
}

/// Serves the port to all programs, until it is dropped or the Scope is gone.
pub struct Hub {
    messages: SyncSender<Message>,
    stopped: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Hub {
    /// Serves `port`, of a Scope with version 2 that is not busy.
    pub fn start(
        port: impl Read + Write + Send + 'static,
        name: &str,
        listener: TcpListener,
    ) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        // In the order of arrival, so that no program can keep the others waiting.
        let (messages, receiver) = sync_channel(16);
        let (open, closed) = channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let mut hub = Self { messages, stopped: Arc::clone(&stopped), threads: Vec::new() };
        let worker = Worker {
            port,
            messages: receiver,
            stopped: Arc::clone(&stopped),
            closed,
            later: VecDeque::new(),
            clients: Vec::new(),
            mode: Mode::Off,
            next: 0,
            gaps: 0,
            shift: (0, 0),
            picture: None,
        };
        let thread = || thread::Builder::new().name("Labor Scope".into());
        hub.threads.push(thread().spawn(move || worker.work())?);
        let (messages, name) = (hub.messages.clone(), name.to_owned());
        let welcome = move || welcome(listener, &name, &messages, &stopped, open);
        hub.threads.push(thread().spawn(welcome)?);
        Ok(hub)
    }
}

impl Drop for Hub {
    /// Waits for all threads, as a music program may unload the plugin right after this.
    fn drop(&mut self) {
        self.stopped.store(true, SeqCst);
        self.messages.send(Message::Stop).ok();
        for thread in self.threads.drain(..) {
            thread.join().ok();
        }
    }
}

fn welcome(
    listener: TcpListener,
    name: &str,
    messages: &SyncSender<Message>,
    stopped: &AtomicBool,
    open: Sender<()>,
) {
    thread::scope(|scope| {
        let mut threads: Vec<thread::ScopedJoinHandle<()>> = Vec::new();
        for id in 0.. {
            if stopped.load(SeqCst) {
                break;
            }
            let Ok((stream, _)) = listener.accept() else {
                // Nobody. Waiting for the next one could only end with one.
                thread::sleep(Duration::from_millis(20));
                continue;
            };
            let serve = move || {
                serve(id, stream, name, messages, stopped).ok();
                messages.send(Message::Leave(id)).ok();
            };
            threads.extend(thread::Builder::new().spawn_scoped(scope, serve));
            for ended in threads.extract_if(.., |thread| thread.is_finished()) {
                ended.join().ok();
            }
        }
        drop((listener, open));
        // The scope itself only waits for what they do, not until they are gone.
        for thread in threads {
            thread.join().ok();
        }
    });
}

/// Passes on what one program asks.
fn serve(
    id: u32,
    mut stream: TcpStream,
    name: &str,
    messages: &SyncSender<Message>,
    stopped: &AtomicBool,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(GREETING))?;
    let mut bytes = [0; 8];
    stream.read_exact(&mut bytes)?;
    // A web page can also connect, but not say this.
    if bytes != HELLO {
        return Ok(());
    }
    stream.write_all(&[name.len() as u8])?;
    stream.write_all(name.as_bytes())?;
    // On Windows, closing the connection does not end a read that waits.
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    // A program that does not read its answers may not keep the others waiting.
    stream.set_write_timeout(Some(Duration::from_millis(50)))?;
    let shared = Arc::new(stream);
    let mut stream = &*shared;
    let ended = messages.send(Message::Join(id, Arc::clone(&shared))).is_err();
    // The worker ends all connections that it knows of after it has set this.
    if ended || stopped.load(SeqCst) {
        return Ok(());
    }
    loop {
        let mut count = 0;
        while count < bytes.len() {
            match stream.read(&mut bytes[count..]).map_err(plain) {
                Ok(0) => return Ok(()),
                Ok(more) => count += more,
                Err(e) if e.kind() == io::ErrorKind::TimedOut && !stopped.load(SeqCst) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        let Some(request) = Request::from_bytes(&bytes) else { return Ok(()) };
        if messages.send(Message::Ask(id, request)).is_err() {
            return Ok(());
        }
    }
}

/// What the Scope does for a program. The last one includes the others.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mode {
    Off,
    Watch,
    Record,
}

struct Client {
    id: u32,
    stream: Arc<TcpStream>,
    mode: Mode,
    samples: VecDeque<Samples>,
    /// The picture that it reads, and how many parts it has.
    picture: Option<(Arc<[u8; BYTES]>, usize)>,
}

/// The only one that talks to the Scope.
struct Worker<P> {
    port: P,
    messages: Receiver<Message>,
    stopped: Arc<AtomicBool>,
    /// Ends when nobody can join anymore.
    closed: Receiver<()>,
    /// Came in during a picture.
    later: VecDeque<Message>,
    clients: Vec<Client>,
    mode: Mode,
    /// The next sample and the gaps so far, for all programs.
    next: u32,
    gaps: u16,
    /// To add to those of the Scope, which starts at 0 each time.
    shift: (u32, u16),
    picture: Option<(Picture, Arc<[u8; BYTES]>)>,
}

impl<P: Read + Write> Worker<P> {
    fn work(mut self) {
        if self.run().is_ok() && self.mode != Mode::Off {
            self.tell(Request::StopRecording).ok();
        }
        self.stopped.store(true, SeqCst);
        let Self { port, messages, closed, later, mut clients, .. } = self;
        // First the address and the port, as one of the others wants them next.
        closed.recv().ok();
        drop(port);
        let joined = later.into_iter().chain(messages.try_iter());
        let joined = joined.filter_map(|message| match message {
            Message::Join(_, stream) => Some(stream),
            _ => None,
        });
        let known = clients.drain(..).map(|client| client.stream);
        for stream in known.chain(joined) {
            stream.shutdown(Shutdown::Both).ok();
        }
    }

    /// Fails when the Scope is gone.
    fn run(&mut self) -> io::Result<()> {
        loop {
            let message = self.later.pop_front().or_else(|| self.messages.recv().ok());
            match message {
                Some(Message::Join(id, stream)) => self.clients.push(Client {
                    id,
                    stream,
                    mode: Mode::Off,
                    samples: VecDeque::new(),
                    picture: None,
                }),
                Some(Message::Ask(id, request)) => self.answer(id, request)?,
                Some(Message::Leave(id)) => {
                    self.clients.retain(|client| client.id != id);
                    self.follow()?;
                }
                Some(Message::Stop) | None => return Ok(()),
            }
        }
    }

    fn answer(&mut self, id: u32, request: Request) -> io::Result<()> {
        let Some(at) = self.clients.iter().position(|client| client.id == id) else {
            return Ok(());
        };
        let part = match request {
            Request::Record => self.begin(at, Mode::Record)?,
            Request::Watch => self.begin(at, Mode::Watch)?,
            Request::Samples => self.samples(at)?,
            Request::StopRecording => {
                self.clients[at].mode = Mode::Off;
                return self.follow().map(drop);
            }
            Request::Hold => self.hold(at)?,
            Request::NextPart => {
                let picture = self.clients[at].picture.as_mut();
                let part = picture.and_then(|(bytes, part)| {
                    *part += 1;
                    bytes.as_chunks().0.get(*part - 1).copied()
                });
                // As the Scope: no answer after the last one.
                let Some(part) = part else { return Ok(()) };
                part
            }
            Request::FirstPart
            | Request::Settings
            | Request::Change(..)
            | Request::LoadState(_)
            | Request::SaveState(_)
            | Request::ResetVoltmeter => self.ask(request)?,
        };
        let mut stream = &*self.clients[at].stream;
        if stream.write_all(&part).is_err() {
            // Then its thread says that it has left.
            stream.shutdown(Shutdown::Both).ok();
        }
        Ok(())
    }

    fn begin(&mut self, at: usize, mode: Mode) -> io::Result<[u8; PART]> {
        self.clients[at].mode = mode;
        if !self.follow()? {
            // What is still in the Scope is from before. As many as it can hold, so that this ends.
            for _ in 0..300 {
                if self.fetch(Request::Samples)? == 0 {
                    break;
                }
            }
        }
        self.clients[at].samples.clear();
        Ok(self.nothing())
    }

    fn nothing(&self) -> [u8; PART] {
        Samples::new(self.next, self.gaps, 0, std::iter::empty()).to_bytes()
    }

    /// Lets the Scope do what the programs need together. Whether that is something else than before.
    fn follow(&mut self) -> io::Result<bool> {
        let mode = self.clients.iter().map(|client| client.mode).max().unwrap_or(Mode::Off);
        if mode == self.mode {
            return Ok(false);
        }
        self.mode = mode;
        let request = match mode {
            Mode::Off => return self.tell(Request::StopRecording).map(|()| true),
            Mode::Watch => Request::Watch,
            Mode::Record => Request::Record,
        };
        // It starts anew, and misses a moment for those that were looking.
        self.shift = (self.next, self.gaps.wrapping_add(1));
        self.fetch(request).map(|_| true)
    }

    /// Gets samples for all programs that want them, and how many the Scope still has.
    fn fetch(&mut self, request: Request) -> io::Result<u16> {
        let mut part = Samples::from_bytes(&self.ask(request)?).ok_or_else(strange)?;
        part.first = part.first.wrapping_add(self.shift.0);
        part.gaps = part.gaps.wrapping_add(self.shift.1);
        let count = part.frames().len();
        (self.next, self.gaps) = (part.first.wrapping_add(count as u32), part.gaps);
        if count == 0 {
            return Ok(0);
        }
        for client in self.clients.iter_mut().filter(|client| client.mode != Mode::Off) {
            if client.samples.len() == WAITING {
                // The numbers of the others show that it misses these.
                client.samples.pop_front();
            }
            client.samples.push_back(part);
        }
        Ok(part.waiting)
    }

    fn samples(&mut self, at: usize) -> io::Result<[u8; PART]> {
        if self.clients[at].mode != Mode::Off && self.clients[at].samples.is_empty() {
            self.fetch(Request::Samples)?;
        }
        let samples = &mut self.clients[at].samples;
        let Some(part) = samples.pop_front() else { return Ok(self.nothing()) };
        // As many as fit, so that a program that is behind catches up with one that asks all the time.
        let (mut frames, mut waiting) = (part.frames().to_vec(), part.waiting);
        while let Some(next) = samples.front() {
            let after = part.first.wrapping_add(frames.len() as u32);
            let room = Samples::MOST - frames.len();
            if (next.first, next.gaps) != (after, part.gaps) || room == 0 {
                waiting = next.frames().len() as u16;
                break;
            }
            waiting = next.waiting;
            let (now, later) = next.frames().split_at(room.min(next.frames().len()));
            frames.extend(now);
            let first = after.wrapping_add(now.len() as u32);
            let rest = Samples::new(first, next.gaps, next.waiting, later.iter().copied());
            samples.pop_front();
            if !rest.frames().is_empty() {
                samples.push_front(rest);
            }
        }
        Ok(Samples::new(part.first, part.gaps, waiting, frames.into_iter()).to_bytes())
    }

    /// Reads the whole picture at once, so that two programs cannot mix theirs.
    fn hold(&mut self, at: usize) -> io::Result<[u8; PART]> {
        let id = self.clients[at].id;
        let answer = self.ask(Request::Hold)?;
        let new = Settings::from_bytes(&answer).ok_or_else(strange)?.picture;
        let bytes = match &self.picture {
            Some((picture, bytes)) if *picture == new => Arc::clone(bytes),
            _ => {
                let mut bytes = [0; BYTES];
                for part in bytes.as_chunks_mut().0 {
                    *part = self.ask(Request::NextPart)?;
                    self.samples_first(id)?;
                }
                let bytes = Arc::new(bytes);
                self.picture = Some((new, Arc::clone(&bytes)));
                bytes
            }
        };
        self.clients[at].picture = Some((bytes, 0));
        Ok(answer)
    }

    /// Answers the programs that wait for samples, as sound cannot wait for a picture.
    fn samples_first(&mut self, reader: u32) -> io::Result<()> {
        for _ in 0..self.clients.len() {
            match self.messages.try_recv() {
                Ok(Message::Ask(id, Request::Samples)) if id != reader => {
                    self.answer(id, Request::Samples)?;
                }
                Ok(message) => self.later.push_back(message),
                Err(_) => break,
            }
        }
        Ok(())
    }

    fn tell(&mut self, request: Request) -> io::Result<()> {
        self.port.write_all(&request.to_bytes())?;
        self.port.flush()
    }

    fn ask(&mut self, request: Request) -> io::Result<[u8; PART]> {
        self.tell(request)?;
        let start = Instant::now();
        let mut part = [0; PART];
        let mut count = 0;
        while count < PART {
            match self.port.read(&mut part[count..]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(more) => count += more,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e)
                    if e.kind() == io::ErrorKind::TimedOut
                        && start.elapsed() < PATIENCE
                        && !self.stopped.load(SeqCst) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(part)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU16;

    use scope_protocol::{Device, PARTS, Setting};

    use super::*;
    use crate::{link::Batch, trace::Trace};

    /// A Scope with version 2. Each picture is new, and full of its own number. Each sample has the
    /// next number.
    #[derive(Default)]
    struct Scope {
        out: VecDeque<u8>,
        on: bool,
        first: u32,
        total: i16,
        picture: u32,
        part: usize,
        level: i16,
        /// Parts that it kept, as nobody asked for them.
        kept: Arc<AtomicU16>,
        unplugged: Arc<AtomicBool>,
        asked: Arc<std::sync::Mutex<Vec<Request>>>,
    }

    impl Write for Scope {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert!(self.out.is_empty(), "asked before the last answer was read");
            let request = Request::from_bytes(bytes.try_into().unwrap()).unwrap();
            self.asked.lock().unwrap().push(request);
            match request {
                Request::Record | Request::Watch => (self.on, self.first) = (true, 0),
                Request::StopRecording => {
                    self.on = false;
                    return Ok(8);
                }
                Request::Hold => (self.picture, self.part) = (self.picture + 1, 0),
                Request::Change(Setting::Level, level) => self.level = level,
                _ => {}
            }
            let part = match request {
                Request::FirstPart | Request::NextPart => {
                    self.part = if request == Request::FirstPart { 1 } else { self.part + 1 };
                    assert!(self.part <= PARTS);
                    [self.picture as u8; PART]
                }
                Request::Record | Request::Watch | Request::Samples => {
                    let frames = if self.on { 50 } else { 0 };
                    let start = self.total;
                    self.total = self.total.wrapping_add(frames);
                    let frames = (0..frames).map(|i| [start.wrapping_add(i); 3]);
                    let waiting = self.kept.load(SeqCst);
                    self.kept.store(waiting.saturating_sub(1), SeqCst);
                    let samples = Samples::new(self.first, 0, waiting, frames);
                    self.first += samples.frames().len() as u32;
                    samples.to_bytes()
                }
                _ => {
                    let (ranges, offsets) = ([0; 3], [0; 3]);
                    let count = self.picture;
                    let picture = Picture { count, time: 1, width: 512, ranges, offsets };
                    let value = |setting| match setting {
                        Setting::Level => self.level,
                        _ => 2,
                    };
                    Settings::new(value, picture, Device::default()).to_bytes()
                }
            };
            self.out.extend(part);
            Ok(8)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Scope {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            if self.unplugged.load(SeqCst) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if self.out.is_empty() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let count = to.len().min(64).min(self.out.len());
            self.out.drain(..count).zip(to).for_each(|(from, to)| *to = from);
            Ok(count)
        }
    }

    /// The program that was first, and where the others can join.
    fn first(scope: Scope) -> (Link<Shared>, SocketAddr) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let hub = Hub::start(scope, "COM7", listener).unwrap();
        (join(address, "COM7", Some(hub)).unwrap(), address)
    }

    fn join(address: SocketAddr, port: &str, hub: Option<Hub>) -> io::Result<Link<Shared>> {
        Shared::join(TcpStream::connect(address)?, port, hub)
    }

    fn number(batch: &Batch, last: &mut Option<i16>) {
        for frame in &batch.frames {
            if let Some(last) = *last {
                assert_eq!(frame[0], last.wrapping_add(1));
            }
            *last = Some(frame[0]);
        }
    }

    /// Whether all parts are of the same picture.
    fn whole(trace: &Trace) -> bool {
        (0..=u8::MAX).any(|value| trace.same_picture(&Trace::from_bytes(&[value; BYTES])))
    }

    #[test]
    fn gives_all_programs_every_sample() {
        let (mut plugin, address) = first(Scope::default());
        plugin.start_recording().unwrap();
        let mut last = None;
        number(&plugin.samples().unwrap(), &mut last);

        let window = thread::spawn(move || {
            let mut window = join(address, "com7", None).unwrap();
            window.start_watching().unwrap();
            let mut last = None;
            for _ in 0..200 {
                let batch = window.samples().unwrap();
                assert!(batch.lost == 0 && !batch.gap);
                number(&batch, &mut last);
                assert!(whole(&window.read().unwrap()));
            }
            assert!(last.is_some());
        });
        let mut count = 0;
        while !window.is_finished() {
            let batch = plugin.samples().unwrap();
            assert!(batch.lost == 0 && !batch.gap);
            number(&batch, &mut last);
            count += batch.frames.len();
            assert!(whole(&plugin.read().unwrap()));
        }
        window.join().unwrap();
        assert!(count > 1000, "{count}");
    }

    #[test]
    fn records_while_another_program_looks() {
        let scope = Scope::default();
        let asked = Arc::clone(&scope.asked);
        let (mut window, address) = first(scope);
        window.start_watching().unwrap();
        window.samples().unwrap();

        let mut plugin = join(address, "COM7", None).unwrap();
        plugin.start_recording().unwrap();
        assert!(!plugin.samples().unwrap().gap);
        // Those from before come first.
        let batches: Vec<_> = (0..3).map(|_| window.samples().unwrap()).collect();
        assert!(batches.iter().any(|batch| batch.gap));
        assert!(batches.iter().all(|batch| batch.lost == 0));

        // The Scope may save its settings again, and stops with the last one.
        drop(plugin);
        while asked.lock().unwrap().iter().filter(|r| **r == Request::Watch).count() < 2 {
            thread::sleep(Duration::from_millis(1));
        }
        window.samples().unwrap();
        drop(window);
        assert_eq!(asked.lock().unwrap().last(), Some(&Request::StopRecording));
    }

    #[test]
    fn sound_does_not_wait_for_the_rest() {
        let scope = Scope::default();
        let kept = Arc::clone(&scope.kept);
        let (mut plugin, _) = first(scope);
        plugin.start_recording().unwrap();
        kept.store(200, SeqCst);
        assert_eq!(plugin.samples_of(1).unwrap().frames.len(), 50);
        assert_eq!(plugin.samples().unwrap().frames.len(), 200 * 50);
    }

    #[test]
    fn a_program_that_is_behind_catches_up() {
        let scope = Scope::default();
        let asked = Arc::clone(&scope.asked);
        let (mut plugin, address) = first(scope);
        plugin.start_recording().unwrap();
        let mut window = join(address, "COM7", None).unwrap();
        window.start_watching().unwrap();
        for _ in 0..100 {
            plugin.samples().unwrap();
        }
        let before = asked.lock().unwrap().len();
        let (mut last, mut count) = (None, 0);
        for _ in 0..40 {
            let batch = window.samples_of(1).unwrap();
            assert!(batch.lost == 0 && !batch.gap);
            number(&batch, &mut last);
            count += batch.frames.len();
        }
        // In 40 full answers, without asking the Scope. The plugin had its first samples already.
        assert_eq!((count, asked.lock().unwrap().len()), (99 * 50, before));
    }

    #[test]
    fn a_recording_starts_with_new_samples() {
        let scope = Scope::default();
        let kept = Arc::clone(&scope.kept);
        let (mut idle, address) = first(scope);
        idle.start_recording().unwrap();
        kept.store(200, SeqCst);
        let mut other = join(address, "COM7", None).unwrap();
        other.start_recording().unwrap();
        assert_eq!(kept.load(SeqCst), 0);
        assert!(idle.samples().unwrap().frames.len() > 200 * 50);
    }

    #[test]
    fn others_wait_for_a_program_that_is_done_soon() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let other = thread::spawn(move || join(address, "COM7", None).err().unwrap());
        thread::sleep(Duration::from_millis(300));
        assert!(!other.is_finished());
        drop(listener);
        // Then the port is free for the other.
        assert_eq!(other.join().unwrap().kind(), io::ErrorKind::ConnectionAborted);
    }

    #[test]
    fn a_change_is_there_for_all() {
        let (mut window, address) = first(Scope::default());
        let mut other = join(address, "COM7", None).unwrap();
        window.change(&[(Setting::Level, 300)]).unwrap();
        assert_eq!(other.settings().unwrap().unwrap().get(Setting::Level), 300);
    }

    #[test]
    fn a_program_that_stands_still_keeps_nobody_waiting() {
        let (mut plugin, address) = first(Scope::default());
        plugin.start_recording().unwrap();
        let mut slow = join(address, "COM7", None).unwrap();
        slow.start_watching().unwrap();
        for _ in 0..WAITING + 10 {
            assert_eq!(plugin.samples().unwrap().lost, 0);
        }
        assert!(slow.samples().unwrap().lost > 0);
    }

    #[test]
    fn the_end_of_the_first_frees_the_scope_for_the_others() {
        let (first, address) = first(Scope::default());
        let mut other = join(address, "COM7", None).unwrap();
        other.start_recording().unwrap();
        // Also with a connection that says nothing, like one that looks for open ports.
        let _silent = TcpStream::connect(address).unwrap();
        let start = Instant::now();
        drop(first);
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        let error = other.samples().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted, "{error}");
        let listener = TcpListener::bind(address).unwrap();
        let hub = Hub::start(Scope::default(), "COM7", listener).unwrap();
        join(address, "COM7", Some(hub)).unwrap().start_recording().unwrap();
    }

    #[test]
    fn all_notice_a_scope_that_is_gone() {
        let scope = Scope::default();
        let unplugged = Arc::clone(&scope.unplugged);
        let (mut first, address) = first(scope);
        let mut other = join(address, "COM7", None).unwrap();
        unplugged.store(true, SeqCst);
        assert!(first.settings().is_err());
        assert!(other.settings().is_err());
        assert!(join(address, "COM7", None).is_err());
    }

    #[test]
    fn refuses_what_is_no_program_of_ours() {
        let (mut first, address) = first(Scope::default());
        assert!(join(address, "COM8", None).is_err());
        let mut page = TcpStream::connect(address).unwrap();
        page.write_all(b"POST / HTTP/1.1\r\n").unwrap();
        // Closed without an answer.
        assert!(!matches!(page.read(&mut [0; 8]), Ok(1..)));
        first.settings().unwrap();
    }
}
