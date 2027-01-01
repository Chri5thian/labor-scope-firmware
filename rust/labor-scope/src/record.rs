//! Writes pictures and recordings to files.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, Instant},
};

use scope_protocol::Frame;

use crate::{
    link::{Batch, Source},
    trace::{CHANNELS, SAMPLE_RATE, Setup, Trace, WIDTHS},
};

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

/// Before there is a file, as this would stop halfway.
fn check(setup: &Setup) -> io::Result<()> {
    let right = WIDTHS.contains(&setup.width) && setup.time_ms > 0;
    let why = "The width is 128, 256 or 512 columns, and the time at least 1 ms.";
    right.then_some(()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, why))
}

/// Saves one picture: WAV when the name ends in .wav, otherwise CSV.
pub fn save(path: &Path, trace: &Trace, setup: &Setup, overwrite: bool) -> io::Result<()> {
    check(setup)?;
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
                "The original firmware sends separate pictures, with gaps between them, so a \
                 recording cannot be a WAV file. Use .csv, or save one picture as .wav.",
            ));
        }
        check(&setup)?;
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

/// What is in a recording without gaps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taped {
    pub samples: u64,
    /// Samples that are missing because the computer was too slow. They still count in the time.
    pub lost: u64,
    /// Places where the Scope itself missed samples, as it does when it saves a file. It does not
    /// know how many, so the time after it is too early.
    pub gaps: usize,
}

impl Taped {
    pub fn seconds(&self) -> f64 {
        self.samples as f64 / SAMPLE_RATE
    }
}

/// Saves every sample: WAV when the name ends in .wav, otherwise CSV.
pub struct Tape {
    out: BufWriter<File>,
    wav: bool,
    /// The value before: it fills the place of missing samples.
    pub last: Frame,
    flushed: u64,
    pub done: Taped,
}

impl Tape {
    pub fn create(path: &Path, overwrite: bool) -> io::Result<Self> {
        let mut out = create(path, overwrite)?;
        let wav = is_wav(path);
        if wav {
            write_wav_header(&mut out, SAMPLE_RATE, 0)?;
        } else {
            writeln!(out, "time_s,ch1_v,ch2_v,ch3_v")?;
        }
        Ok(Self { out, wav, last: [0; CHANNELS], flushed: 0, done: Taped::default() })
    }

    /// Adds samples. In a WAV file the value before missing samples fills their place.
    pub fn add(&mut self, batch: &Batch) -> io::Result<()> {
        let more = batch.lost + batch.frames.len() as u64;
        if self.wav && self.done.samples + more > WAV_FRAMES {
            return Err(io::Error::other("A WAV file cannot be longer than 2 hours."));
        }
        if self.wav {
            for _ in 0..batch.lost {
                write_wav_frame(&mut self.out, self.last)?;
            }
        }
        self.done.samples += batch.lost;
        self.done.lost += batch.lost;
        self.done.gaps += batch.gap as usize;
        for &frame in &batch.frames {
            if self.wav {
                write_wav_frame(&mut self.out, frame)?;
            } else {
                let [a, b, c] = frame.map(|mv| mv as f32 / 1000.0);
                let time = self.done.seconds();
                writeln!(self.out, "{time:.7},{a:.3},{b:.3},{c:.3}")?;
            }
            self.done.samples += 1;
            self.last = frame;
        }
        // Every second, so that a crash costs no more than that.
        if self.done.samples - self.flushed > SAMPLE_RATE as u64 {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushed = self.done.samples;
        if self.wav {
            self.out.seek(SeekFrom::Start(0))?;
            write_wav_header(&mut self.out, SAMPLE_RATE, self.done.samples as u32)?;
            self.out.seek(SeekFrom::End(0))?;
        }
        self.out.flush()
    }

    /// Keeps what is in the file, also if the disk is full.
    pub fn finish(mut self) -> io::Result<Taped> {
        let Err(why) = self.flush() else { return Ok(self.done) };
        if self.wav {
            self.done.samples = repair_wav(&mut self.out.into_parts().0)?;
        }
        Err(io::Error::new(why.kind(), format!("{why} {}", saved(self.done))))
    }

    /// The same after an error. What was recorded counts, also if the Scope is gone by now.
    pub fn end(self, result: io::Result<()>) -> io::Result<Taped> {
        let done = self.finish()?;
        result.map(|()| done).map_err(|e| io::Error::new(e.kind(), format!("{e} {}", saved(done))))
    }
}

fn saved(done: Taped) -> String {
    format!("The first {:.1} seconds are saved.", done.seconds())
}

/// Writes the sizes again, for as many whole samples as there are. Gives their number.
fn repair_wav(file: &mut File) -> io::Result<u64> {
    let frames = file.metadata()?.len().saturating_sub(WAV_HEADER as u64) / FRAME as u64;
    file.set_len(WAV_HEADER as u64 + frames * FRAME as u64)?;
    file.seek(SeekFrom::Start(0))?;
    write_wav_header(file, SAMPLE_RATE, frames as u32)?;
    Ok(frames)
}

fn write_wav_frame(out: &mut impl Write, frame: Frame) -> io::Result<()> {
    frame.iter().try_for_each(|&mv| out.write_all(&(mv as f32 / 10_000.0).to_le_bytes()))
}

/// Records every sample, until there are so many seconds of them or `stop` says so.
pub fn tape(
    path: &Path,
    source: &mut Source,
    length: Duration,
    overwrite: bool,
    mut stop: impl FnMut(Taped) -> bool,
) -> io::Result<Taped> {
    let samples = (length.as_secs_f64() * SAMPLE_RATE).round() as u64;
    if is_wav(path) && length != Duration::MAX && samples > WAV_FRAMES {
        let why = "A WAV file cannot be longer than 2 hours. Use .csv, or a shorter time.";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    // Before the file, so that a silent Scope does not leave an empty one.
    source.start_recording()?;
    if stop(Taped::default()) {
        source.stop_recording().ok();
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Stopped before the recording."));
    }
    let mut tape = Tape::create(path, overwrite).inspect_err(|_| {
        source.stop_recording().ok();
    })?;
    let mut work = || {
        while tape.done.samples < samples && !stop(tape.done) {
            let mut batch = source.samples()?;
            let room = samples - tape.done.samples;
            batch.lost = batch.lost.min(room);
            batch.frames.truncate((room - batch.lost) as usize);
            tape.add(&batch)?;
        }
        Ok(())
    };
    let result: io::Result<()> = work();
    source.stop_recording().ok();
    tape.end(result)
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

/// Bytes of one sample of all channels in a WAV file.
const FRAME: u16 = 4 * CHANNELS as u16;
const WAV_HEADER: u32 = 44;
/// The sizes in a WAV file have 32 bits. This is 2 hours.
const WAV_FRAMES: u64 = ((u32::MAX - WAV_HEADER) / FRAME as u32) as u64;

/// Three channels of 32 bit floats: volts / 10, so that 10 V is full scale.
fn write_wav_header(out: &mut impl Write, rate: f64, frames: u32) -> io::Result<()> {
    let rate = rate.round() as u32;
    let size = frames * FRAME as u32;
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
    out.write_all(&size.to_le_bytes())
}

fn write_wav(out: &mut impl Write, trace: &Trace, setup: &Setup) -> io::Result<()> {
    write_wav_header(out, 1.0 / setup.seconds_per_column(), setup.width as u32)?;
    let channels: [Vec<_>; CHANNELS] = std::array::from_fn(|ch| trace.volts(ch, setup).collect());
    for i in 0..setup.width {
        for channel in &channels {
            let (low, high) = channel[i];
            out.write_all(&((low + high) / 20.0).to_le_bytes())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_what_is_saved() {
        let path = std::env::temp_dir().join(format!("labor-scope-end-{}.wav", std::process::id()));
        let mut tape = Tape::create(&path, true).unwrap();
        tape.add(&Batch { frames: vec![[1000, 0, 0]; 48_048], lost: 0, gap: false }).unwrap();
        let why = tape.end(Err(io::Error::other("Unplugged."))).unwrap_err();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(why.to_string(), "Unplugged. The first 1.0 seconds are saved.");
        assert_eq!(bytes[40..44], (48_048 * 12_u32).to_le_bytes());
    }

    /// As after a full disk: old sizes, and half a sample at the end.
    #[test]
    fn a_broken_wav_file_is_repaired() {
        let name = format!("labor-scope-repair-{}.wav", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut tape = Tape::create(&path, true).unwrap();
        tape.add(&Batch { frames: vec![[1000, 0, 0]; 10], lost: 0, gap: false }).unwrap();
        tape.out.write_all(&[0; 7]).unwrap();
        let mut file = tape.out.into_inner().unwrap();
        assert_eq!(repair_wav(&mut file).unwrap(), 10);
        drop(file);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((bytes.len(), &bytes[40..44]), (44 + 120, &120_u32.to_le_bytes()[..]));
        assert_eq!(bytes[44..48], 0.1_f32.to_le_bytes());
    }
}
