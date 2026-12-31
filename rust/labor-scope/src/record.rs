//! Writes pictures to files.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};

use crate::trace::{CHANNELS, Setup, Trace};

/// Creates `path`. Does not replace a file unless `overwrite` is set.
fn create(path: &Path, overwrite: bool) -> io::Result<BufWriter<File>> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(!overwrite).create(overwrite).truncate(overwrite);
    options.open(path).map(BufWriter::new).map_err(|e| {
        let why = match e.kind() {
            io::ErrorKind::AlreadyExists => "it already exists".into(),
            _ => e.to_string(),
        };
        io::Error::new(e.kind(), format!("Cannot write {}: {why}.", path.display()))
    })
}

fn is_wav(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"))
}

/// Saves one picture: WAV when the name ends in .wav, otherwise CSV.
pub fn save(path: &Path, trace: &Trace, setup: &Setup, overwrite: bool) -> io::Result<()> {
    let mut out = create(path, overwrite)?;
    if is_wav(path) {
        write_wav(&mut out, trace, setup)?;
    } else {
        write_header(&mut out)?;
        write_rows(&mut out, 0, 0.0, trace, setup, setup.width)?;
    }
    out.flush()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recorded {
    pub pictures: usize,
    /// Pictures that changed while they were being read.
    pub torn: usize,
    /// Pictures with a signal larger than the Range setting allows.
    pub clipped: usize,
}

/// From this Time setting on the Scope can draw column by column, over the last picture, instead
/// of waiting for the trigger. Its "Trig Off T" setting says from where exactly: 100 to 2000 ms.
const SLOW_MS: u16 = 100;

/// Saves pictures as CSV rows.
pub struct Recorder {
    out: BufWriter<File>,
    setup: Setup,
    start: Instant,
    last: Option<Last>,
    pub done: Recorded,
}

struct Last {
    trace: Trace,
    received: f64,
    /// The last column that belongs to the picture, if it is not in the file yet.
    unsaved: Option<usize>,
    /// The Scope is drawing column by column.
    drawing: bool,
    /// The next picture has started, seen in one read so far.
    over: bool,
}

impl Recorder {
    pub fn create(path: &Path, setup: Setup, overwrite: bool) -> io::Result<Self> {
        if is_wav(path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "The Scope's own firmware sends separate pictures, with gaps between them, so a \
                 recording cannot be a WAV file. Use .csv, or save one picture as .wav.",
            ));
        }
        let mut out = create(path, overwrite)?;
        write_header(&mut out)?;
        out.flush()?;
        Ok(Self { out, setup, start: Instant::now(), last: None, done: Recorded::default() })
    }

    /// Adds `trace` if it is new: the Scope repeats a picture until it has the next one. While it
    /// draws column by column, each picture is saved once, when it is full.
    pub fn add(&mut self, trace: &Trace) -> io::Result<()> {
        let received = if self.last.is_some() { self.elapsed().as_secs_f64() } else { 0.0 };
        self.add_at(trace, received)
    }

    /// Adds a picture that was `received` this many seconds after the start.
    pub fn add_at(&mut self, trace: &Trace, received: f64) -> io::Result<()> {
        let width = self.setup.width;
        let slow = self.setup.time_ms >= SLOW_MS;
        let mut next = Last {
            trace: trace.clone(),
            received,
            unsaved: Some(width - 1),
            drawing: false,
            over: false,
        };
        // How the Scope draws only shows in the difference with the next picture.
        let mut wait = slow;
        if let Some(mut last) = self.last.take() {
            if last.trace.same_picture(trace) {
                self.last = Some(last);
                return Ok(());
            }
            let drawn = trace.drawn_since(&last.trace, width).filter(|_| slow);
            if let Some(column) = drawn {
                // Columns that look the same do not show, so the time has to say whether it has
                // passed the right side since.
                let passed = (received - last.received) / self.setup.seconds_per_column();
                let started_over = last.unsaved.is_some_and(|before| {
                    if last.drawing {
                        before as f64 + passed > (column + width / 2) as f64
                    } else {
                        // Where it was at the first picture is not known.
                        passed > width as f64
                    }
                });
                if started_over {
                    if !last.over {
                        // The last columns can have come in during this read, after their turn.
                        last.over = true;
                        self.last = Some(last);
                        return Ok(());
                    }
                    // The rest of the full picture is still there at the right.
                    let mut full = trace.clone();
                    full.copy_until(column, &last.trace);
                    full.torn = false;
                    self.write(&full, received, width - 1)?;
                }
                (next.unsaved, next.drawing) = (Some(column), true);
            } else {
                self.write_last(&last)?;
                wait = last.drawing;
            }
        }
        if !wait && !next.drawing {
            self.write_last(&next)?;
            next.unsaved = None;
        }
        self.last = Some(next);
        Ok(())
    }

    fn write_last(&mut self, last: &Last) -> io::Result<()> {
        last.unsaved.map_or(Ok(()), |column| self.write(&last.trace, last.received, column))
    }

    fn write(&mut self, trace: &Trace, received: f64, last_column: usize) -> io::Result<()> {
        let picture = self.done.pictures;
        write_rows(&mut self.out, picture, received, trace, &self.setup, last_column + 1)?;
        // At once, so that a crash costs no more than one picture.
        self.out.flush()?;
        self.done.pictures += 1;
        self.done.torn += trace.torn as usize;
        self.done.clipped += clipped(trace, &self.setup) as usize;
        Ok(())
    }

    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    /// Also saves the picture that was still being drawn.
    pub fn finish(mut self) -> io::Result<Recorded> {
        if let Some(mut last) = self.last.take() {
            last.trace.torn &= !last.drawing;
            self.write_last(&last)?;
        }
        Ok(self.done)
    }
}

/// Whether a signal is larger than the Range setting allows.
pub fn clipped(trace: &Trace, setup: &Setup) -> bool {
    (0..CHANNELS).any(|channel| trace.clipped(channel, setup))
}

/// Records what `read` gives until `length` has passed or `stop` says so.
pub fn record(
    path: &Path,
    mut read: impl FnMut() -> io::Result<Trace>,
    setup: &Setup,
    length: Duration,
    overwrite: bool,
    mut stop: impl FnMut(Recorded) -> bool,
) -> io::Result<Recorded> {
    // Before the file, so that a silent Scope does not leave an empty one.
    let first = read()?;
    let mut recorder = Recorder::create(path, setup.fitted(&first), overwrite)?;
    recorder.add(&first)?;
    while recorder.elapsed() < length && !stop(recorder.done) {
        match read() {
            Ok(trace) => recorder.add(&trace)?,
            Err(e) => {
                let done = recorder.finish()?;
                let saved = format!("{e} The first {} pictures are saved.", done.pictures);
                return Err(io::Error::new(e.kind(), saved));
            }
        }
    }
    recorder.finish()
}

fn write_header(out: &mut impl Write) -> io::Result<()> {
    write!(out, "picture,received_s,time_s")?;
    for ch in 1..=CHANNELS {
        write!(out, ",ch{ch}_min_v,ch{ch}_max_v")?;
    }
    writeln!(out, ",torn")
}

/// One row per column. `time_s` counts from the first column of the picture, and `torn` is 1 if
/// the picture changed while it was read.
fn write_rows(
    out: &mut impl Write,
    picture: usize,
    received: f64,
    trace: &Trace,
    setup: &Setup,
    columns: usize,
) -> io::Result<()> {
    let channels: [Vec<_>; CHANNELS] = std::array::from_fn(|ch| trace.volts(ch, setup).collect());
    for i in 0..columns {
        write!(out, "{picture},{received:.4},{:.7}", i as f64 * setup.seconds_per_column())?;
        for channel in &channels {
            let (low, high) = channel[i];
            write!(out, ",{low:.4},{high:.4}")?;
        }
        writeln!(out, ",{}", trace.torn as u8)?;
    }
    Ok(())
}

/// Three channels of 32 bit floats: volts / 10, so that 10 V is full scale.
fn write_wav(out: &mut impl Write, trace: &Trace, setup: &Setup) -> io::Result<()> {
    const FRAME: u16 = 4 * CHANNELS as u16;
    let rate = (1.0 / setup.seconds_per_column()).round() as u32;
    let size = setup.width as u32 * FRAME as u32;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + size).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&3u16.to_le_bytes())?;
    out.write_all(&(CHANNELS as u16).to_le_bytes())?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(&(rate * FRAME as u32).to_le_bytes())?;
    out.write_all(&FRAME.to_le_bytes())?;
    out.write_all(&32u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&size.to_le_bytes())?;
    let channels: [Vec<_>; CHANNELS] = std::array::from_fn(|ch| trace.volts(ch, setup).collect());
    for i in 0..setup.width {
        for channel in &channels {
            let (low, high) = channel[i];
            out.write_all(&((low + high) / 20.0).to_le_bytes())?;
        }
    }
    Ok(())
}
