//! Plays the same samples, knob, USB and UART input on the original's whole main() and on
//! [`App`], and compares everything that comes out after each pass of the main loop.

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
};

use scope_core::{
    app::{App, Files},
    canvas::{HEIGHT, WIDTH},
    menu::Event,
};
use scope_protocol::Request;

/// What the program does to the outside, in this order.
#[derive(Debug, PartialEq)]
enum Out {
    Leds(u16, u16),
    Contrast(u8),
    /// The pixels are compared on their own.
    Picture,
    /// How much of the file was read, 0 if there is none.
    Read(String, usize),
    Write(String, Vec<u8>),
    Format,
    Restart,
    Usb(Vec<u8>),
    Serial(Vec<u8>),
}

type FileMap = BTreeMap<String, Vec<u8>>;

struct Disk<'a> {
    files: FileMap,
    /// Files that cannot be opened for writing, and whether erasing fails.
    locked: &'static [&'static str],
    worn: bool,
    log: &'a RefCell<Vec<Out>>,
}

impl Files for Disk<'_> {
    fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool {
        let file = self.files.get(name);
        let n = file.map_or(0, |file| file.len().min(bytes.len()));
        self.log.borrow_mut().push(Out::Read(name.into(), n));
        if let Some(file) = file {
            bytes[..n].copy_from_slice(&file[..n]);
        }
        file.is_some()
    }
    fn write(&mut self, name: &str, bytes: &[u8]) -> bool {
        if self.locked.contains(&name) {
            self.log.borrow_mut().push(Out::Read(name.into(), 0));
            return false;
        }
        self.log.borrow_mut().push(Out::Write(name.into(), bytes.into()));
        let file = self.files.entry(name.into()).or_default();
        // A longer file keeps its end.
        file.resize(file.len().max(bytes.len()), 0);
        file[..bytes.len()].copy_from_slice(bytes);
        true
    }
    fn remove(&mut self, name: &str) {
        if !self.worn {
            self.files.remove(name);
        }
    }
    fn format(&mut self) {
        self.log.borrow_mut().push(Out::Format);
        if !self.worn {
            self.files.clear();
        }
    }
    fn restart(&mut self) {
        self.log.borrow_mut().push(Out::Restart);
    }
}

struct Tape {
    name: String,
    bytes: std::vec::IntoIter<u8>,
    log: Vec<String>,
    picture: [u8; 1024],
    sampling: bool,
}

impl Tape {
    fn open(name: &str) -> Self {
        let path = format!("{}/tests/vectors/{name}.bin", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        Self {
            name: name.into(),
            bytes: file.into_iter(),
            log: Vec::new(),
            picture: [0; _],
            sampling: false,
        }
    }
    fn array<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.bytes.next().expect("recording ended early"))
    }
    fn u8(&mut self) -> u8 {
        self.array::<1>()[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.array())
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.array())
    }
    fn vec(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.u8()).collect()
    }
    fn text(&mut self) -> String {
        let len = self.u8().into();
        String::from_utf8(self.vec(len)).unwrap()
    }
    fn files(&mut self) -> FileMap {
        let file = |t: &mut Self| {
            let (name, len) = (t.text(), t.u16().into());
            (name, t.vec(len))
        };
        (0..self.u8()).map(|_| file(self)).collect()
    }
    /// None is the button going down or up.
    fn event(&mut self) -> Option<Event> {
        match (self.u8(), self.u32() as i32) {
            (3, _) => Some(Event::Click),
            (4, _) => Some(Event::LongPress),
            (5, steps) => Some(Event::Turn(steps)),
            _ => None,
        }
    }
    /// What the original did in a pass. In the state files the bytes that it does not set are 0
    /// here and in the Rust version: 5 to 7, 13, 19, 25 to 27, 49, 55, 61 to 63, 73 to 75, 79,
    /// 93 to 95 and 99.
    fn outs(&mut self) -> Vec<Out> {
        let (mut outs, mut file) = (Vec::new(), String::new());
        let mut while_sampling = false;
        loop {
            outs.push(match self.u8() {
                0 => break,
                1 => Out::Leds(self.u16(), self.u16()),
                2 => Out::Contrast(self.u8()),
                3 => {
                    let kind = self.u8();
                    if kind != 0 {
                        // With 3 the original read outside its captures. The recorder put zeros
                        // there, and so does this version.
                        assert_ne!(kind, 2, "picture left out");
                        self.picture = self.array();
                    }
                    Out::Picture
                }
                4 => {
                    file = self.text();
                    while_sampling |= self.sampling;
                    if let (_, 1) = (self.u8(), self.u8()) {
                        continue;
                    }
                    Out::Read(file.clone(), 0)
                }
                5 => {
                    self.u16();
                    Out::Read(file.clone(), self.u16().into())
                }
                6 => {
                    assert_eq!(self.u32(), 0, "writes only from the start");
                    let len = self.u16().into();
                    Out::Write(file.clone(), self.vec(len))
                }
                // Closed, and back to the start.
                7 | 8 => continue,
                9 => Out::Format,
                10 => {
                    self.u8();
                    Out::Usb(self.vec(768))
                }
                11 => {
                    let len = self.u8().into();
                    Out::Serial(self.vec(len))
                }
                12 => Out::Restart,
                op @ (13 | 14) => {
                    self.sampling = op == 14;
                    continue;
                }
                op => panic!("unknown output {op}"),
            });
        }
        // The rule in the description of `Files`.
        assert!(self.sampling);
        assert_eq!(while_sampling, outs.contains(&Out::Restart), "{}", self.at());
        outs
    }
    fn at(&self) -> String {
        let last = self.log.len().saturating_sub(12);
        format!("{}, pass {}: {}", self.name, self.log.len(), self.log[last..].join(" "))
    }
}

fn picture(rust: &[u8], original: &[u8]) -> String {
    let lit = |p: &[u8], x, y| p[y / 8 * WIDTH + x] >> (y % 8) & 1;
    let mut out = String::from("'#' both, '+' only Rust, '-' only original\n");
    for y in 0..HEIGHT {
        out.extend((0..WIDTH).map(|x| match (lit(rust, x, y), lit(original, x, y)) {
            (0, 0) => '.',
            (1, 1) => '#',
            (1, _) => '+',
            _ => '-',
        }));
        out.push('\n');
    }
    out
}

fn replay(name: &str) {
    let mut t = Tape::open(name);
    let (mut pictures, mut samples) = (0, 0);
    let (mut writes, mut usb_parts, mut replies) = (0, 0, 0);
    while t.u8() == 1 {
        let (board, mountable, start) = (t.u8() as i8, t.u8() == 1, t.u32());
        t.log.push(format!("start on board {board}"));
        t.sampling = false;
        let log = RefCell::new(Vec::new());
        let mut disk = Disk {
            files: t.files(),
            // The recorder let these fail.
            locked: if name == "app_gaps3" { &["state_6", "calib_1", "factory_2"] } else { &[] },
            worn: name == "app_gaps7",
            log: &log,
        };
        if !mountable {
            disk.format();
        }
        let mut app = Box::new(App::new());
        app.settings_view.version = "v1.0";
        app.scope_waits = true;
        app.spectrum.resizes_stopped = true;
        app.calibration_view.accepts_all = true;
        app.lissajous_view.late = 8;
        app.start(&mut disk, board.max(0) as u8, start);
        // Fixed: the original keeps too few old columns when Scope Width grows after the start.
        app.scope.start();
        assert_eq!(log.take(), t.outs(), "{}", t.at());
        assert_eq!((app.overlay.current() as u8, t.u8()), (1, 1));
        t.u8();

        let (mut usb, mut last_frame, mut first) = (VecDeque::new(), 0, true);
        while t.u8() == 1 {
            let time = t.u32();
            for _ in 0..t.u16() {
                let (same, count) = (t.u8() == 1, t.u32());
                let mut raw = [0; 3];
                for i in 0..count {
                    if i == 0 || !same {
                        raw = std::array::from_fn(|_| t.u16());
                    }
                    app.sample(raw);
                }
                samples += count;
            }
            let events: Vec<_> = (0..t.u8()).map(|_| t.event()).collect();
            let len = t.u16().into();
            usb.extend(t.vec(len));
            let usb_empty = t.u32() == 0x2000;
            let len = t.u8().into();
            let serial = t.vec(len);
            t.log.push(format!("[{time} ms, {events:?}, UART {serial:x?}]"));

            // The main loop, as the program for the chip has to do it.
            if usb.len() >= 8 {
                let request = std::array::from_fn(|_| usb.pop_front().unwrap());
                // New: the original does not answer any others.
                let old = [Request::FirstPart, Request::NextPart];
                if Request::from_bytes(&request).is_none_or(|request| old.contains(&request)) {
                    app.usb_request(&request, &mut disk, time);
                }
            }
            if usb_empty && let Some(part) = app.usb_part() {
                log.borrow_mut().push(Out::Usb(part.into()));
            }
            app.update();
            for event in events {
                app.event(event, &mut disk, time);
            }
            if time.wrapping_sub(last_frame) > 10 {
                last_frame = time;
                let out = app.frame(&mut disk, time);
                let mut log = log.borrow_mut();
                log.extend(out.leds.map(|(a, b)| Out::Leds(a.into(), b.into())));
                // Fixed: the original does not send a brightness of 0 at the start.
                log.extend(out.contrast.filter(|&v| v != 0 || !first).map(Out::Contrast));
                first = false;
                log.push(Out::Picture);
            }
            for byte in serial {
                let reply = |bytes: &[u8]| log.borrow_mut().push(Out::Serial(bytes.into()));
                app.serial(byte, &mut disk, reply);
            }

            let mut want = t.outs();
            // Fixed: the original also erases the factory's calibration, and writes it again.
            let at = |wanted| want.iter().position(|out| *out == wanted);
            if let (Some(from), Some(to)) = (at(Out::Format), at(Out::Restart))
                && to > from + 1
            {
                for out in want.drain(from..to) {
                    // Lost, as this one could not be written.
                    if let Out::Read(name, 0) = out {
                        disk.files.remove(&name);
                    }
                }
            }
            assert_eq!(log.take(), want, "{}", t.at());
            assert_eq!(app.overlay.current() as u8, t.u8(), "{}", t.at());
            t.u8();
            for out in &want {
                match out {
                    Out::Picture => {
                        let same = app.canvas.pixels == t.picture;
                        assert!(same, "{}\n{}", t.at(), picture(&app.canvas.pixels, &t.picture));
                        pictures += 1;
                    }
                    Out::Write(..) => writes += 1,
                    Out::Usb(_) => usb_parts += 1,
                    Out::Serial(_) => replies += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(disk.files, t.files(), "{}", t.at());
    }
    assert_eq!(t.bytes.next(), None, "recording not fully used");
    println!(
        "{name}: {} passes and starts, {pictures} pictures, {samples} samples, \
         {writes} files written, {usb_parts} USB parts, {replies} UART replies",
        t.log.len()
    );
}

/// One test per recording, named after it.
macro_rules! recordings {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            replay(stringify!($name));
        }
    )*};
}

recordings! {
    app_start0 app_start1
    app_walk0 app_walk1 app_walk2 app_walk3 app_walk4
    app_storage0 app_storage1 app_storage2 app_storage3
    app_calibration0 app_calibration1 app_calibration2
    app_idle0 app_idle1 app_idle2
    app_usb0 app_usb1 app_usb2
    app_uart0 app_uart1
    // Chosen cases that the ones above miss, and random use.
    app_gaps0 app_gaps1 app_gaps2 app_gaps3 app_gaps5 app_gaps6 app_gaps7
    app_aim0 app_aim1 app_aim2 app_aim3
    app_monkey0 app_monkey1 app_monkey2 app_monkey3 app_monkey4 app_monkey5
    app_monkey6 app_monkey7 app_monkey8 app_monkey9 app_monkey10 app_monkey11
}
