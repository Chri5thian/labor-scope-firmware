//! The connection. The Scope's USB serial port answers a request of 8 bytes with one part of 768
//! bytes. The original firmware only sends its picture. Version 2 also sends and changes its
//! settings, and records.

use std::{
    f64::consts::TAU,
    io::{self, Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

use scope_meters::lissajous;
use scope_protocol::{
    Device, Frame, PART, Picture, Request, STATES, Samples, Screen, Setting, Settings,
};
use serialport::SerialPortType;

use self::share::{ADDRESS, Hub, Shared};
use crate::{
    settings::{needs_complete, sorted},
    trace::{BYTES, CHANNELS, COLUMNS, RANGES, SAMPLE_RATE, Setup, Trace, WIDTHS},
};

mod share;

const VENDOR: u16 = 0x381A;
const PRODUCT: u16 = 0x1002;
/// Never 1200: that restarts the Scope into its update mode.
const BAUD: u32 = 115_200;
const _: () = assert!(BAUD != 1200);
const TIMEOUT: Duration = Duration::from_millis(500);
/// For a program that uses the Scope for a moment.
const MOMENT: Duration = Duration::from_secs(2);
/// How long to wait when the Scope has nothing new.
const PAUSE: Duration = Duration::from_millis(4);

/// Names of the serial ports of all connected Scopes.
pub fn find() -> io::Result<Vec<String>> {
    let ports = serialport::available_ports()?;
    let names = ports.into_iter().filter(|p| is_scope(&p.port_type)).map(|p| p.port_name);
    // A Mac has each port twice, and only the other one, /dev/cu.*, is for programs like this.
    Ok(names.filter(|name| !name.starts_with("/dev/tty.")).collect())
}

fn is_scope(kind: &SerialPortType) -> bool {
    matches!(kind, SerialPortType::UsbPort(usb) if (usb.vid, usb.pid) == (VENDOR, PRODUCT))
}

/// What bytes go through: the port itself, or the program that has it.
#[doc(hidden)]
pub trait Port: Read + Write + Send {}

impl<P: Read + Write + Send> Port for P {}

/// Where pictures come from.
#[non_exhaustive]
pub enum Source {
    // Parts of the program. They can change in every version.
    #[doc(hidden)]
    Usb(Link<Box<dyn Port>>),
    #[doc(hidden)]
    Demo(Box<Demo>),
}

impl Source {
    /// Opens the Scope on `port`, or the only one that is connected. With version 2 of the firmware,
    /// other programs with this library can use it at the same time. They lose it for a moment when the
    /// one that was first closes.
    pub fn open(port: Option<&str>) -> io::Result<Self> {
        Self::open_for(port, true)
    }

    /// As [`Self::open`], but does not let other programs use the Scope through this one. They wait a
    /// moment, as with the original firmware.
    #[doc(hidden)]
    pub fn open_briefly(port: Option<&str>) -> io::Result<Self> {
        Self::open_for(port, false)
    }

    fn open_for(port: Option<&str>, shares: bool) -> io::Result<Self> {
        let name = match port {
            Some(name) => name.to_owned(),
            None => {
                let mut found = find()?;
                match found.len() {
                    0 => {
                        return Err(io::Error::new(
                            io::ErrorKind::NotFound,
                            "No Labor Scope found. Is it connected with a USB cable and switched on?",
                        ));
                    }
                    1 => found.remove(0),
                    _ => {
                        let found = found.join(", ");
                        return Err(wrong(format!(
                            "More than one Labor Scope found. Choose a port: {found}"
                        )));
                    }
                }
            }
        };
        let name = share::plain_name(&name);
        let start = Instant::now();
        let mut again = true;
        let port = loop {
            let error = match serialport::new(&name, BAUD).timeout(TIMEOUT).open() {
                Ok(port) => break port,
                Err(error) => error,
            };
            let refused =
                match share::connect().and_then(|stream| Shared::join(stream, &name, None)) {
                    Ok(link) => return Ok(Self::Usb(link.boxed())),
                    Err(e) if start.elapsed() < MOMENT => e.kind(),
                    Err(_) => return Err(closed(&name, error)),
                };
            match refused {
                // The other program only needed the Scope for a moment.
                io::ErrorKind::ConnectionAborted => again = true,
                // Once: a program of ours can just have opened the port.
                io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut if again => {
                    again = false;
                    std::thread::sleep(PAUSE);
                }
                _ => return Err(closed(&name, error)),
            }
        };
        // Right away, so that other programs know that they can wait.
        let listener = TcpListener::bind(ADDRESS).ok();
        let mut link = Link::new(port);
        if !shares {
            link.listener = listener;
            return Ok(Self::Usb(link.boxed()));
        }
        // The original firmware is for one program. So is another one without these.
        if link.settings()?.is_none() {
            return Ok(Self::Usb(link.boxed()));
        }
        let Some(listener) = listener else { return Ok(Self::Usb(link.boxed())) };
        let Ok(stream) = share::connect() else { return Ok(Self::Usb(link.boxed())) };
        let hub = Hub::start(link.port, &name, listener)?;
        Ok(Self::Usb(Shared::join(stream, &name, Some(hub))?.boxed()))
    }

    /// Made-up signals, to try a program without a Scope.
    pub fn demo() -> Self {
        Self::Demo(Box::new(Demo::new()))
    }

    /// The picture on the scope screen. It only changes while that runs, and with the original firmware
    /// only while that screen is open.
    pub fn read(&mut self) -> io::Result<Trace> {
        match self {
            Self::Usb(link) => link.read(),
            Self::Demo(demo) => Ok(demo.read()),
        }
    }

    /// The settings of the Scope. None with the original firmware, which does not send them.
    pub fn settings(&mut self) -> io::Result<Option<Settings>> {
        match self {
            Self::Usb(link) => link.settings(),
            Self::Demo(demo) => Ok(Some(demo.settings)),
        }
    }

    /// Changes settings, and gives all as they are then.
    pub fn change(&mut self, changes: &[(Setting, i16)]) -> io::Result<Settings> {
        if let Some((setting, _)) = changes.iter().find(|(s, _)| !Setting::ALL.contains(s)) {
            return Err(wrong(format!("There is no {setting:?}: the channels are 0 to 2.")));
        }
        match self {
            Self::Usb(link) => link.change(changes),
            Self::Demo(demo) => Ok(demo.change(changes)),
        }
    }

    /// Takes the settings of all measuring screens from a state, from 0. Gives them as they are then.
    pub fn load_state(&mut self, slot: u8) -> io::Result<Settings> {
        match self {
            Self::Usb(link) => link.load_state(slot),
            Self::Demo(demo) => demo.load_state(slot),
        }
    }

    /// Saves the settings of all measuring screens in a state, from 0, instead of what it has.
    pub fn save_state(&mut self, slot: u8) -> io::Result<Settings> {
        if slot >= STATES {
            return Err(wrong(format!("There is no state {slot}: they are 0 to {}.", STATES - 1)));
        }
        match self {
            Self::Usb(link) => link.save_state(slot),
            Self::Demo(demo) => Ok(demo.save_state(slot)),
        }
    }

    /// Starts the lowest and highest value of the Scope's voltmeter again.
    pub fn reset_voltmeter(&mut self) -> io::Result<()> {
        match self {
            Self::Usb(link) => link.reset_voltmeter(),
            Self::Demo(_) => Ok(()),
        }
    }

    /// Whether the Scope can record without gaps. Only the original firmware cannot.
    pub fn records(&mut self) -> io::Result<bool> {
        Ok(self.settings()?.is_some())
    }

    /// Lets the Scope keep all samples from now on, for [`Self::samples`].
    pub fn start_recording(&mut self) -> io::Result<()> {
        match self {
            Self::Usb(link) => link.start_recording(),
            Self::Demo(demo) => {
                demo.recording = Some((Instant::now(), 0));
                Ok(())
            }
        }
    }

    /// As [`Self::start_recording`], but only to look at: the Scope may save a file meanwhile, and
    /// then misses samples.
    pub fn start_watching(&mut self) -> io::Result<()> {
        match self {
            Self::Usb(link) => link.start_watching(),
            Self::Demo(_) => self.start_recording(),
        }
    }

    /// The samples since the last call. Waits a moment if there are none. Call it at least twice a
    /// second, as the Scope cannot keep more.
    pub fn samples(&mut self) -> io::Result<Batch> {
        match self {
            Self::Usb(link) => link.samples(),
            Self::Demo(demo) => Ok(demo.samples()),
        }
    }

    /// As [`Self::samples`], but for sound: what is there first, without waiting for the rest.
    #[doc(hidden)]
    pub fn next_samples(&mut self) -> io::Result<Batch> {
        match self {
            Self::Usb(link) => link.samples_of(1),
            Self::Demo(_) => self.samples(),
        }
    }

    pub fn stop_recording(&mut self) -> io::Result<()> {
        match self {
            Self::Usb(link) => link.stop_recording(),
            Self::Demo(demo) => {
                demo.recording = None;
                Ok(())
            }
        }
    }
}

fn closed(name: &str, e: serialport::Error) -> io::Error {
    let denied = matches!(e.kind, serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied));
    let why = if denied && cfg!(target_os = "linux") {
        "Your user may not use serial ports. Add it to the group that owns this port, often dialout \
         or uucp, and log in again."
    } else {
        "Is another program using the Scope?"
    };
    let why = format!("Cannot open {name}. {why} ({e})");
    io::Error::new(io::Error::from(e).kind(), why)
}

/// Samples of a recording, in millivolts at the inputs, [`SAMPLE_RATE`] a second.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub frames: Vec<Frame>,
    /// Samples missing before these, as the computer was too slow.
    pub lost: u64,
    /// The Scope missed some before these, as it does when it saves a file. It does not know how
    /// many.
    pub gap: bool,
}

pub struct Link<P> {
    port: P,
    /// Where other programs wait until this one is done. After the port, as they want that next.
    listener: Option<TcpListener>,
    /// Bytes of an earlier, broken off transfer may still come in.
    dirty: bool,
    /// Whether the Scope sends its settings, once that is known.
    synced: Option<bool>,
    last: Option<(Picture, Trace)>,
    /// The next sample of the recording, and the gaps so far.
    next: u32,
    gaps: u16,
    /// Samples after a gap, for the next batch.
    ahead: Option<Box<Samples>>,
    /// What went wrong after the last batch.
    failed: Option<io::Error>,
}

impl<P: Read + Write> Link<P> {
    pub fn new(port: P) -> Self {
        Self {
            port,
            listener: None,
            dirty: true,
            synced: None,
            last: None,
            next: 0,
            gaps: 0,
            ahead: None,
            failed: None,
        }
    }

    fn boxed(self) -> Link<Box<dyn Port>>
    where
        P: Send + 'static,
    {
        let Self { port, listener, dirty, synced, last, next, gaps, ahead, failed } = self;
        Link { port: Box::new(port), listener, dirty, synced, last, next, gaps, ahead, failed }
    }

    /// Does `work` with a Scope that sends its settings, or `other` with the original firmware.
    fn with<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> io::Result<T>,
        other: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        if self.dirty {
            self.drain()?;
        }
        self.dirty = true;
        let synced = match self.synced {
            Some(known) => known,
            None => {
                // The original only answers the second one, so this never waits in vain.
                self.send(Request::Settings)?;
                let synced = Settings::from_bytes(&self.ask(Request::FirstPart)?).is_some();
                if synced {
                    self.receive()?;
                    // An ended program can have left a recording on.
                    self.send(Request::StopRecording)?;
                }
                *self.synced.insert(synced)
            }
        };
        let done = if synced { work(self) } else { other(self) };
        // Without an answer to wait for, nothing can still come in.
        self.dirty = done.as_ref().is_err_and(|e| {
            !matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::NotFound)
        });
        done
    }

    pub fn read(&mut self) -> io::Result<Trace> {
        self.with(Self::read_held, Self::read_twice)
    }

    /// The Scope holds its picture, and says how it was made.
    fn read_held(&mut self) -> io::Result<Trace> {
        let picture = self.ask_settings(Request::Hold)?.picture;
        if let Some((_, trace)) = self.last.as_ref().filter(|(last, _)| *last == picture) {
            std::thread::sleep(PAUSE);
            return Ok(trace.clone());
        }
        let mut bytes = [0; BYTES];
        for part in bytes.as_chunks_mut().0 {
            *part = self.ask(Request::NextPart)?;
        }
        let mut trace = Trace::from_bytes(&bytes);
        trace.setup = Some(Setup::from(&picture));
        self.last = Some((picture, trace.clone()));
        Ok(trace)
    }

    /// The original does not hold its picture during the transfer. If a part has changed by now, a
    /// new one came in between.
    fn read_twice(&mut self) -> io::Result<Trace> {
        let mut bytes = [0; BYTES];
        let requests =
            std::iter::once(Request::FirstPart).chain(std::iter::repeat(Request::NextPart));
        for (part, request) in bytes.as_chunks_mut().0.iter_mut().zip(requests.clone()) {
            *part = self.ask(request)?;
        }
        let mut torn = false;
        for (part, request) in bytes.as_chunks().0.iter().zip(requests) {
            if self.ask(request)? != *part {
                torn = true;
                break;
            }
        }
        let mut trace = Trace::from_bytes(&bytes);
        trace.torn = torn;
        Ok(trace)
    }

    pub fn settings(&mut self) -> io::Result<Option<Settings>> {
        self.with(|link| link.ask_settings(Request::Settings).map(Some), |_| Ok(None))
    }

    pub fn change(&mut self, changes: &[(Setting, i16)]) -> io::Result<Settings> {
        let work = |link: &mut Self| {
            if changes.iter().any(|(setting, _)| needs_complete(*setting)) {
                link.ask_complete()?;
            }
            for (setting, value) in sorted(changes) {
                link.ask_settings(Request::Change(setting, value))?;
            }
            link.ask_settings(Request::Settings)
        };
        self.with(work, |_| Err(original("change its settings from the computer")))
    }

    /// The settings of a Scope that has those of all screens. The first version 2 does not answer
    /// any request about the others.
    fn ask_complete(&mut self) -> io::Result<Settings> {
        let settings = self.ask_settings(Request::Settings)?;
        settings.is_complete().then_some(settings).ok_or_else(|| {
            let why = "This Scope has an early version 2, which calls itself v5.0. The computer can only \
                       use its scope screen. Install the newest firmware.";
            io::Error::new(io::ErrorKind::Unsupported, why)
        })
    }

    pub fn load_state(&mut self, slot: u8) -> io::Result<Settings> {
        let work = |link: &mut Self| {
            filled(&link.ask_complete()?, slot)?;
            link.ask_settings(Request::LoadState(slot))
        };
        self.with(work, |_| Err(original("load a state from the computer")))
    }

    pub fn save_state(&mut self, slot: u8) -> io::Result<Settings> {
        let work = |link: &mut Self| {
            link.ask_complete()?;
            link.send(Request::SaveState(slot))?;
            // Its memory can take longer than one answer may.
            let mut answer = link.receive();
            for _ in 0..5 {
                if !answer.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::TimedOut) {
                    break;
                }
                answer = link.receive();
            }
            Settings::from_bytes(&answer?).ok_or_else(strange)
        };
        let settings = self.with(work, |_| Err(original("save a state from the computer")))?;
        // Not in there, as an error in there is one of the connection.
        let saved = settings.device.states >> slot & 1 == 1;
        saved.then_some(settings).ok_or_else(|| io::Error::other("The Scope could not save it."))
    }

    pub fn reset_voltmeter(&mut self) -> io::Result<()> {
        let work = |link: &mut Self| {
            link.ask_complete()?;
            link.ask_settings(Request::ResetVoltmeter).map(drop)
        };
        self.with(work, |_| Err(original("reset its voltmeter from the computer")))
    }

    pub fn start_recording(&mut self) -> io::Result<()> {
        self.start(Request::Record)
    }

    pub fn start_watching(&mut self) -> io::Result<()> {
        self.start(Request::Watch)
    }

    fn start(&mut self, mut request: Request) -> io::Result<()> {
        let work = |link: &mut Self| {
            // The first version 2 never saves a file by itself, so there it is the same.
            if !link.ask_settings(Request::Settings)?.is_complete() {
                request = Request::Record;
            }
            let start = link.ask_samples(request)?;
            link.next = start.first.wrapping_add(start.frames().len() as u32);
            link.gaps = start.gaps;
            (link.ahead, link.failed) = (None, None);
            Ok(())
        };
        self.with(work, |_| Err(original("record without gaps")))
    }

    pub fn samples(&mut self) -> io::Result<Batch> {
        // As many as the Scope can hold, so that this always ends.
        self.samples_of(300)
    }

    /// Of at most so many parts.
    fn samples_of(&mut self, most: usize) -> io::Result<Batch> {
        if let Some(error) = self.failed.take() {
            self.dirty = true;
            return Err(error);
        }
        let batch =
            self.with(|link| link.read_samples(most), |_| Err(original("record without gaps")));
        // The answer that was late can still come in.
        self.dirty |= self.failed.is_some();
        batch
    }

    /// Up to the next place where some are missing, if there is one.
    fn read_samples(&mut self, most: usize) -> io::Result<Batch> {
        let mut batch = Batch::default();
        for _ in 0..most {
            let part = match self
                .ahead
                .take()
                .map_or_else(|| self.ask_samples(Request::Samples), |part| Ok(*part))
            {
                Ok(part) => part,
                // Those that are here already count.
                Err(error) if !batch.frames.is_empty() => {
                    self.failed = Some(error);
                    break;
                }
                Err(error) => return Err(error),
            };
            let lost = part.first.wrapping_sub(self.next);
            if lost > u32::MAX / 2 {
                return Err(io::Error::other("The Scope has restarted."));
            }
            if lost > 0 || part.gaps != self.gaps {
                if !batch.frames.is_empty() {
                    self.ahead = Some(Box::new(part));
                    break;
                }
                (batch.lost, batch.gap) =
                    (batch.lost + lost as u64, batch.gap || part.gaps != self.gaps);
            }
            batch.frames.extend(part.frames());
            (self.next, self.gaps) =
                (part.first.wrapping_add(part.frames().len() as u32), part.gaps);
            if part.waiting == 0 {
                break;
            }
        }
        if batch.frames.is_empty() {
            std::thread::sleep(PAUSE);
        }
        Ok(batch)
    }

    pub fn stop_recording(&mut self) -> io::Result<()> {
        self.with(|link| link.send(Request::StopRecording), |_| Ok(()))
    }

    fn ask_settings(&mut self, request: Request) -> io::Result<Settings> {
        Settings::from_bytes(&self.ask(request)?).ok_or_else(strange)
    }

    fn ask_samples(&mut self, request: Request) -> io::Result<Samples> {
        Samples::from_bytes(&self.ask(request)?).ok_or_else(strange)
    }

    fn ask(&mut self, request: Request) -> io::Result<[u8; PART]> {
        self.send(request)?;
        self.receive()
    }

    fn send(&mut self, request: Request) -> io::Result<()> {
        self.port.write_all(&request.to_bytes())?;
        self.port.flush()
    }

    fn receive(&mut self) -> io::Result<[u8; PART]> {
        let mut part = [0; PART];
        self.port.read_exact(&mut part).map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => io::Error::new(e.kind(), "The Scope does not answer."),
            _ => e,
        })?;
        Ok(part)
    }

    fn drain(&mut self) -> io::Result<()> {
        let mut rest = [0; PART];
        // More than all buffers can hold, also in pieces of 64 bytes, so this always ends.
        for _ in 0..1000 {
            match self.port.read(&mut rest) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

/// Whether there is something in that state.
fn filled(settings: &Settings, slot: u8) -> io::Result<()> {
    if slot < STATES && settings.device.states >> slot & 1 == 1 {
        return Ok(());
    }
    let why = format!("State {} of the Scope is empty.", slot as u16 + 1);
    Err(io::Error::new(io::ErrorKind::NotFound, why))
}

fn strange() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "The Scope gave an answer that this version does not know. Is there a newer version?",
    )
}

fn wrong(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn original(what: &str) -> io::Error {
    let why = format!("This Scope has its original firmware, which cannot {what}. Version 2 can.");
    io::Error::new(io::ErrorKind::Unsupported, why)
}

/// Made-up signals, to try the program without a Scope: a sine, a sawtooth and slow steps.
pub struct Demo {
    start: Instant,
    settings: Settings,
    /// The last picture, which stays when it is stopped.
    last: Option<Trace>,
    /// When the recording started, and how many samples were given.
    recording: Option<(Instant, u64)>,
    states: [Option<Settings>; STATES as usize],
}

impl Demo {
    fn new() -> Self {
        let first = |setting| match setting {
            Setting::Run | Setting::Time => 1,
            Setting::Width => COLUMNS as i16,
            Setting::Position => COLUMNS as i16 / 2,
            Setting::Grid | Setting::LissajousGrid => 3,
            Setting::Screen => Screen::Scope as i16,
            Setting::LissajousRun | Setting::SpectrumRun | Setting::SpectrumGrid => 1,
            Setting::LissajousTime => 10,
            Setting::SpectrumTop => 10,
            Setting::SpectrumMax => 24_000,
            Setting::SpectrumBlock => 1024,
            Setting::Brightness => 70,
            Setting::NoTrigger => 2,
            _ => 0,
        };
        let (ranges, offsets) = ([0; CHANNELS], [0; CHANNELS]);
        let picture = Picture { count: 0, time: 1, width: COLUMNS as i16, ranges, offsets };
        let device = Device { states: 0, board: 4, version: [2, 0] };
        let settings = Settings::new(first, picture, device);
        let states = [None; STATES as usize];
        Self { start: Instant::now(), settings, last: None, recording: None, states }
    }

    /// Volts after so many seconds.
    fn signal(channel: usize, t: f64) -> f64 {
        match channel {
            0 => 5.0 * (t * 440.0 * TAU).sin() * (0.8 + 0.2 * (t * 2.0).sin()),
            1 => 8.0 * ((t * 220.0).rem_euclid(1.0) - 0.5),
            _ => 2.0 + (t * 0.5 * TAU).sin(),
        }
    }

    /// As the Scope: all but what its Settings screen has.
    fn load_state(&mut self, slot: u8) -> io::Result<Settings> {
        filled(&self.settings, slot)?;
        let Some(saved) = self.states[slot as usize] else { return Ok(self.settings) };
        let (picture, device) = (self.settings.picture, self.settings.device);
        let value = |setting| match setting {
            Setting::Width
            | Setting::Brightness
            | Setting::Dim
            | Setting::ScreenSaver
            | Setting::FineTime
            | Setting::NoTrigger => self.settings.get(setting),
            _ => saved.get(setting),
        };
        self.settings = Settings::new(value, picture, device);
        Ok(self.settings)
    }

    fn save_state(&mut self, slot: u8) -> Settings {
        if let Some(state) = self.states.get_mut(slot as usize) {
            *state = Some(self.settings);
            self.settings.device.states |= 1 << slot;
        }
        self.settings
    }

    fn change(&mut self, changes: &[(Setting, i16)]) -> Settings {
        for (setting, value) in sorted(changes) {
            let next =
                |all: &[i16]| *all.iter().find(|&&one| one >= value).unwrap_or(&all[all.len() - 1]);
            let value = match setting {
                Setting::LissajousTime => {
                    let (count, span) = lissajous::points_for(value);
                    lissajous::time(count, span) as i16
                }
                Setting::SpectrumMax => next(&[1500, 3000, 6000, 12_000, 24_000]),
                Setting::SpectrumBlock => next(&[256, 512, 1024, 2048, 4096]),
                _ => value,
            };
            let width = self.settings.get(Setting::Width);
            if setting == Setting::Width && (value == width || !WIDTHS.contains(&(value as usize)))
            {
                continue;
            }
            let (low, high) = match setting {
                Setting::Time => (1, 2000),
                Setting::Channel
                | Setting::Source
                | Setting::Mode
                | Setting::Edge
                | Setting::LissajousChannel
                | Setting::LissajousAxes
                | Setting::SpectrumChannel
                | Setting::VoltmeterChannel
                | Setting::TunerChannel => (0, 2),
                Setting::Show | Setting::Grid | Setting::LissajousGrid => (0, 3),
                Setting::Position => (0, width),
                Setting::Scroll => ((128 - width) / 2, (width - 128) / 2),
                Setting::Measure => (0, 4),
                Setting::Level | Setting::Offset(_) | Setting::LissajousOffset(_) => {
                    (-20_000, 20_000)
                }
                Setting::Range(_) | Setting::LissajousRange(_) => (0, RANGES.len() as i16 - 1),
                Setting::Run
                | Setting::Coupling(_)
                | Setting::LissajousRun
                | Setting::LissajousDraw
                | Setting::SpectrumRun
                | Setting::SpectrumScale
                | Setting::SpectrumFrequency
                | Setting::SpectrumGrid
                | Setting::VoltmeterMode
                | Setting::FineTime => (0, 1),
                Setting::Screen => (Screen::Scope as i16, Screen::Menu as i16),
                Setting::SpectrumTop => (1, 10),
                Setting::SpectrumCursor => (0, 127),
                Setting::Brightness => (0, 100),
                Setting::Dim | Setting::ScreenSaver => (0, 10),
                Setting::NoTrigger => (0, 5),
                // Those with a list of their own above.
                _ => (value, value),
            };
            self.settings.set(setting, value.clamp(low, high));
            if setting == Setting::Width {
                self.settings.set(Setting::Position, value / 2);
                let most = (value - 128) / 2;
                let scroll = self.settings.get(Setting::Scroll).clamp(-most, most);
                self.settings.set(Setting::Scroll, scroll);
            }
        }
        self.settings
    }

    fn read(&mut self) -> Trace {
        // The Scope finishes a picture every 11 ms.
        std::thread::sleep(Duration::from_millis(11));
        if let Some(last) = self.last.as_ref().filter(|_| self.settings.get(Setting::Run) == 0) {
            return last.clone();
        }
        let setup = Setup::from(&self.settings);
        // The sine starts at the trigger.
        let now = (self.start.elapsed().as_secs_f64() * 220.0).floor() / 220.0;
        let position = self.settings.get(Setting::Position) as f64;
        let seconds = setup.seconds_per_column();
        let mut values = Vec::with_capacity(BYTES / 2);
        for (channel, input) in setup.inputs.iter().enumerate() {
            let columns: Vec<_> = (0..COLUMNS)
                .map(|i| {
                    if i >= setup.width {
                        return (0, 0);
                    }
                    let t = now + (i as f64 - position) * seconds;
                    let steps = setup.time_ms.min(32);
                    let scale = 1000.0 * (RANGES[0] / input.range) as f64;
                    (0..steps)
                        .map(|step| Self::signal(channel, t + seconds * step as f64 / steps as f64))
                        .map(|volts| (volts * scale + input.offset as f64 * 1000.0) as i16)
                        .fold((i16::MAX, i16::MIN), |(l, h), v| (l.min(v), h.max(v)))
                })
                .collect();
            values.extend(columns.iter().flat_map(|(low, _)| low.to_le_bytes()));
            values.extend(columns.iter().flat_map(|(_, high)| high.to_le_bytes()));
        }
        let bytes = values.as_slice().try_into().expect("three channels of 512 pairs");
        let mut trace = Trace::from_bytes(bytes);
        trace.setup = Some(setup);
        self.settings.picture.count += 1;
        self.last = Some(trace.clone());
        trace
    }

    fn samples(&mut self) -> Batch {
        std::thread::sleep(PAUSE);
        let Some((start, given)) = &mut self.recording else { return Batch::default() };
        let due = (start.elapsed().as_secs_f64() * SAMPLE_RATE) as u64;
        let frame = |i: u64| {
            let volts = |ch| Self::signal(ch, i as f64 / SAMPLE_RATE);
            std::array::from_fn(|ch| (volts(ch) * 1000.0) as i16)
        };
        let frames = (*given..due).map(frame).collect();
        *given = due;
        Batch { frames, lost: 0, gap: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_scope() {
        let usb = |vid, pid| {
            let (serial_number, manufacturer, product) = (None, None, None);
            let info = serialport::UsbPortInfo { vid, pid, serial_number, manufacturer, product };
            is_scope(&SerialPortType::UsbPort(info))
        };
        assert!(usb(0x381A, 0x1002));
        assert!(!usb(0x381A, 0x1003) && !usb(0x0925, 0x1002));
        assert!(!is_scope(&SerialPortType::Unknown));
    }
}
