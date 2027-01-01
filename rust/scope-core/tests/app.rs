//! What the recordings of the original cannot show about the whole program: files with
//! any contents, and the two protocols.

use std::collections::BTreeMap;

use scope_core::{
    app::{App, Files, Outputs},
    canvas::Canvas,
    menu::{Event, Screen},
    settings::Settings,
};
use scope_protocol::{Request, Samples, Setting, Settings as UsbSettings};

#[derive(Default)]
struct Disk {
    files: BTreeMap<String, Vec<u8>>,
    writes: usize,
    restarts: usize,
}

impl Files for Disk {
    fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool {
        let Some(file) = self.files.get(name) else { return false };
        let n = file.len().min(bytes.len());
        bytes[..n].copy_from_slice(&file[..n]);
        true
    }
    fn write(&mut self, name: &str, bytes: &[u8]) -> bool {
        self.writes += 1;
        self.files.insert(name.into(), bytes.into());
        true
    }
    fn remove(&mut self, name: &str) {
        self.files.remove(name);
    }
    fn format(&mut self) {
        self.files.clear();
    }
    fn restart(&mut self) {
        self.restarts += 1;
    }
}

struct Device {
    app: Box<App>,
    disk: Disk,
    time: u32,
}

impl Device {
    /// Starts, and waits for the main menu.
    fn new(disk: Disk) -> Self {
        let mut device = Self { app: Box::new(App::new()), disk, time: 0 };
        device.app.start(&mut device.disk, 4, 0);
        device.frame();
        device.time = 2600;
        device.frame();
        device.frame();
        assert_eq!(device.screen(), Screen::Menu);
        device
    }
    fn screen(&self) -> Screen {
        self.app.overlay.current()
    }
    fn frame(&mut self) -> Outputs {
        self.time += 11;
        self.app.update();
        self.app.frame(&mut self.disk, self.time)
    }
    fn events(&mut self, events: &[Event]) {
        for &event in events {
            self.app.event(Some(event), &mut self.disk, self.time);
            self.frame();
        }
    }
    /// From any screen but the state menu, through the main menu.
    fn open(&mut self, screen: Screen) {
        self.events(&[Event::LongPress, Event::Turn(-9), Event::Turn(screen as i32 - 2)]);
        self.events(&[Event::Click]);
        assert_eq!(self.screen(), screen);
    }
    fn serial(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for &byte in bytes {
            self.app.serial(byte, &mut self.disk, |reply| out.extend(reply));
        }
        out
    }
    fn samples(&mut self, count: usize, raw: [u16; 3]) {
        for _ in 0..count {
            self.app.sample(raw);
            self.app.update();
        }
    }
    /// All parts of the captured screens.
    fn captured(&mut self) -> Vec<i16> {
        self.app.usb_request(&request(1), &mut self.disk, self.time);
        let mut bytes = Vec::new();
        while let Some(part) = self.app.usb_part() {
            bytes.extend(part);
            self.app.usb_request(&request(2), &mut self.disk, self.time);
        }
        bytes.as_chunks().0.iter().map(|&b| i16::from_le_bytes(b)).collect()
    }
}

impl Device {
    fn ask(&mut self, request: Request) -> Option<[u8; 768]> {
        self.app.usb_request(&request.to_bytes(), &mut self.disk, self.time);
        let answer = self.app.usb_part();
        assert!(self.app.usb_part().is_none(), "one answer");
        answer
    }
    fn settings(&mut self, request: Request) -> UsbSettings {
        UsbSettings::from_bytes(&self.ask(request).unwrap()).unwrap()
    }
    fn change(&mut self, setting: Setting, value: i16) -> i16 {
        self.settings(Request::Change(setting, value)).get(setting)
    }
    fn recorded(&mut self, request: Request) -> Samples {
        Samples::from_bytes(&self.ask(request).unwrap()).unwrap()
    }
}

fn request(command: u8) -> [u8; 8] {
    // The two bytes before the command do not matter.
    [0xee, 0xff, 0xc0, 0xa5, 7, 9, command, 0]
}

fn disk<const N: usize>(files: [(&str, Vec<u8>); N]) -> Disk {
    Disk { files: files.map(|(name, bytes)| (name.into(), bytes)).into(), ..Disk::default() }
}

const START: [u8; 12] = [1, 0, 0, 0, 70, 0, 0, 0, 2, 0, 0, 0];

#[test]
fn settings_are_saved_when_the_screen_closes_and_only_if_they_changed() {
    let mut d = Device::new(Disk::default());
    d.open(Screen::Settings);
    assert_eq!(d.disk.writes, 0);
    d.open(Screen::Settings);
    assert_eq!((d.disk.writes, &d.disk.files["settings"][..]), (1, &START[..]));
    d.events(&[Event::Click, Event::Turn(-5), Event::Click]);
    assert_eq!(d.disk.writes, 1);
    d.open(Screen::Settings);
    assert_eq!((d.disk.writes, d.disk.files["settings"][4]), (2, 65));
    d.open(Screen::Scope);
    assert_eq!(d.disk.writes, 2);
}

/// The original sends nothing for 0, so the display stays bright until the setting changes.
#[test]
fn brightness_at_the_start() {
    for brightness in [0, 1, 70, 100] {
        let mut file = START.to_vec();
        file[4] = brightness;
        let mut disk = disk([("settings", file)]);
        let mut app = Box::new(App::new());
        app.start(&mut disk, 4, 0);
        let sent = [11, 22, 33].map(|time| app.frame(&mut disk, time).contrast);
        assert_eq!(sent, [Some(brightness), None, None]);
    }
}

/// Without a settings file the captured screen is 512 columns wide, with one it is 128.
/// The original would read past its tables.
#[test]
fn settings_past_their_last_value() {
    let settings = Settings::from_bytes(&[1, 0, 0, 0, 250, 11, 99, 7, 9, 200, 0, 0]).unwrap();
    assert_eq!(settings.to_bytes(), [1, 0, 0, 0, 250, 10, 10, 1, 5, 2, 0, 0]);
}

/// The peak marker, with a highest frequency that only a damaged file has.
#[test]
fn circle_far_outside_the_picture() {
    for x in [i16::MIN, i16::MAX] {
        let mut c = Canvas::new();
        c.circle(x, 10, 3, true);
        assert!(c.pixels == [0; 1024]);
    }
}

#[test]
fn scope_width_at_the_start() {
    for (files, width) in [
        (Disk::default(), 512),
        (disk([("settings", START.into())]), 128),
        (disk([("settings", vec![9; 12])]), 128),
    ] {
        let mut d = Device::new(files);
        d.open(Screen::Scope);
        // -4.88 mV per step from 2048.
        d.samples(48_000, [1048, 2048, 3048]);
        let values = d.captured();
        assert_eq!(values.len(), 3072);
        for (ch, mv) in [4882, 0, -4882].into_iter().enumerate() {
            for half in values[1024 * ch..][..1024].chunks(512) {
                assert_eq!(half[..width], vec![mv; width]);
                assert!(half[width..].iter().all(|&v| v == 0));
            }
        }
    }
}

#[test]
fn usb_parts() {
    let mut d = Device::new(Disk::default());
    let ask = |d: &mut Device, command| {
        d.app.usb_request(&request(command), &mut d.disk, d.time);
        d.app.usb_part().is_some()
    };
    assert!(d.app.usb_part().is_none());
    assert!(!ask(&mut d, 2), "nothing before the first command 1");
    assert!(ask(&mut d, 1));
    assert!(d.app.usb_part().is_none(), "one part per request");
    assert!(!ask(&mut d, 9));
    d.app.usb_request(&[0xee, 0xff, 0xc0, 0xa4, 0, 0, 1, 0], &mut d.disk, d.time);
    assert!(d.app.usb_part().is_none(), "wrong number");
    d.app.usb_request(&request(2), &mut d.disk, d.time);
    assert!(ask(&mut d, 2) && d.app.usb_part().is_none(), "two requests, one answer");
    for _ in 2..8 {
        assert!(ask(&mut d, 2));
    }
    assert!(!ask(&mut d, 2), "all parts sent");
    assert!(ask(&mut d, 1));
}

/// A measuring screen with changed settings comes back, also after a restart.
#[test]
fn states() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    // Channel 3, 5 ms, 2.5x, offset 1.2 V, AC.
    let turns: [(i32, i32); 5] = [(1, 2), (1, 2), (2, 3), (1, 12), (1, 1)];
    for (items, steps) in turns {
        d.events(&[Event::Click, Event::Turn(items), Event::Click, Event::Turn(steps)]);
    }
    d.open(Screen::State);
    d.events(&[Event::Turn(1), Event::Click, Event::Turn(3), Event::Click]);
    assert_eq!(d.screen(), Screen::Scope);
    let saved = d.disk.files["state_3"].clone();
    assert_eq!((saved.len(), &saved[..8]), (100, &[5, 0, 0, 0, 2, 0, 0, 0][..]));
    assert_eq!(saved[8..28], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 176, 4, 1, 0, 0, 0]);
    // Time, scroll, channel, show, level, pretrigger, then auto, rising, source and grid.
    assert_eq!(saved[28..44], [4, 0, 0, 0, 0, 0, 2, 0, 0, 0, 64, 0, 0, 0, 2, 3]);
    let load = |d: &mut Device| {
        d.open(Screen::State);
        d.events(&[Event::Turn(-1), Event::Click, Event::Turn(-9), Event::Turn(3), Event::Click]);
    };
    let save = |d: &mut Device| {
        d.open(Screen::State);
        d.events(&[Event::Turn(1), Event::Click, Event::Turn(9), Event::Click]);
        d.disk.files["state_7"].clone()
    };

    let mut other = Device::new(d.disk);
    other.open(Screen::Tuner);
    load(&mut other);
    assert_eq!(other.screen(), Screen::Scope);
    assert_eq!(save(&mut other), saved);

    // Another layout or no file: nothing happens.
    other.disk.files.insert("state_3".into(), vec![4; 100]);
    load(&mut other);
    assert_eq!(other.screen(), Screen::State);
    other.disk.files.remove("state_3");
    other.events(&[Event::Click]);
    assert_eq!(other.screen(), Screen::State);
}

/// Bytes that the original never writes must not stop the program.
#[test]
fn damaged_files() {
    let mut seed = 1_u32;
    let mut random = |len: usize| -> Vec<u8> {
        let mut byte = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            [0, 0xff, 0x7f, 0x80, (seed >> 24) as u8][(seed >> 16) as usize % 5]
        };
        (0..len).map(|_| byte()).collect()
    };
    for round in 0..60 {
        let mut settings = random(12);
        settings[..4].copy_from_slice(&[1, 0, 0, 0]);
        let mut state = random(if round % 4 == 0 { 30 } else { 100 });
        state[..4].copy_from_slice(&[5, 0, 0, 0]);
        let mut d = Device::new(disk([
            ("settings", settings),
            ("calib_0", random(180)),
            ("factory_1", random(180)),
            ("calib_2", random(100)),
            ("state_0", state),
        ]));
        for screen in 2..7 {
            d.disk.files.get_mut("state_0").unwrap()[4] = screen;
            d.events(&[Event::LongPress, Event::Turn(-9), Event::Turn(5), Event::Click]);
            d.events(&[Event::Click, Event::Click]);
            assert_eq!(d.screen() as u8, screen);
            for i in 0..5000_u16 {
                let raw = if i / 64 % 2 == 0 { 0 } else { 4095 };
                d.app.sample([raw, 4095 - raw, i % 4096]);
                d.app.update();
            }
            d.frame();
            // Stopped, and every item of the menu.
            for _ in 0..16 {
                d.events(&[Event::Turn(-1), Event::Turn(2), Event::Turn(-3)]);
                d.events(&[Event::Click, Event::Turn(1), Event::Click]);
            }
        }
        d.disk.files.get_mut("state_0").unwrap()[4] = 200;
        d.events(&[Event::LongPress, Event::Turn(-9), Event::Turn(5), Event::Click]);
        d.events(&[Event::Click, Event::Click]);
        assert_eq!(d.screen(), Screen::Tuner);
    }
}

#[test]
fn factory_protocol() {
    let mut d = Device::new(Disk::default());
    assert_eq!(d.serial(&[1, 0xa5, 0, 0x5b]), [0xa5, 1, 0]);
    assert_eq!(d.serial(&[0xa5, 7, 0, 0xa5, 0, 0x5a]), [0xa5, 1, 1]);
    assert_eq!(d.frame().leds, None);
    assert_eq!(d.screen(), Screen::Factory);
    // ADC steps per volt, downwards from 2000.
    const STEPS: [i32; 3] = [100, 150, 195];
    let raw = |volts: i32| STEPS.map(|steps| (2000 - steps * volts) as u16);
    for k in 0..21 {
        let raw = raw(k as i32 - 10);
        d.samples(24_000, raw);
        let reply = d.serial(&[0xa5, 1, k]);
        assert_eq!(reply, [vec![0xa5, 6], raw.map(u16::to_le_bytes).concat()].concat());
    }
    let reply = d.serial(&[0xa5, 1, 21]);
    assert_eq!(reply.len(), 8, "no such point, but it answers");
    assert_eq!(d.disk.writes, 0);

    let reply = d.serial(&[0xa5, 2, 0]);
    assert_eq!((reply.len(), &reply[..2]), (26, &[0xa5, 24][..]));
    d.frame();
    assert_eq!(d.screen(), Screen::Menu);
    for ch in 0..3 {
        let file = &d.disk.files[&format!("factory_{ch}")];
        assert_eq!(file.len(), 180);
        let point = |k: usize| {
            let p = &file[8 * k..][..8];
            let adc = f32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            (adc as u16, i16::from_le_bytes([p[4], p[5]]), p[6], p[7])
        };
        assert_eq!(point(0), (raw(-10)[ch], -10_000, 0, 0));
        assert_eq!(point(10), (raw(0)[ch], 0, 0, 0));
        let out = &reply[2 + 8 * ch..][..8];
        assert_eq!((&file[172..176], &file[176..180]), (&out[..4], &out[..4]));
        assert_eq!(
            (&file[168..170], &out[6..], &file[170..172]),
            (&out[4..6], &[0; 2][..], &[0; 2][..])
        );
        // The offset is cut off, not rounded.
        let offset = i16::from_le_bytes([out[4], out[5]]);
        let gain = f32::from_le_bytes([out[0], out[1], out[2], out[3]]);
        assert!(offset.abs_diff(2000) <= 1, "{offset}");
        assert!((gain + 1000.0 / STEPS[ch] as f32).abs() < 0.001, "{gain}");
    }

    // A new start uses these, and a calibration by the user keeps the points.
    let files = d.disk.files.clone();
    let mut d = Device::new(Disk { files, ..Disk::default() });
    d.open(Screen::Settings);
    d.events(&[Event::Turn(6), Event::Click]);
    assert_eq!(d.screen(), Screen::Calibration);
    d.events(&[Event::Click]);
    d.samples(24_000, raw(0));
    d.events(&[Event::Turn(9), Event::Click]);
    // It does not go on with a voltage of 0: that input would read 0 V from then on.
    d.events(&[Event::Turn(9), Event::Click, Event::Turn(-9)]);
    // The same voltage for all three is of no use either: it starts again.
    let volts = [Event::Click, Event::Turn(5), Event::Click, Event::Turn(9), Event::Click];
    for _ in 0..2 {
        d.events(&volts);
    }
    assert!(!d.disk.files.contains_key("calib_0"));
    d.events(&[Event::Turn(9), Event::Click]);
    for volt in [-5, 5] {
        d.samples(24_000, raw(volt).map(|raw| raw + 7));
        d.events(&volts);
    }
    let (new, old) = (&d.disk.files["calib_0"], &d.disk.files["factory_0"]);
    assert_eq!((new.len(), &new[..168]), (180, &old[..168]));
    assert_ne!(new[168..], old[168..]);
}

#[test]
fn factory_reset_keeps_the_factory_calibration() {
    let mut d = Device::new(disk([
        ("settings", START.into()),
        ("calib_0", vec![1; 180]),
        ("factory_0", vec![2; 180]),
        ("factory_2", vec![3; 180]),
        ("state_1", vec![5; 100]),
    ]));
    d.open(Screen::Settings);
    d.settings(Request::Change(Setting::Brightness, 30));
    d.events(&[Event::Turn(7), Event::Click, Event::Turn(1), Event::Click]);
    assert_eq!(d.disk.restarts, 1);
    d.wait(2500);
    let kept: Vec<_> = d.disk.files.into_iter().collect();
    assert_eq!(kept, [("factory_0".into(), vec![2; 180]), ("factory_2".into(), vec![3; 180])]);
    assert_eq!(d.disk.writes, 0, "they never left the flash");
}

/// Board version 3 measures upside down. The calibration screens show the turned values.
#[test]
fn inverted_board() {
    let mut app = Box::new(App::new());
    let mut disk = Disk::default();
    app.start(&mut disk, 3, 0);
    for byte in [0xa5, 0, 0x5a] {
        app.serial(byte, &mut disk, |_| {});
    }
    app.frame(&mut disk, 11);
    for _ in 0..24_000 {
        app.sample([0, 95, 4095]);
    }
    let mut reply: Vec<u8> = Vec::new();
    for byte in [0xa5, 1, 30] {
        app.serial(byte, &mut disk, |out| reply.extend(out));
    }
    assert_eq!(reply[2..], [4095_u16, 4000, 0].map(u16::to_le_bytes).concat());
}

/// Two Scopes, one turned by hand and one by the computer, show the same. The steps are those from
/// the values at the start.
#[test]
fn the_computer_does_what_the_knob_does() {
    let hand = |item: i32, steps: i32| {
        vec![Event::Click, Event::Turn(-20), Event::Turn(item), Event::Click, Event::Turn(steps)]
    };
    let second = hand(1, 1);
    let cases: [(Setting, i16, Vec<Event>); 17] = [
        (Setting::Run, 0, hand(0, -1)),
        (Setting::Channel, 2, hand(1, 2)),
        (Setting::Time, 10, hand(2, 3)),
        (Setting::Time, 2000, hand(2, 99)),
        (Setting::Scroll, 64, hand(3, 99)),
        (Setting::Scroll, -5, hand(3, -5)),
        (Setting::Range(0), 7, hand(4, 9)),
        (Setting::Range(1), 2, [second.clone(), hand(4, 2)].concat()),
        (Setting::Offset(0), -1200, hand(5, -12)),
        (Setting::Coupling(0), 1, hand(6, 1)),
        (Setting::Show, 3, hand(7, 3)),
        (Setting::Mode, 2, hand(8, 2)),
        (Setting::Edge, 1, hand(9, 1)),
        (Setting::Level, 300, hand(10, 3)),
        (Setting::Source, 1, hand(11, 1)),
        (Setting::Position, 138, hand(12, 10)),
        (Setting::Grid, 1, hand(13, -2)),
    ];
    for (setting, value, events) in cases {
        let mut file = START.to_vec();
        file[9] = 1; // a width of 256
        let mut pair = [(); 2].map(|()| {
            let mut device = Device::new(disk([("settings", file.clone())]));
            device.open(Screen::Scope);
            device
        });
        // To the same item, for the popup.
        let last = events[events.len() - 5..events.len() - 1].to_vec();
        let [by_hand, by_computer] = &mut pair;
        by_hand.events(&events);
        let chosen = by_hand.settings(Request::Settings).get(Setting::Channel);
        if setting != Setting::Channel {
            by_computer.change(Setting::Channel, chosen);
        }
        assert_eq!(by_computer.change(setting, value), value, "{setting:?}");
        by_computer.events(&last);
        let [a, b] = pair.each_mut().map(|device| device.settings(Request::Settings));
        assert_eq!(a, b, "{setting:?}");
        let pictures = pair.each_mut().map(|device| {
            device.samples(30_000, [1500, 2048, 2500]);
            // Until the popup of the knob is gone.
            for _ in 0..300 {
                device.frame();
            }
            device.app.canvas.pixels
        });
        assert!(pictures[0] == pictures[1], "{setting:?}");
    }
}

#[test]
fn the_computer_stays_within_the_menu() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    for (setting, value, becomes) in [
        (Setting::Time, 0, 1),
        (Setting::Time, 3, 5),
        (Setting::Time, i16::MAX, 2000),
        (Setting::Width, 300, 128),
        (Setting::Width, 256, 256),
        (Setting::Scroll, 999, 64),
        (Setting::Position, 999, 256),
        (Setting::Position, -1, 0),
        (Setting::Width, 128, 128),
        (Setting::Scroll, 999, 0),
        (Setting::Channel, 9, 2),
        (Setting::Channel, -9, 0),
        (Setting::Show, 9, 3),
        (Setting::Mode, 9, 2),
        (Setting::Edge, 9, 2),
        (Setting::Source, 9, 2),
        (Setting::Grid, 9, 3),
        (Setting::Measure, 9, 4),
        (Setting::Level, i16::MIN, -20_000),
        (Setting::Range(2), 9, 7),
        (Setting::Offset(1), i16::MAX, 20_000),
        (Setting::Coupling(0), -1, 1),
        (Setting::Run, -1, 1),
    ] {
        assert_eq!(d.change(setting, value), becomes, "{setting:?} {value}");
        d.samples(600, [2048; 3]);
        d.frame();
    }
    // A width in the middle of the trigger, as the Settings screen has it.
    d.change(Setting::Width, 512);
    assert_eq!(d.change(Setting::Width, 512), 512);
    assert_eq!(d.settings(Request::Settings).get(Setting::Position), 256);
    // With Fine Time every time is there.
    d.open(Screen::Settings);
    d.events(&[Event::Turn(3), Event::Click, Event::Turn(1), Event::Click]);
    assert_eq!([3, 1234, 0].map(|ms| d.change(Setting::Time, ms)), [3, 1234, 1]);
}

/// On every screen, and also while the Scope is stopped.
#[test]
fn the_computer_sees_every_change() {
    let mut d = Device::new(disk([("settings", START.into())]));
    let start = d.settings(Request::Settings);
    assert_eq!((start.picture.count, start.get(Setting::Time)), (0, 1));
    d.change(Setting::Range(0), 3);
    d.open(Screen::Scope);
    assert_eq!(d.settings(Request::Settings).get(Setting::Range(0)), 3);
    d.events(&[Event::Click, Event::Turn(4), Event::Click, Event::Turn(1)]);
    assert_eq!(d.settings(Request::Settings).get(Setting::Range(0)), 4);

    // The picture keeps its own range and time when it is stopped.
    d.samples(48_000, [1848; 3]);
    d.change(Setting::Run, 0);
    d.samples(100, [1848; 3]);
    let count = d.settings(Request::Settings).picture.count;
    assert!(count > 10);
    d.change(Setting::Range(0), 0);
    d.change(Setting::Offset(1), 500);
    d.change(Setting::Time, 50);
    d.samples(48_000, [0; 3]);
    let settings = d.settings(Request::Settings);
    let picture = settings.picture;
    assert_eq!((picture.count, picture.width), (count, 128));
    assert_eq!((picture.ranges, picture.offsets, picture.time), ([4, 0, 0], [0; 3], 1));
    assert_eq!((settings.get(Setting::Range(0)), settings.get(Setting::Time)), (0, 50));
    // 0.976 V, five times as large.
    assert_eq!(d.captured()[0], 4880);

    d.change(Setting::Run, 1);
    d.samples(48_000, [1848; 3]);
    let picture = d.settings(Request::Settings).picture;
    assert!(picture.count > count);
    assert_eq!((picture.ranges, picture.offsets, picture.time), ([0; 3], [0, 500, 0], 50));
}

#[test]
fn records_every_sample() {
    let mut d = Device::new(Disk::default());
    d.app.stream.use_memory(vec![[0; 3]; 1000].leak());
    let mut number = 0;
    let mut feed = |d: &mut Device, count| {
        for _ in 0..count {
            // Above the middle of the ADC, so a whole number of steps of 4.88 mV.
            d.app.sample([2048 - number % 1000, 2048, 2048]);
            number += 1;
        }
    };
    let value = |i: u32| ((i % 1000) as f32 * 4.8828125) as i16;
    feed(&mut d, 50);
    assert!(d.recorded(Request::Samples).frames().is_empty(), "not before the start");
    assert!(d.recorded(Request::Record).frames().is_empty());
    let begun = 50;
    // On every screen.
    for (i, screen) in [Screen::Menu, Screen::Tuner, Screen::Scope].into_iter().enumerate() {
        if screen != Screen::Menu {
            d.open(screen);
        }
        feed(&mut d, 300);
        let mut next = 300 * i as u32;
        for waiting in [174, 48, 0, 0] {
            let part = d.recorded(Request::Samples);
            assert_eq!((part.first, part.waiting, part.gaps), (next, waiting, 0));
            for frame in part.frames() {
                assert_eq!(*frame, [value(begun + next), 0, 0]);
                next += 1;
            }
        }
        assert_eq!(next, 300 * (i as u32 + 1));
    }

    // Too slow: what fits is kept, and it goes on once that is fetched.
    d.app.stream.gap();
    feed(&mut d, 1700);
    let mut next = 900;
    while next < 1900 {
        let part = d.recorded(Request::Samples);
        assert_eq!((part.first, part.gaps), (next, 1));
        next += part.frames().len() as u32;
        // Lost too, as there are older ones.
        feed(&mut d, 1);
    }
    assert_eq!(next, 1900);
    let after = d.recorded(Request::Samples);
    // 8 parts were fetched, and the sample after the last one is kept again.
    assert_eq!((after.first, after.frames().len()), (900 + 1700 + 7, 1));
    assert_eq!(after.frames()[0][0], value(begun + after.first));

    assert!(d.ask(Request::StopRecording).is_none());
    feed(&mut d, 10);
    assert!(d.recorded(Request::Samples).frames().is_empty());
    d.recorded(Request::Record);
    feed(&mut d, 10);
    let again = d.recorded(Request::Samples);
    assert_eq!((again.first, again.gaps, again.frames().len()), (0, 0, 10));
}

#[test]
fn holds_the_picture() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    d.samples(20_000, [1848; 3]);
    let held = d.settings(Request::Hold).picture;
    let mut values = Vec::new();
    for i in 0..8 {
        // New pictures come in between all parts.
        d.samples(5000, [2048 + 10 * i; 3]);
        d.change(Setting::Range(0), i as i16);
        values.extend(d.ask(Request::NextPart).unwrap());
    }
    assert!(d.ask(Request::NextPart).is_none(), "all parts sent");
    let value = |i: usize| i16::from_le_bytes([values[2 * i], values[2 * i + 1]]);
    for channel in 0..3 {
        for half in 0..2 {
            assert!((0..128).all(|i| value(1024 * channel + 512 * half + i) == 976));
        }
    }
    assert_eq!(held.ranges, [0; 3]);
    assert!(d.settings(Request::Settings).picture.count > held.count);
    // The first two commands give what is there now, as in the original.
    assert!(d.captured()[0] < 0);
}

/// Without memory nothing is kept, but the numbers go on.
#[test]
fn records_nothing_without_memory() {
    let mut d = Device::new(Disk::default());
    d.recorded(Request::Record);
    d.samples(100, [0; 3]);
    let part = d.recorded(Request::Samples);
    assert_eq!((part.first, part.frames().len()), (0, 0));
    assert_eq!(d.recorded(Request::Samples).first, 100);
}

/// The original needs a restart after this, and shows later samples at the left until then.
#[test]
fn a_wider_screen_is_right_at_once() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    d.change(Setting::Scroll, 0);
    assert_eq!(d.change(Setting::Width, 512), 512);
    d.change(Setting::Scroll, -192);
    d.change(Setting::Mode, 1);
    d.change(Setting::Level, -3000);
    // Goes down 1499 steps and jumps back up, which is the trigger.
    for i in 0..20_000 {
        d.samples(1, [2048 + i % 1500; 3]);
    }
    let values = d.captured();
    for (i, pair) in values[..512].windows(2).enumerate() {
        let down = pair[0] - pair[1];
        // The Scope puts the trigger between two columns, so the jump is in more than one.
        let jump = (252..=256).contains(&i);
        assert!((4..=5).contains(&down) || jump && down < 0, "column {i}: {pair:?}");
    }
    // A narrower one takes what is shown along.
    d.change(Setting::Width, 256);
    assert_eq!(d.settings(Request::Settings).get(Setting::Scroll), -64);
}

/// A narrower screen while the Scope draws column by column must not stop it.
#[test]
fn a_narrower_screen_goes_on_drawing() {
    for knob in [false, true] {
        let mut d = Device::new(Disk::default());
        d.open(Screen::Scope);
        assert_eq!(d.change(Setting::Time, 1000), 1000);
        d.change(Setting::Width, 512);
        d.change(Setting::Scroll, 192);
        d.samples(200 * 1000, [2048; 3]);
        if knob {
            d.open(Screen::Settings);
            d.events(&[Event::Turn(5), Event::Click, Event::Turn(-2), Event::Click]);
            d.open(Screen::Scope);
        } else {
            d.change(Setting::Width, 128);
        }
        let settings = d.settings(Request::Settings);
        assert_eq!([Setting::Width, Setting::Scroll].map(|s| settings.get(s)), [128, 0]);
        let before = d.settings(Request::Settings).picture.count;
        d.samples(50 * 1000, [1848; 3]);
        let after = d.settings(Request::Settings).picture;
        assert!(after.count > before + 40, "{before} {after:?}");
        assert_eq!(d.captured()[..40], [976; 40]);
    }
}

/// The original then shows columns that are never drawn again.
#[test]
fn a_state_of_a_wider_screen_shows_the_signal() {
    let mut d = Device::new(Disk::default());
    d.open(Screen::Scope);
    d.change(Setting::Width, 512);
    d.change(Setting::Scroll, 192);
    d.settings(Request::SaveState(0));
    d.change(Setting::Width, 128);
    assert_eq!(d.settings(Request::LoadState(0)).get(Setting::Scroll), 0);
}

/// The original adds them as f32, and then shows 5.07 V.
#[test]
fn a_long_average_is_right() {
    let mut scope = scope_core::scope::Scope::new();
    scope.run();
    (0..1_000_000).for_each(|_| scope.push([5000; 3]));
    let done = scope.read(0, &mut []);
    assert_eq!((done.mean, done.rms), (5000, 5000));
}

/// The original only adds to the picture while it shows, so that parts of different moments are next
/// to each other after every visit to another screen.
#[test]
fn the_scope_goes_on_behind_every_screen() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    d.change(Setting::Width, 128);
    d.change(Setting::Time, 500);
    d.change(Setting::Coupling(1), 1);
    // Goes down 5 mV per column.
    let mut column = 0;
    let mut samples = |d: &mut Device, columns: u16| {
        for _ in 0..columns {
            d.samples(500, [1000 + column; 3]);
            column += 1;
        }
    };
    samples(&mut d, 200);
    let show = |d: &mut Device, screen: Screen| {
        d.change(Setting::Screen, screen as i16);
        d.wait(40);
        assert_eq!(d.screen(), screen);
    };
    use Screen::*;
    for other in [Lissajous, Spectrum, Voltmeter, Tuner, State, Settings, Menu] {
        let before = d.settings(Request::Settings).picture.count;
        show(&mut d, other);
        samples(&mut d, 200);
        show(&mut d, Scope);
        let values = d.captured();
        let seams = values[..128].windows(2).filter(|pair| !(4..=5).contains(&(pair[0] - pair[1])));
        assert!(seams.count() <= 1, "{other:?}: only where it draws: {:?}", &values[..128]);
        // The coupled one stays around 0, also after the voltmeter, which is never coupled.
        let coupled = &values[1024..1024 + 128];
        assert!(coupled.iter().all(|mv| mv.abs() < 50), "{other:?}: {coupled:?}");
        assert!(d.settings(Request::Settings).picture.count > before + 190, "{other:?}");
    }
}

/// What came in on another screen is not in the picture of a single shot, so not in its Vmax either.
#[test]
fn a_single_shot_measures_only_itself() {
    let shot = |meanwhile: u16| {
        let mut d = Device::new(disk([("settings", START.into())]));
        let wave = |d: &mut Device| (0..2000).for_each(|i| d.samples(1, [1948 + i % 200; 3]));
        d.open(Screen::Scope);
        d.change(Setting::Mode, 2);
        wave(&mut d);
        assert_eq!(d.settings(Request::Settings).get(Setting::Run), 0, "it has its shot");
        d.change(Setting::Screen, Screen::Voltmeter as i16);
        d.wait(40);
        d.samples(5000, [meanwhile; 3]);
        d.change(Setting::Screen, Screen::Scope as i16);
        d.wait(40);
        // The last item of its menu: Vmin to Vrms. That stays on the display.
        d.events(&[Event::Click, Event::Turn(99), Event::Click, Event::Turn(1)]);
        d.samples(300, [1948; 3]);
        d.change(Setting::Run, 1);
        wave(&mut d);
        assert_eq!(d.settings(Request::Settings).get(Setting::Run), 0);
        d.wait(3000);
        assert_eq!(d.settings(Request::Settings).get(Setting::Measure), 1);
        d.app.canvas.pixels
    };
    assert!(shot(100) == shot(1948), "9.5 V on the voltmeter shows in Vmax");
}

/// A figure of a slow signal has one spot, not a second one of 250 ms ago.
#[test]
fn the_figure_has_no_points_of_before() {
    let picture = |before: [u16; 3]| {
        let mut d = Device::new(Disk::default());
        d.open(Screen::Lissajous);
        // All that it keeps, and then the 500 that it shows.
        d.samples(12_000, before);
        d.samples(500, [2048; 3]);
        d.wait(3000);
        d.app.canvas.pixels
    };
    // Next to the lines of the grid.
    assert!(picture([1200, 1300, 1400]) == picture([2048; 3]));
}

/// What the Scope says about a held picture is about that one, also if a new one comes in before it
/// can answer.
#[test]
fn a_held_picture_keeps_its_settings() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    d.samples(20_000, [1848; 3]);
    let before = d.settings(Request::Settings).picture;
    d.app.usb_request(&Request::Hold.to_bytes(), &mut d.disk, d.time);
    d.app.usb_request(&Request::Change(Setting::Range(0), 5).to_bytes(), &mut d.disk, d.time);
    d.samples(20_000, [1848; 3]);
    let held = UsbSettings::from_bytes(&d.app.usb_part().unwrap()).unwrap().picture;
    assert_eq!(held, before);
    assert_eq!(d.ask(Request::NextPart).unwrap()[..2], 976_i16.to_le_bytes());
    assert_eq!(d.settings(Request::Settings).picture.ranges[0], 5);
}

impl Device {
    /// Frames until `ms` milliseconds later.
    fn wait(&mut self, ms: u32) {
        let end = self.time + ms;
        while self.time < end {
            self.frame();
        }
    }
}

#[test]
fn the_computer_changes_every_setting() {
    let mut d = Device::new(Disk::default());
    for setting in Setting::ALL {
        let values: &[i16] = match setting {
            Setting::Screen => &[3, 4, 5, 6, 7, 8, 9, 2],
            Setting::Time => &[2, 2000],
            Setting::Width => &[256, 512, 128],
            Setting::Position => &[0, 100],
            // Only with a larger width.
            Setting::Scroll => &[0],
            Setting::Show | Setting::Grid | Setting::LissajousGrid => &[0, 3],
            Setting::Measure => &[4, 0],
            Setting::Level | Setting::Offset(_) | Setting::LissajousOffset(_) => &[-20_000, 50],
            Setting::Range(_) | Setting::LissajousRange(_) => &[7, 1],
            Setting::LissajousTime => &[10, 250, 500, 8000],
            Setting::SpectrumTop => &[1, 10],
            Setting::SpectrumMax => &[1500, 12_000, 24_000],
            Setting::SpectrumBlock => &[256, 4096, 1024],
            Setting::SpectrumCursor => &[0, 127],
            Setting::Brightness => &[0, 100],
            Setting::Dim | Setting::ScreenSaver => &[10, 0],
            Setting::NoTrigger => &[5, 2],
            Setting::Channel
            | Setting::Source
            | Setting::Mode
            | Setting::Edge
            | Setting::LissajousChannel
            | Setting::LissajousAxes
            | Setting::SpectrumChannel
            | Setting::VoltmeterChannel
            | Setting::TunerChannel => &[2, 1, 0],
            Setting::Run
            | Setting::Coupling(_)
            | Setting::LissajousRun
            | Setting::LissajousDraw
            | Setting::SpectrumRun
            | Setting::SpectrumScale
            | Setting::SpectrumFrequency
            | Setting::SpectrumGrid
            | Setting::VoltmeterMode
            | Setting::FineTime => &[1, 0],
            _ => panic!("no values to try for {setting:?}"),
        };
        for &value in values {
            assert_eq!(
                d.settings(Request::Change(setting, value)).get(setting),
                value,
                "{setting:?}"
            );
            d.wait(40);
            assert_eq!(d.settings(Request::Settings).get(setting), value, "{setting:?} later");
        }
        // Nothing that the computer sends may break the Scope.
        for value in [i16::MIN, -1, 9999, i16::MAX] {
            let took = d.settings(Request::Change(setting, value)).get(setting);
            d.wait(40);
            assert_eq!(d.settings(Request::Change(setting, took)).get(setting), took);
        }
        d.settings(Request::Change(Setting::Screen, Screen::Scope as i16));
        d.wait(40);
    }
}

#[test]
fn a_changed_setting_leaves_the_others() {
    let mut d = Device::new(Disk::default());
    d.settings(Request::Change(Setting::Time, 50));
    let before = d.settings(Request::Settings);
    // Applying it again would set the time back.
    let same = d.settings(Request::Change(Setting::FineTime, 0));
    assert_eq!(same, before);
    let after = d.settings(Request::Change(Setting::LissajousRange(1), 3));
    let others = |s: &UsbSettings| Setting::ALL.map(|setting| s.get(setting));
    let changed: Vec<_> = Setting::ALL
        .into_iter()
        .zip(others(&before).into_iter().zip(others(&after)))
        .filter(|(_, (a, b))| a != b)
        .map(|(setting, _)| setting)
        .collect();
    assert_eq!(changed, [Setting::LissajousRange(1)]);
}

#[test]
fn the_computer_opens_screens_from_anywhere() {
    let mut d = Device::new(Disk::default());
    let opens = |d: &mut Device, screen: Screen| {
        let answer = d.settings(Request::Change(Setting::Screen, screen as i16));
        assert_eq!(answer.get(Setting::Screen), screen as i16, "right away");
        d.wait(40);
        assert_eq!(d.screen(), screen);
    };
    // Each has its own menu again, and the knob works on it.
    opens(&mut d, Screen::Spectrum);
    d.events(&[Event::Click, Event::Turn(1), Event::Click, Event::Turn(1)]);
    assert_eq!(d.settings(Request::Settings).get(Setting::SpectrumChannel), 1);

    // The main menu points at it.
    d.events(&[Event::LongPress, Event::Click]);
    assert_eq!(d.screen(), Screen::Spectrum);

    // From the screen saver, also out of the settings, which are then saved.
    opens(&mut d, Screen::Settings);
    d.events(&[Event::Click, Event::Turn(5)]);
    d.settings(Request::Change(Setting::ScreenSaver, 1));
    d.wait(11_000);
    assert_eq!(d.screen(), Screen::ScreenSaver);
    assert_eq!(d.settings(Request::Settings).get(Setting::Screen), Screen::ScreenSaver as i16);
    opens(&mut d, Screen::Lissajous);
    d.events(&[Event::Click, Event::Turn(1), Event::Click, Event::Turn(2)]);
    assert_eq!(d.settings(Request::Settings).get(Setting::LissajousChannel), 2);
    assert_eq!(d.disk.files["settings"][4], 75);

    // Instead of an open question, which then does nothing any more.
    opens(&mut d, Screen::Settings);
    d.events(&[Event::Turn(7), Event::Click, Event::Turn(1)]);
    opens(&mut d, Screen::Voltmeter);
    d.events(&[Event::Click]);
    assert_eq!(d.disk.restarts, 0);

    // Those that the computer cannot open.
    for screen in [0, 1, 10, 11, 12, 13] {
        d.settings(Request::Change(Setting::Screen, screen));
        d.wait(40);
        assert_eq!(d.screen(), Screen::Voltmeter);
    }
}

#[test]
fn the_computer_saves_and_loads_states() {
    let mut d = Device::new(Disk::default());
    d.app.find_states(&mut d.disk);
    assert_eq!(d.settings(Request::Settings).device.states, 0);
    d.settings(Request::Change(Setting::Screen, Screen::Spectrum as i16));
    d.wait(40);
    d.settings(Request::Change(Setting::SpectrumTop, 3));
    assert_eq!(d.settings(Request::SaveState(2)).device.states, 0b100);
    d.settings(Request::Change(Setting::SpectrumTop, 9));
    d.settings(Request::Change(Setting::Screen, Screen::Settings as i16));
    d.wait(40);

    // An empty one changes nothing.
    assert_eq!(d.settings(Request::LoadState(7)).get(Setting::SpectrumTop), 9);
    assert_eq!(d.screen(), Screen::Settings);
    let loaded = d.settings(Request::LoadState(2));
    assert_eq!(loaded.get(Setting::SpectrumTop), 3);
    assert_eq!(loaded.get(Setting::Screen), Screen::Spectrum as i16);
    d.wait(40);
    assert_eq!(d.screen(), Screen::Spectrum);

    // The next start still knows, and a file with something else does not count.
    d.disk.files.insert("state_0".into(), vec![1; 100]);
    let mut next = Device::new(d.disk);
    next.app.find_states(&mut next.disk);
    let device = next.settings(Request::Settings).device;
    assert_eq!((device.states, device.board, device.version), (0b100, 4, [2, 0]));
}

#[test]
fn changes_of_the_computer_are_saved_once() {
    let mut d = Device::new(Disk::default());
    let writes = d.disk.writes;
    for brightness in 20..40 {
        d.settings(Request::Change(Setting::Brightness, brightness));
        d.wait(100);
    }
    assert_eq!(d.disk.writes, writes, "not for every step");
    d.wait(2100);
    assert_eq!(d.disk.writes, writes + 1);
    assert_eq!(d.disk.files["settings"][4], 39);

    // Not during a recording, as it would miss samples.
    d.app.stream.use_memory(vec![[0; 3]; 1000].leak());
    d.ask(Request::Record);
    d.settings(Request::Change(Setting::Width, 256));
    d.wait(5000);
    assert_eq!(d.disk.writes, writes + 1);
    d.ask(Request::StopRecording);
    d.wait(40);
    assert_eq!(d.disk.writes, writes + 2);
    d.ask(Request::Watch);
    d.settings(Request::Change(Setting::Width, 512));
    d.wait(2100);
    assert_eq!(d.disk.writes, writes + 3);

    // Also not when someone leaves the Settings screen.
    d.open(Screen::Settings);
    d.ask(Request::Record);
    d.events(&[Event::Click, Event::Turn(1), Event::LongPress]);
    d.wait(3000);
    assert_eq!((d.screen(), d.disk.writes), (Screen::Menu, writes + 3));
    d.ask(Request::StopRecording);
    d.wait(2100);
    assert_eq!((d.disk.writes, d.disk.files["settings"][4]), (writes + 4, 40));

    // A program that is gone without a stop does not hold it up for ever.
    d.ask(Request::Record);
    d.settings(Request::Change(Setting::Brightness, 50));
    d.samples(1001, [2048; 3]);
    d.wait(2100);
    assert_eq!((d.disk.writes, d.disk.files["settings"][4]), (writes + 5, 50));
}

#[test]
fn the_computer_sets_the_width_that_the_scope_has_without_a_file() {
    let mut d = Device::new(Disk::default());
    assert_eq!(d.change(Setting::Width, 512), 512);
    d.change(Setting::Brightness, 40);
    d.wait(2100);
    let mut next = Device::new(d.disk);
    assert_eq!(next.settings(Request::Settings).get(Setting::Width), 512);
}

#[test]
fn a_state_has_what_the_computer_just_set() {
    let mut d = Device::new(Disk::default());
    assert_eq!(d.change(Setting::SpectrumBlock, 4096), 4096);
    d.settings(Request::SaveState(0));
    d.change(Setting::SpectrumBlock, 256);
    assert_eq!(d.settings(Request::LoadState(0)).get(Setting::SpectrumBlock), 4096);
    d.change(Setting::SpectrumBlock, 256);
    d.settings(Request::LoadState(0));
    d.settings(Request::SaveState(1));
    assert_eq!(d.disk.files["state_0"], d.disk.files["state_1"]);

    // Also after someone loads it with the knob.
    d.change(Setting::SpectrumBlock, 256);
    d.wait(40);
    d.open(Screen::State);
    d.events(&[Event::Turn(-9), Event::Click, Event::Turn(-9), Event::Click]);
    d.settings(Request::SaveState(2));
    assert_eq!(d.disk.files["state_0"], d.disk.files["state_2"]);
}

#[test]
fn a_screen_that_the_computer_opens_is_as_from_the_menu() {
    let mut d = Device::new(Disk::default());
    d.settings(Request::Change(Setting::Screen, Screen::Scope as i16));
    d.change(Setting::Run, 0);
    d.wait(40);
    assert_eq!(d.frame().leds, Some((255, 0)));
    d.settings(Request::Change(Setting::Screen, Screen::Voltmeter as i16));
    let leds: Vec<_> = (0..4).filter_map(|_| d.frame().leds).collect();
    assert_eq!(leds.last(), Some(&(0, 0)));

    // The first step in the main menu turns its wheel.
    d.settings(Request::Change(Setting::Screen, Screen::Lissajous as i16));
    d.wait(40);
    d.events(&[Event::LongPress]);
    d.wait(1000);
    let before = d.app.canvas.pixels;
    d.events(&[Event::Turn(-1)]);
    d.wait(1000);
    assert!(d.app.canvas.pixels != before);
}

#[test]
fn the_computer_wins_from_the_screen_saver() {
    for frames in 0..10 {
        let mut d = Device::new(Disk::default());
        d.open(Screen::Scope);
        d.settings(Request::Change(Setting::ScreenSaver, 1));
        d.wait(9950);
        (0..frames).for_each(|_| _ = d.frame());
        d.settings(Request::Change(Setting::Screen, Screen::Scope as i16));
        d.wait(60);
        assert_eq!(d.screen(), Screen::Scope, "{frames}");
    }
}

#[test]
fn a_change_lights_the_display_again() {
    let mut d = Device::new(Disk::default());
    d.settings(Request::Change(Setting::Dim, 1));
    d.wait(10_300);
    assert!(d.frame().contrast.is_some(), "still going down");
    d.settings(Request::Change(Setting::Brightness, 50));
    let full = d.frame().contrast;
    assert_eq!(full, Some(50));
}
