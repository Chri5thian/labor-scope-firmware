//! The `labor_scope` library for Python. Everything that waits for the Scope or a file does so
//! without the lock of Python, so that other threads can go on.

use std::{
    io,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use labor_scope::{
    cli,
    link::{self, Batch, Source},
    record::{Tape, Taped},
    settings::{self, Settings},
    timeline::{Gap, Timeline},
    trace::{CHANNELS, Input, Measured, SAMPLE_RATE, Setup, Trace},
};
use numpy::{PyArray1, PyArray2, PyArrayMethods};
use pyo3::{
    exceptions::{PyConnectionError, PyKeyboardInterrupt, PyOSError, PyValueError},
    prelude::*,
    types::{IntoPyDict, PyDict, PyString},
};

/// Reads, records and changes the settings of a Labor Scope over USB.
#[pymodule(name = "labor_scope")]
mod module {
    #[pymodule_export]
    use super::{Measurement, Picture, Recorded, Scope, Stream, Take, find};
}

/// The serial ports of all connected Scopes.
#[pyfunction]
fn find(py: Python<'_>) -> PyResult<Vec<String>> {
    Ok(py.detach(link::find)?)
}

fn wrong(why: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(why.to_string())
}

/// An error while talking to the Scope.
fn broken(e: io::Error) -> PyErr {
    use io::ErrorKind::{AlreadyExists, NotFound, Unsupported};
    if matches!(e.kind(), Unsupported | AlreadyExists | NotFound) {
        PyOSError::new_err(e)
    } else if e.kind() == io::ErrorKind::InvalidInput {
        wrong(e)
    } else if e.get_ref().is_some() {
        PyConnectionError::new_err(e)
    } else {
        // Only what the system says, such as "Access is denied" after the cable came loose.
        PyConnectionError::new_err(format!("The connection to the Scope is lost. ({e})"))
    }
}

/// A panic in another thread leaves nothing half done here that matters.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A connected Labor Scope: the only one, or the one on `port`. With `demo=True` it makes up
/// signals instead. Threads can share it, also during a recording.
#[pyclass(frozen, module = "labor_scope")]
struct Scope {
    /// None once it is closed. Never take this lock while holding the one of Python.
    source: Mutex<Option<Source>>,
    /// Whether there is a [`Recording`].
    recording: Mutex<bool>,
}

impl Scope {
    fn with<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut Source) -> io::Result<T> + Send,
    ) -> PyResult<T> {
        let done = py.detach(|| lock(&self.source).as_mut().map(work));
        done.ok_or_else(|| wrong("This Scope is closed."))?.map_err(broken)
    }

    /// Gives `add` the next samples, as many as `wanted`, or until an error or Ctrl+C.
    fn fetch(
        &self,
        py: Python<'_>,
        mut wanted: u64,
        mut add: impl FnMut(&Batch) -> io::Result<()> + Send,
    ) -> PyResult<()> {
        while wanted > 0 {
            let Some(mut batch) = self.next(py, || true)? else { break };
            batch.lost = batch.lost.min(wanted);
            batch.frames.truncate((wanted - batch.lost) as usize);
            wanted -= batch.lost + batch.frames.len() as u64;
            py.detach(|| add(&batch))?;
        }
        Ok(())
    }

    /// The next samples of the recording, as long as it `goes_on`. There is at least one.
    fn next(&self, py: Python<'_>, goes_on: impl Fn() -> bool) -> PyResult<Option<Batch>> {
        let (mut lost, mut gap) = (0, false);
        loop {
            if !goes_on() {
                return Ok(None);
            }
            py.check_signals()?;
            // Gives other threads a turn with the Scope.
            py.detach(|| std::thread::sleep(Duration::from_millis(1)));
            let batch = self.with(py, Source::samples)?;
            // The Scope can say that samples are missing before it has the next ones.
            lost += batch.lost;
            gap |= batch.gap;
            if !batch.frames.is_empty() {
                return Ok(Some(Batch { lost, gap, ..batch }));
            }
        }
    }
}

#[pymethods]
impl Scope {
    #[new]
    #[pyo3(signature = (port=None, *, demo=false))]
    fn open(py: Python<'_>, port: Option<String>, demo: bool) -> PyResult<Self> {
        if demo && port.is_some() {
            return Err(wrong("Give a port or demo=True, not both."));
        }
        let open = || if demo { Ok(Source::demo()) } else { Source::open(port.as_deref()) };
        let source = py.detach(open).map_err(PyConnectionError::new_err)?;
        Ok(Self { source: Mutex::new(Some(source)), recording: Mutex::new(false) })
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (*_error))]
    fn __exit__(&self, py: Python<'_>, _error: &Bound<'_, PyAny>) {
        self.close(py);
    }

    /// Ends the connection, so that another program can use the Scope.
    fn close(&self, py: Python<'_>) {
        py.detach(|| {
            if let Some(mut source) = lock(&self.source).take()
                && std::mem::take(&mut *lock(&self.recording))
            {
                source.stop_recording().ok();
            }
        });
    }

    /// All settings as they are now, by name, with values as `set` takes them. None with the
    /// original firmware, which does not send them.
    #[getter]
    fn settings<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDict>>> {
        self.with(py, Source::settings)?.map(|settings| dict(py, &settings)).transpose()
    }

    /// Changes settings, such as `set(time=5, range2="500mV", offset=-1.2)`, and gives all as they
    /// became. Without the number of a channel, range, offset and coupling are for all three. Write
    /// a name such as lissajous-time with an underscore: `set(lissajous_time=500)`.
    #[pyo3(signature = (**changes))]
    fn set<'py>(
        &self,
        py: Python<'py>,
        changes: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let mut parsed = Vec::new();
        for (name, value) in changes.into_iter().flatten() {
            let name = name.to_string().replace('_', "-");
            parsed.extend(settings::parse(&format!("{name}={value}")).map_err(wrong)?);
        }
        dict(py, &self.with(py, |source| source.change(&parsed))?)
    }

    /// Takes the settings of the measuring screens from a state, 1 to 8, and gives all as they
    /// became.
    fn load_state<'py>(&self, py: Python<'py>, number: u8) -> PyResult<Bound<'py, PyDict>> {
        dict(py, &self.with(py, |source| cli::load_state(source, number))?)
    }

    /// Saves the settings of the measuring screens in a state, 1 to 8. It replaces a filled one only
    /// with `overwrite=True`.
    #[pyo3(signature = (number, *, overwrite=false))]
    fn save_state(&self, py: Python<'_>, number: u8, overwrite: bool) -> PyResult<()> {
        self.with(py, |source| cli::save_state(source, number, overwrite)).map(drop)
    }

    /// The picture on the scope screen.
    ///
    /// The original firmware does not send its settings, so give them here: `range` and `offset`
    /// (one, or one per channel), `time` in milliseconds and `width` in columns. Without them it
    /// counts as set to 5V, 0, 1 and 512. Version 2 knows better, and does not look at them.
    #[pyo3(signature = (*, range=None, offset=None, time=None, width=None))]
    fn read(
        &self,
        py: Python<'_>,
        range: Option<&Bound<'_, PyAny>>,
        offset: Option<&Bound<'_, PyAny>>,
        time: Option<i64>,
        width: Option<i64>,
    ) -> PyResult<Picture> {
        let mut setup = Setup::default();
        let range = range.map(|v| per_channel("range", v, cli::range)).transpose()?;
        let offset = offset.map(|v| per_channel("offset", v, cli::offset)).transpose()?;
        for (ch, Input { range: r, offset: o }) in setup.inputs.iter_mut().enumerate() {
            *r = range.map_or(*r, |all| all[ch]);
            *o = offset.map_or(*o, |all| all[ch]);
        }
        if let Some(time) = time {
            let known = u16::try_from(time).ok().filter(|ms| (1..=2000).contains(ms));
            setup.time_ms = known.ok_or_else(|| wrong("time: the Scope goes from 1 to 2000"))?;
        }
        if let Some(width) = width {
            let columns = cli::width(&width.to_string());
            setup.width = columns.map_err(|e| wrong(format!("width: {e}")))?;
        }
        let trace = self.with(py, Source::read)?;
        Picture::new(py, setup.fitted(&trace), trace)
    }

    /// Records every sample for so many seconds, and keeps them in memory.
    fn record(slf: &Bound<'_, Self>, seconds: f64) -> PyResult<Take> {
        let (py, samples) = (slf.py(), samples(seconds)?);
        let recording = Recording::start(slf)?;
        let mut timeline = Timeline::default();
        slf.get().fetch(py, samples, |batch| {
            timeline.add(batch);
            Ok(())
        })?;
        drop(recording);
        Take::new(py, timeline, 0)
    }

    /// Records every sample to a file, without keeping them in memory: WAV when the name ends in
    /// .wav, otherwise CSV. Ctrl+C always leaves a file that is complete up to there. Without
    /// `seconds` that is how the recording ends, and the program goes on after it.
    #[pyo3(signature = (path, seconds=None, *, overwrite=false))]
    fn record_to(
        slf: &Bound<'_, Self>,
        path: PathBuf,
        seconds: Option<f64>,
        overwrite: bool,
    ) -> PyResult<Recorded> {
        let py = slf.py();
        let wanted = seconds.map_or(Ok(u64::MAX), samples)?;
        let wav = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        if wav && seconds.is_some_and(|s| s > 7200.0) {
            let why = "A WAV file cannot be longer than 2 hours. Use .csv, or a shorter time.";
            return Err(wrong(why));
        }
        // Before the file, so that a silent Scope does not leave an empty one.
        let recording = Recording::start(slf)?;
        let mut tape = py.detach(|| Tape::create(&path, overwrite))?;
        let result = slf.get().fetch(py, wanted, |batch| tape.add(batch));
        drop(recording);
        let done = Recorded::from(py.detach(|| tape.finish())?);
        match result {
            Err(e) if e.is_instance_of::<PyKeyboardInterrupt>(py) && seconds.is_none() => Ok(done),
            Err(e) if e.is_instance_of::<PyOSError>(py) => {
                let saved =
                    format!("{} The first {:.1} seconds are saved.", e.value(py), done.seconds);
                Err(PyErr::from_type(e.get_type(py), saved))
            }
            result => result.map(|()| done),
        }
    }

    /// Records, and gives the samples in blocks as they come. The recording stops when the loop
    /// over it ends. The Scope keeps half a second, so a loop that takes longer misses samples.
    fn stream(slf: &Bound<'_, Self>) -> PyResult<Stream> {
        let recording = Mutex::new(Some(Recording::start(slf)?));
        Ok(Stream { scope: slf.clone().unbind(), recording, given: Mutex::default() })
    }
}

fn dict<'py>(py: Python<'py>, settings: &Settings) -> PyResult<Bound<'py, PyDict>> {
    settings::all(settings).into_py_dict(py)
}

fn samples(seconds: f64) -> PyResult<u64> {
    if !(seconds > 0.0 && seconds.is_finite()) {
        return Err(wrong("seconds: give more than 0"));
    }
    Ok((seconds * SAMPLE_RATE).round().max(1.0) as u64)
}

/// Numbers, or texts as on the command line: one value, or one per channel.
fn per_channel(
    name: &str,
    value: &Bound<'_, PyAny>,
    parse: fn(&str) -> Result<f32, String>,
) -> PyResult<[f32; CHANNELS]> {
    let texts: Vec<String> = if let Ok(text) = value.cast::<PyString>() {
        text.to_str()?.split(',').map(str::to_owned).collect()
    } else if let Ok(values) = value.try_iter() {
        values.map(|v| Ok(v?.to_string())).collect::<PyResult<_>>()?
    } else {
        vec![value.to_string()]
    };
    let parsed: Result<Vec<_>, _> = texts.iter().map(|text| parse(text)).collect();
    let values = parsed.map_err(|e| wrong(format!("{name}: {e}")))?;
    cli::per_channel(&values).map_err(|e| wrong(format!("{name}: {e}")))
}

/// The Scope records as long as this exists.
struct Recording(Py<Scope>);

impl Recording {
    fn start(scope: &Bound<'_, Scope>) -> PyResult<Self> {
        let py = scope.py();
        // Each sample is given once, so two at a time would both miss some.
        if std::mem::replace(&mut *lock(&scope.get().recording), true) {
            return Err(PyOSError::new_err("This Scope is recording already."));
        }
        let recording = Self(scope.clone().unbind());
        scope.get().with(py, Source::start_recording)?;
        Ok(recording)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // Not when Python itself is ending. The end of the program closes the connection too.
        Python::try_attach(|py| {
            let scope = self.0.get();
            // Also if the Scope is gone by now.
            scope.with(py, Source::stop_recording).ok();
            *lock(&scope.recording) = false;
        });
    }
}

/// Blocks of samples as they come. Ends the recording when nothing uses it any more, such as after
/// a loop, or with `close`.
#[pyclass(frozen, module = "labor_scope")]
struct Stream {
    scope: Py<Scope>,
    recording: Mutex<Option<Recording>>,
    /// The number of samples so far, and the last one.
    given: Mutex<(u64, [i16; CHANNELS])>,
}

#[pymethods]
impl Stream {
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Take>> {
        // Another thread can close it meanwhile.
        let goes_on = || lock(&self.recording).is_some();
        let Some(Batch { frames, lost, gap }) = self.scope.get().next(py, goes_on)? else {
            return Ok(None);
        };
        let mut given = lock(&self.given);
        let (first, before) = *given;
        // The block starts with the missing ones, so that the time stays right.
        let mut all = vec![before; lost as usize];
        all.extend(frames);
        *given = (first + all.len() as u64, *all.last().expect("there is at least one"));
        drop(given);
        let mut timeline = Timeline::default();
        timeline.add(&Batch { frames: all, lost: 0, gap: false });
        // Both can be there, as in `Timeline::add`.
        let notes = (lost > 0).then_some(Some(lost)).into_iter().chain(gap.then_some(None));
        timeline.gaps.extend(notes.map(|missing| Gap { at: lost as usize, lost: missing }));
        Take::new(py, timeline, first).map(Some)
    }

    /// Ends the recording now.
    fn close(&self) {
        // Not in one line: that would keep the lock while it waits for the Scope.
        let recording = lock(&self.recording).take();
        drop(recording);
    }
}

/// The picture of the scope screen: the lowest and highest volts per column.
#[pyclass(frozen, module = "labor_scope")]
struct Picture {
    trace: Trace,
    setup: Setup,
    /// Lowest volts, as an array of (3, columns).
    #[pyo3(get)]
    low: Py<PyArray2<f32>>,
    /// Highest volts, as an array of (3, columns).
    #[pyo3(get)]
    high: Py<PyArray2<f32>>,
    /// Seconds from the first column.
    #[pyo3(get)]
    time: Py<PyArray1<f64>>,
}

impl Picture {
    fn new(py: Python<'_>, setup: Setup, trace: Trace) -> PyResult<Self> {
        let volts = (0..CHANNELS).flat_map(|ch| trace.volts(ch, &setup));
        let (low, high) = volts.unzip();
        let seconds = (0..setup.width).map(|i| i as f64 * setup.seconds_per_column()).collect();
        Ok(Self {
            low: rows(py, low)?,
            high: rows(py, high)?,
            time: PyArray1::from_vec(py, seconds).unbind(),
            trace,
            setup,
        })
    }
}

#[pymethods]
impl Picture {
    /// Whether the picture changed while it was read, so that it can be of two moments. Only the
    /// original firmware does that.
    #[getter]
    fn torn(&self) -> bool {
        self.trace.torn
    }

    /// The measurements of each channel.
    fn measure(&self) -> [Measurement; CHANNELS] {
        std::array::from_fn(|ch| Measured::new(&self.trace, ch, &self.setup).into())
    }
}

/// One row per channel.
fn rows(py: Python<'_>, values: Vec<f32>) -> PyResult<Py<PyArray2<f32>>> {
    let columns = values.len() / CHANNELS;
    Ok(PyArray1::from_vec(py, values).reshape([CHANNELS, columns])?.unbind())
}

/// Every sample of a recording.
#[pyclass(frozen, module = "labor_scope")]
struct Take {
    timeline: Timeline,
    /// Volts, as an array of (3, samples).
    #[pyo3(get)]
    volts: Py<PyArray2<f32>>,
    /// Seconds from the start of the recording.
    #[pyo3(get)]
    time: Py<PyArray1<f64>>,
}

impl Take {
    fn new(py: Python<'_>, timeline: Timeline, first: u64) -> PyResult<Self> {
        let (volts, time) = py.detach(|| {
            let frames = timeline.frames();
            let mut volts = Vec::with_capacity(frames.len() * CHANNELS);
            for ch in 0..CHANNELS {
                volts.extend(frames.iter().map(|frame| frame[ch] as f32 / 1000.0));
            }
            let time = (0..frames.len()).map(|i| (first + i as u64) as f64 / SAMPLE_RATE);
            (volts, time.collect())
        });
        Ok(Self { volts: rows(py, volts)?, time: PyArray1::from_vec(py, time).unbind(), timeline })
    }
}

#[pymethods]
impl Take {
    /// Samples per second.
    #[getter]
    fn rate(&self) -> f64 {
        SAMPLE_RATE
    }

    /// Where samples are missing: the first sample after it, and how many there are missing. Those
    /// have the value before them. None if the Scope does not know how many, and then the time
    /// after it is a little too early.
    #[getter]
    fn gaps(&self) -> Vec<(usize, Option<u64>)> {
        self.timeline.gaps.iter().map(|gap| (gap.at, gap.lost)).collect()
    }

    /// The measurements of each channel. Above 20 seconds only the lowest and highest volts.
    fn measure(&self, py: Python<'_>) -> [Measurement; CHANNELS] {
        let all = 0..self.timeline.len();
        let channel = |ch| self.timeline.measure(ch, all.clone()).expect("there is a sample");
        py.detach(|| std::array::from_fn(channel)).map(Measurement::from)
    }

    /// Saves every sample: WAV when the name ends in .wav, otherwise CSV.
    #[pyo3(signature = (path, *, overwrite=false))]
    fn save(&self, py: Python<'_>, path: PathBuf, overwrite: bool) -> PyResult<()> {
        py.detach(|| {
            let mut tape = Tape::create(&path, overwrite)?;
            let (frames, gaps) = (self.timeline.frames(), &self.timeline.gaps);
            // For a block that starts with missing samples.
            tape.last = frames.first().copied().unwrap_or_default();
            // As they came in, without what fills the gaps: a CSV file leaves those out.
            let (mut from, mut lost, mut gap) = (0, 0, false);
            for next in gaps.iter().map(Some).chain([None]) {
                let filled = next.and_then(|gap| gap.lost).unwrap_or(0);
                let until = next.map_or(frames.len(), |gap| gap.at - filled as usize);
                tape.add(&Batch { frames: frames[from..until].to_vec(), lost, gap })?;
                (from, lost, gap) = (until + filled as usize, filled, filled == 0);
            }
            tape.finish().map(|_| ())
        })?;
        Ok(())
    }
}

/// What `record_to` saved.
#[pyclass(frozen, get_all, module = "labor_scope")]
struct Recorded {
    seconds: f64,
    /// Samples that are missing because the computer was too slow. They still count in the time.
    lost: u64,
    /// Places where the Scope itself missed samples. It does not know how many, so the time after
    /// it is a little too early.
    gaps: usize,
}

impl From<Taped> for Recorded {
    fn from(taped: Taped) -> Self {
        Self { seconds: taped.seconds(), lost: taped.lost, gaps: taped.gaps }
    }
}

#[pymethods]
impl Recorded {
    fn __repr__(&self) -> String {
        let Self { seconds, lost, gaps } = self;
        format!("Recorded(seconds={seconds:.1}, lost={lost}, gaps={gaps})")
    }
}

/// Measurements of one channel, in volts and hertz. None if there is no certain value.
#[pyclass(frozen, get_all, module = "labor_scope")]
struct Measurement {
    min: f32,
    max: f32,
    peak_to_peak: f32,
    mean: Option<f32>,
    rms: Option<f32>,
    frequency: Option<f64>,
    /// The signal is larger than the Range setting allows, so the real minimum or maximum is
    /// further out.
    clipped: bool,
}

impl From<Measured> for Measurement {
    fn from(measured: Measured) -> Self {
        let Measured { min, max, peak_to_peak, mean, rms, frequency, clipped } = measured;
        Self { min, max, peak_to_peak, mean, rms, frequency, clipped }
    }
}

#[pymethods]
impl Measurement {
    fn __repr__(&self) -> String {
        let Self { min, max, peak_to_peak, clipped, .. } = self;
        let text = |value: Option<f64>| value.map_or("None".into(), |v| format!("{v:.3}"));
        let (mean, rms) = (text(self.mean.map(f64::from)), text(self.rms.map(f64::from)));
        let (frequency, clipped) = (text(self.frequency), if *clipped { "True" } else { "False" });
        format!(
            "Measurement(min={min:.3}, max={max:.3}, peak_to_peak={peak_to_peak:.3}, mean={mean}, \
             rms={rms}, frequency={frequency}, clipped={clipped})"
        )
    }
}
