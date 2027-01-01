//! The program for the computer with the program of the Scope, as if they were connected.

use std::{
    cell::RefCell,
    collections::VecDeque,
    f32::consts::TAU,
    io::{self, Read, Write},
    rc::Rc,
};

use labor_scope::{
    link::Link,
    settings::{Setting, parse},
    timeline::Timeline,
    trace::{Measured, Setup},
};
use scope_core::app::{App, Files};

struct NoFiles;

impl Files for NoFiles {
    fn read(&mut self, _: &str, _: &mut [u8]) -> bool {
        false
    }
    fn write(&mut self, _: &str, _: &[u8]) -> bool {
        false
    }
    fn remove(&mut self, _: &str) {}
    fn format(&mut self) {}
    fn restart(&mut self) {}
}

/// The Scope samples all the time, also between two requests.
struct Scope {
    app: Box<App>,
    out: VecDeque<u8>,
    signal: fn(u32) -> [f32; 3],
    now: u32,
    /// Samples per request.
    speed: u32,
    /// Requests so far, and after how many the cable goes.
    sent: usize,
    last: usize,
    /// The answer to this request comes too late.
    late: Option<usize>,
    /// How often the computer waited for nothing.
    waits: usize,
}

impl Scope {
    fn new(signal: fn(u32) -> [f32; 3]) -> Self {
        let mut app = Box::new(App::new());
        app.stream.use_memory(vec![[0; 3]; 32_768].leak());
        app.start(&mut NoFiles, 4, 0);
        // Past the welcome, and then the first screen of the menu.
        for time in [11, 2600, 2611] {
            app.frame(&mut NoFiles, time);
        }
        app.event(Some(scope_core::menu::Event::Click), &mut NoFiles, 2612);
        app.frame(&mut NoFiles, 2630);
        assert_eq!(app.overlay.current(), scope_core::menu::Screen::Scope);
        let mut scope = Self {
            app,
            out: VecDeque::new(),
            signal,
            now: 0,
            speed: 35,
            sent: 0,
            last: usize::MAX,
            late: None,
            waits: 0,
        };
        scope.run(60_000);
        scope
    }

    fn run(&mut self, samples: u32) {
        for _ in 0..samples {
            // The ADC's value for so many volts, before any calibration.
            let adc = |volts: f32| (2048.0 - volts * 1000.0 / 4.8828125).round() as u16;
            self.app.sample((self.signal)(self.now).map(adc));
            self.app.update();
            self.now += 1;
        }
    }
}

/// The cable: the Scope itself stays within reach.
#[derive(Clone)]
struct Usb(Rc<RefCell<Scope>>);

impl Usb {
    fn new(signal: fn(u32) -> [f32; 3]) -> Self {
        Self(Rc::new(RefCell::new(Scope::new(signal))))
    }
    fn link(&self) -> Link<Self> {
        Link::new(self.clone())
    }
}

impl Write for Usb {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut scope = self.0.borrow_mut();
        if scope.sent >= scope.last {
            return Err(io::Error::other("Unplugged."));
        }
        let time = 2700 + scope.now / 48;
        scope.app.usb_request(bytes.try_into().unwrap(), &mut NoFiles, time);
        let part = scope.app.usb_part();
        scope.out.extend(part.into_iter().flatten());
        let samples = scope.speed;
        scope.run(samples);
        scope.sent += 1;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Usb {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let mut scope = self.0.borrow_mut();
        if scope.late == Some(scope.sent) {
            scope.late = None;
            return Err(io::ErrorKind::TimedOut.into());
        }
        let out = &mut scope.out;
        let count = to.len().min(64).min(out.len());
        out.drain(..count).zip(to).for_each(|(from, to)| *to = from);
        if count == 0 {
            scope.waits += 1;
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(count)
    }
}

fn sines(i: u32) -> [f32; 3] {
    let t = i as f32 / 48_048.0;
    [3.0 * (t * 440.0 * TAU).sin(), 1.5, 0.3 * (t * 1000.0 * TAU).sin()]
}

#[test]
fn volts_are_right_with_all_settings() {
    let scope = Usb::new(sines);
    let mut link = scope.link();
    for changes in [
        &[][..],
        &["time=2"],
        &["range3=100mV", "offset3=0.5", "range2=4V"],
        &["width=256", "range1=4V", "offset1=-1", "time=1"],
        &["width=128", "range=5V", "offset=0"],
    ] {
        for change in changes {
            link.change(&parse(change).unwrap()).unwrap();
        }
        // New pictures until all of it has the new settings.
        let trace = (0..700).map(|_| link.read().unwrap()).last().unwrap();
        let now = Setup::from(&link.settings().unwrap().unwrap());
        assert_eq!(trace.setup, Some(now), "{changes:?}");
        assert!(!trace.torn);
        // The user said something else, which does not count.
        let wrong = Setup { time_ms: 77, width: 5, ..Setup::default() };
        let setup = wrong.fitted(&trace);
        let [a, b, c] = [0, 1, 2].map(|ch| Measured::new(&trace, ch, &setup));
        assert!((a.peak_to_peak - 6.0).abs() < 0.05, "{changes:?} {a:?}");
        assert!((b.min - 1.5).abs() < 0.01 && (b.max - 1.5).abs() < 0.01, "{changes:?} {b:?}");
        assert!((c.max - 0.3).abs() < 0.01, "{changes:?} {c:?}");
        if now.time_ms == 1 && now.width > 128 {
            assert!((a.frequency.unwrap() - 440.0).abs() < 2.0, "{changes:?} {a:?}");
        }
    }
}

/// Each picture is whole, though the Scope makes new ones while it sends.
#[test]
fn pictures_are_never_mixed() {
    // Another level every 20 ms, with all channels alike.
    let scope = Usb::new(|i| [((i / 960) % 8) as f32 - 3.5; 3]);
    scope.0.borrow_mut().speed = 100;
    let mut link = scope.link();
    link.change(&parse("width=128").unwrap()).unwrap();
    link.change(&parse("mode=auto").unwrap()).unwrap();
    let mut different = 0;
    let mut last = None;
    for _ in 0..500 {
        let trace = link.read().unwrap();
        let setup = trace.setup.unwrap();
        let [a, b, c] = [0, 1, 2].map(|ch| trace.volts(ch, &setup).collect::<Vec<_>>());
        assert!(a == b && b == c);
        different += (last.as_ref() != Some(&trace)) as usize;
        last = Some(trace);
    }
    assert!(different > 50, "{different}");
}

#[test]
fn settings_go_both_ways() {
    use scope_core::menu::Event::{Click, Turn};
    let scope = Usb::new(sines);
    {
        let mut link = scope.link();
        // Stopped at last, though a new mode starts it.
        let changes = ["run=stopped", "source=3", "channel=2", "mode=normal", "position=7"];
        let changes: Vec<_> = changes.iter().flat_map(|c| parse(c).unwrap()).collect();
        let after = link.change(&changes).unwrap();
        for (setting, value) in changes {
            assert_eq!(after.get(setting), value, "{setting:?}");
        }
    }
    // The time by hand.
    for event in [Click, Turn(-20), Turn(2), Click, Turn(3)] {
        scope.0.borrow_mut().app.event(Some(event), &mut NoFiles, 9000);
    }
    let settings = scope.link().settings().unwrap().unwrap();
    assert_eq!(settings.get(Setting::Time), 10);
    assert_eq!(settings.get(Setting::Channel), 1);
}

#[test]
fn records_without_gaps() {
    let scope = Usb::new(sines);
    let mut link = scope.link();
    link.change(&parse("range=100mV").unwrap()).unwrap();
    link.change(&parse("offset=5").unwrap()).unwrap();
    link.start_recording().unwrap();
    let mut timeline = Timeline::default();
    while timeline.len() < 100_000 {
        timeline.add(&link.samples().unwrap());
    }
    link.stop_recording().unwrap();
    assert!(timeline.gaps.is_empty());
    let sine = timeline.measure(0, 0..timeline.len()).unwrap();
    assert!((sine.frequency.unwrap() - 440.0).abs() < 0.05, "{sine:?}");
    // Range and offset do not change a recording.
    assert!((sine.peak_to_peak - 6.0).abs() < 0.02, "{sine:?}");
    // In the whole range: no jump is larger than the sine itself makes.
    let steps = timeline.frames().windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs());
    assert!(steps.max().unwrap() < 185);
}

#[test]
fn a_slow_computer_knows_what_is_missing() {
    let scope = Usb::new(|i| [(i % 2000) as f32 * 0.004_882_812_5 - 4.0; 3]);
    let mut link = scope.link();
    link.start_recording().unwrap();
    let mut timeline = Timeline::default();
    timeline.add(&link.samples().unwrap());
    let before = timeline.len();
    // A second without a request, and then the Scope misses some itself.
    scope.0.borrow_mut().run(48_048);
    while timeline.len() < 60_000 {
        timeline.add(&link.samples().unwrap());
    }
    assert!(before > 0 && timeline.gaps.len() == 1, "{:?}", timeline.gaps);
    let lost = timeline.gaps[0].lost.unwrap() as usize;
    // What comes in while the computer fetches the old ones is missing too.
    assert!((15_000..26_000).contains(&lost), "{lost}");
    {
        // With samples still waiting before and after it.
        let mut scope = scope.0.borrow_mut();
        scope.run(700);
        scope.app.stream.gap();
        scope.now += 500;
        scope.run(700);
    }
    while timeline.len() < 70_000 {
        timeline.add(&link.samples().unwrap());
    }
    assert_eq!(timeline.gaps.len(), 2);
    assert_eq!(timeline.gaps[1].lost, None);
    // All others are at their own time: the sawtooth goes up one step per sample.
    let step = |mv: i16| ((mv as f32 + 4000.0) / 4.8828125).round() as i32;
    let start = step(timeline.frames()[0][0]);
    let filled = timeline.gaps[0].at - lost..timeline.gaps[0].at;
    for (i, frame) in timeline.frames().iter().enumerate().filter(|(i, _)| !filled.contains(i)) {
        // Exactly from the gap on they are later.
        let skipped = if i >= timeline.gaps[1].at { 500 } else { 0 };
        let off = (step(frame[0]) - start - skipped - i as i32).rem_euclid(2000);
        assert!([0, 1, 1999].contains(&off), "sample {i} is {off} away");
    }
}

#[test]
fn a_lost_cable_costs_nothing_that_was_received() {
    let scope = Usb::new(sines);
    let mut link = scope.link();
    link.start_recording().unwrap();
    {
        let mut scope = scope.0.borrow_mut();
        scope.run(5000);
        scope.last = scope.sent + 10;
    }
    assert_eq!(link.samples().unwrap().frames.len(), 10 * 126);
    assert_eq!(link.samples().unwrap_err().to_string(), "Unplugged.");
}

/// The late answer must not be taken for the answer to the next question.
#[test]
fn a_late_answer_harms_nothing_after_it() {
    for stop in [false, true] {
        let scope = Usb::new(sines);
        let mut link = scope.link();
        link.start_recording().unwrap();
        scope.0.borrow_mut().run(1000);
        let third = scope.0.borrow().sent + 3;
        scope.0.borrow_mut().late = Some(third);
        assert!(!link.samples().unwrap().frames.is_empty());
        assert_eq!(scope.0.borrow().late, None);
        if stop {
            link.stop_recording().unwrap();
            link.read().unwrap();
        } else {
            link.change(&parse("time=5").unwrap()).unwrap();
        }
    }
}

#[test]
fn a_program_that_is_gone_leaves_no_recording_on() {
    let usb = Usb::new(sines);
    usb.link().start_recording().unwrap();
    assert!(usb.0.borrow().app.stream.is_on());
    let mut next = usb.link();
    next.settings().unwrap();
    assert!(!usb.0.borrow().app.stream.is_on());

    // An empty state is no fault of the cable, so the next request need not wait.
    let waits = usb.0.borrow().waits;
    assert_eq!(next.load_state(1).unwrap_err().kind(), io::ErrorKind::NotFound);
    next.settings().unwrap();
    assert_eq!(usb.0.borrow().waits, waits);
}

#[test]
fn a_restart_is_no_gap() {
    let scope = Usb::new(sines);
    let mut link = scope.link();
    link.start_recording().unwrap();
    while link.samples().unwrap().frames.is_empty() {}
    let fresh = Scope::new(sines);
    scope.0.borrow_mut().app = fresh.app;
    assert_eq!(link.samples().unwrap_err().to_string(), "The Scope has restarted.");
}

/// The screen and the coupling of the Scope do not change a recording.
#[test]
fn records_volts_as_they_are() {
    let scope = Usb::new(|_| [5.0, -2.0, 0.0]);
    let mut link = scope.link();
    link.change(&parse("coupling=ac").unwrap()).unwrap();
    link.start_recording().unwrap();
    let mut timeline = Timeline::default();
    while timeline.len() < 20_000 {
        timeline.add(&link.samples().unwrap());
    }
    assert_eq!(timeline.extremes(0, 0..timeline.len()), Some((5000, 5000)));
}
