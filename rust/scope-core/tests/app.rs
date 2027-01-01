//! What the recordings of the original cannot show about the whole program: files with
//! any contents, and the two protocols.

use std::collections::BTreeMap;

use scope_core::scope::Mode;
use scope_core::{
    app::{App, Files, Outputs},
    canvas::Canvas,
    menu::{Event, Screen},
    settings::Settings,
};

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
        self.app.usb_request(&request(1));
        let mut bytes = Vec::new();
        while let Some(part) = self.app.usb_part() {
            bytes.extend(part);
            self.app.usb_request(&request(2));
        }
        bytes.as_chunks().0.iter().map(|&b| i16::from_le_bytes(b)).collect()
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
        d.app.usb_request(&request(command));
        d.app.usb_part().is_some()
    };
    assert!(d.app.usb_part().is_none());
    assert!(!ask(&mut d, 2), "nothing before the first command 1");
    assert!(ask(&mut d, 1));
    assert!(d.app.usb_part().is_none(), "one part per request");
    assert!(!ask(&mut d, 3));
    d.app.usb_request(&[0xee, 0xff, 0xc0, 0xa4, 0, 0, 1, 0]);
    assert!(d.app.usb_part().is_none(), "wrong number");
    d.app.usb_request(&request(2));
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
    // Continue without changing the voltages: 0 V three times gives gains of 0 or none.
    for _ in 0..3 {
        d.samples(24_000, raw(0));
        d.events(&[Event::Turn(9), Event::Click]);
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
    d.events(&[Event::Turn(7), Event::Click, Event::Turn(1), Event::Click]);
    assert_eq!(d.disk.restarts, 1);
    let kept: Vec<_> = d.disk.files.into_iter().collect();
    assert_eq!(kept, [("factory_0".into(), vec![2; 180]), ("factory_2".into(), vec![3; 180])]);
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

/// The original needs a restart after this, and shows later samples at the left until then.
#[test]
fn a_wider_screen_is_right_at_once() {
    let mut d = Device::new(disk([("settings", START.into())]));
    d.open(Screen::Scope);
    // As the Settings screen does.
    d.app.scope.width = 512;
    d.app.scope.pretrigger = 256;
    d.app.scope.mode = Mode::Normal;
    d.app.scope.level_mv = -3000;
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
}
