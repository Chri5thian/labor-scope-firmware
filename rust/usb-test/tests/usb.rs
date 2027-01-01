//! The USB port against a computer that is played here. The recording has all that a computer
//! sent to the original's own code, and what came back.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use usb_device::{
    Result, UsbDirection, UsbError,
    bus::{PollResult, UsbBus, UsbBusAllocator},
    device::{UsbDevice, UsbDeviceBuilder, UsbVidPid},
    endpoint::{EndpointAddress, EndpointType},
};

#[path = "../../scope-firmware/src/usb/serial.rs"]
mod serial;

use serial::Serial;

/// The chip's USB block as the hal shows it.
#[derive(Default)]
struct Wire {
    reset: bool,
    setup: bool,
    address: u8,
    /// Packets that wait, by endpoint address.
    packets: BTreeMap<u8, Vec<u8>>,
    /// What the interrupt is about.
    news: Vec<u8>,
    stalled: Vec<u8>,
}

struct Bus(Arc<Mutex<Wire>>);

impl UsbBus for Bus {
    fn alloc_ep(
        &mut self,
        _: UsbDirection,
        address: Option<EndpointAddress>,
        _: EndpointType,
        _: u16,
        _: u8,
    ) -> Result<EndpointAddress> {
        Ok(address.unwrap())
    }
    fn enable(&mut self) {}
    fn reset(&self) {
        *self.0.lock().unwrap() = Wire::default();
    }
    fn set_device_address(&self, address: u8) {
        self.0.lock().unwrap().address = address;
    }
    fn write(&self, endpoint: EndpointAddress, bytes: &[u8]) -> Result<usize> {
        let mut wire = self.0.lock().unwrap();
        if wire.packets.contains_key(&endpoint.into()) {
            return Err(UsbError::WouldBlock);
        }
        assert!(bytes.len() <= 64);
        wire.packets.insert(endpoint.into(), bytes.into());
        Ok(bytes.len())
    }
    fn read(&self, endpoint: EndpointAddress, bytes: &mut [u8]) -> Result<usize> {
        let mut wire = self.0.lock().unwrap();
        let endpoint = u8::from(endpoint);
        let packet = wire.packets.remove(&endpoint).ok_or(UsbError::WouldBlock)?;
        wire.news.retain(|news| *news != endpoint);
        wire.setup &= endpoint != 0;
        bytes[..packet.len()].copy_from_slice(&packet);
        Ok(packet.len())
    }
    fn set_stalled(&self, endpoint: EndpointAddress, stalled: bool) {
        let mut wire = self.0.lock().unwrap();
        wire.stalled.retain(|other| *other != endpoint.into());
        if stalled {
            wire.stalled.push(endpoint.into());
        }
    }
    fn is_stalled(&self, endpoint: EndpointAddress) -> bool {
        self.0.lock().unwrap().stalled.contains(&endpoint.into())
    }
    fn suspend(&self) {}
    fn resume(&self) {}
    fn poll(&self) -> PollResult {
        let mut wire = self.0.lock().unwrap();
        if wire.reset {
            return PollResult::Reset;
        }
        if wire.news.is_empty() {
            return PollResult::None;
        }
        let ep_setup = wire.setup as u16;
        let bits = |news: &[u8], input| {
            let same = news.iter().filter(|news| (**news >= 0x80) == input);
            same.fold(0, |bits, news| bits | 1 << (news & 15))
        };
        let (ep_in_complete, ep_out) = (bits(&wire.news, true), bits(&wire.news, false));
        wire.news.retain(|news| *news < 0x80);
        PollResult::Data { ep_out: ep_out & !ep_setup, ep_in_complete, ep_setup }
    }
}

thread_local! {
    static RESTARTED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The Scope with the computer at its port.
struct Scope {
    wire: Arc<Mutex<Wire>>,
    device: UsbDevice<'static, Bus>,
    serial: Serial<'static, Bus>,
    main_runs: bool,
    requests: usize,
    asked: bool,
    next: usize,
    reboots: usize,
}

fn trace(part: usize) -> [u8; 768] {
    std::array::from_fn(|i| (((part * 768 + i) * 31) ^ ((part * 768 + i) >> 6)) as u8)
}

fn request(command: u8) -> [u8; 8] {
    [0xEE, 0xFF, 0xC0, 0xA5, 0, 0, command, 0]
}

impl Scope {
    fn new() -> Self {
        let wire = Arc::default();
        let bus = Box::leak(Box::new(UsbBusAllocator::new(Bus(Arc::clone(&wire)))));
        let restart = |endpoint| RESTARTED.with_borrow_mut(|all| all.push(u8::from(endpoint)));
        let serial = Serial::new(bus, 0x9ABC_DEF0_1234_5678, restart);
        let device =
            UsbDeviceBuilder::new(bus, UsbVidPid(0, 0)).max_packet_size_0(64).unwrap().build();
        let (requests, asked, next, reboots) = (0, false, 0, 0);
        Self { wire, device, serial, main_runs: true, requests, asked, next, reboots }
    }

    fn ready() -> Self {
        let mut scope = Self::new();
        assert_eq!(scope.control(&[0, 9, 1, 0, 0, 0, 0, 0], &[]), ["ACK"]);
        scope
    }

    /// The interrupt as in `usb.rs`, then what `main` does.
    fn run(&mut self) {
        for round in 0.. {
            assert!(round < 20, "the interrupt comes back for ever");
            let boot = self.serial.boot;
            let wire = self.wire.lock().unwrap();
            let idle = wire.news.is_empty() && !wire.reset;
            drop(wire);
            if idle {
                break;
            }
            self.device.poll(&mut [&mut self.serial]);
            if self.serial.held {
                self.wire.lock().unwrap().news.retain(|news| *news != 2);
            }
            self.reboots += boot as usize;
        }
        if !self.main_runs {
            return;
        }
        if let Some(bytes) = self.serial.request() {
            self.requests += 1;
            if bytes == request(1) {
                self.next = 0;
            }
            self.asked |= bytes == request(1) || bytes == request(2);
        }
        if self.serial.is_empty() && self.asked && self.next < 8 {
            self.asked = false;
            self.serial.send(&trace(self.next));
            self.next += 1;
        }
    }

    fn bus_reset(&mut self) {
        self.wire.lock().unwrap().reset = true;
        self.run();
    }

    fn take(&mut self, endpoint: u8) -> String {
        let mut wire = self.wire.lock().unwrap();
        if wire.stalled.contains(&endpoint) {
            return "STALL".into();
        }
        let Some(packet) = wire.packets.remove(&endpoint) else { return "NAK".into() };
        wire.news.push(endpoint);
        drop(wire);
        self.run();
        if packet.is_empty() { "-".into() } else { hex(&packet) }
    }

    fn give(&mut self, endpoint: u8, packet: &[u8]) -> String {
        let mut wire = self.wire.lock().unwrap();
        if wire.stalled.contains(&endpoint) {
            return "STALL".into();
        }
        if wire.packets.contains_key(&endpoint) {
            return "NAK".into();
        }
        wire.packets.insert(endpoint, packet.into());
        wire.news.push(endpoint);
        drop(wire);
        self.run();
        "ACK".into()
    }

    fn setup(&mut self, setup: &[u8]) {
        let mut wire = self.wire.lock().unwrap();
        wire.stalled.retain(|endpoint| endpoint & 15 != 0);
        wire.packets.remove(&0x80);
        wire.packets.insert(0, setup.into());
        wire.setup = true;
        wire.news.push(0);
        drop(wire);
        self.run();
    }

    fn control(&mut self, setup: &[u8], data: &[u8]) -> Vec<String> {
        self.setup(setup);
        let mut answers = Vec::new();
        if setup[0] & 0x80 != 0 {
            let wanted = u16::from_le_bytes([setup[6], setup[7]]) as usize;
            let mut got = 0;
            loop {
                let packet = self.take(0x80);
                answers.push(packet.clone());
                if packet == "STALL" || packet == "NAK" {
                    return answers;
                }
                got += packet.len() / 2;
                if packet.len() < 128 || got >= wanted {
                    break;
                }
            }
            answers.push(self.give(0, &[]));
        } else {
            for packet in data.chunks(64) {
                answers.push(self.give(0, packet));
            }
            let status = self.take(0x80);
            answers.push(if status == "-" { "ACK".into() } else { status });
        }
        answers
    }

    fn read(&mut self) -> Vec<String> {
        let mut answers = Vec::new();
        let mut idle = 0;
        while idle < 3 {
            match self.take(0x82).as_str() {
                "NAK" => {
                    idle += 1;
                    self.run();
                }
                packet => {
                    idle = 0;
                    answers.push(packet.into());
                }
            }
        }
        answers
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..][..2], 16).unwrap()).collect()
}

/// A part in packets, and the empty packet at the end.
fn packets(parts: &[usize]) -> Vec<String> {
    let full = parts.iter().flat_map(|part| trace(*part).chunks(64).map(hex).collect::<Vec<_>>());
    full.chain(["-".into()]).collect()
}

#[test]
fn answers_as_the_original() {
    let recording = include_str!("../../scope-core/tests/vectors/usb.txt");
    let mut scope = Scope::new();
    for line in recording.lines() {
        let (sent, expected) = line.split_once(" =").unwrap();
        let sent: Vec<_> = sent.split(' ').collect();
        let answers = match sent[0] {
            "reset" => {
                scope.bus_reset();
                vec![]
            }
            "control" => scope.control(&unhex(sent[1]), &unhex(sent[2])),
            "write" => vec![scope.give(2, &unhex(sent[1]))],
            _ => scope.read(),
        };
        let expected = expected.trim().replace("NONE", "");
        assert_eq!(answers.join(" "), expected, "{}", sent.join(" "));
    }
}

#[test]
fn takes_requests_in_any_pieces() {
    let all = [request(1), request(2), request(2)].concat();
    for a in 0..all.len() {
        for b in a..all.len() {
            let mut scope = Scope::ready();
            let mut got = Vec::new();
            for piece in [&all[..a], &all[a..b], &all[b..]] {
                assert_eq!(scope.give(2, piece), "ACK");
                got.extend(scope.read());
            }
            got.retain(|packet| packet != "-");
            assert_eq!(scope.requests, 3);
            let parts = packets(&[0, 1, 2]);
            // A request that comes in while another waits is the same one, as in the original.
            assert!(parts.starts_with(&got) && got.len() >= 24, "{a} {b}");
        }
    }
}

#[test]
fn finds_a_request_after_stray_bytes() {
    for stray in [&[0x0d][..], &[0xee], &[0xee, 0xff, 0xc0], &[7; 11], &[0xee; 64]] {
        let mut scope = Scope::ready();
        assert_eq!(scope.give(2, stray), "ACK");
        scope.read();
        assert_eq!(scope.give(2, &request(1)), "ACK");
        assert_eq!(scope.read(), packets(&[0]), "{stray:?}");
    }
    // Also when there was no room for all of them.
    let mut scope = Scope::ready();
    scope.main_runs = false;
    while scope.give(2, &[7; 64]) == "ACK" {}
    scope.main_runs = true;
    for _ in 0..50 {
        scope.run();
    }
    assert_eq!(scope.give(2, &request(1)), "ACK");
    assert_eq!(scope.read(), packets(&[0]));
}

#[test]
fn sends_the_next_part_behind_the_first() {
    let mut scope = Scope::ready();
    scope.give(2, &request(1));
    let first = scope.take(0x82);
    scope.give(2, &request(2));
    scope.give(2, &request(2));
    let mut got = vec![first];
    got.extend(scope.read());
    assert_eq!(got, packets(&[0, 1, 2]));
}

#[test]
fn holds_what_it_cannot_take_and_loses_nothing() {
    let mut scope = Scope::ready();
    scope.main_runs = false;
    let packet = [request(1); 8].concat();
    let taken = (0..10).take_while(|_| scope.give(2, &packet) == "ACK").count();
    assert_eq!(taken, 3);
    scope.main_runs = true;
    for _ in 0..50 {
        scope.run();
    }
    assert_eq!(scope.requests, 24);
    scope.read();
    scope.give(2, &request(1));
    assert_eq!(scope.read(), packets(&[0]));
}

#[test]
fn starts_the_boot_program_after_the_answer() {
    for (baud, reboots) in [(1200u32, 1), (115_200, 0), (1201, 0)] {
        let mut scope = Scope::ready();
        let mut line = baud.to_le_bytes().to_vec();
        line.extend([0, 0, 8]);
        scope.setup(&[0x21, 0x20, 0, 0, 0, 0, 7, 0]);
        assert_eq!(scope.give(0, &line), "ACK");
        assert_eq!(scope.reboots, 0);
        assert_eq!(scope.take(0x80), "-");
        assert_eq!(scope.reboots, reboots);
    }
}

#[test]
fn starts_again_with_a_new_configuration() {
    let mut scope = Scope::ready();
    scope.give(2, &request(1));
    scope.give(2, &request(2));
    scope.give(2, &[1, 2, 3]);
    RESTARTED.take();
    scope.control(&[0, 9, 1, 0, 0, 0, 0, 0], &[]);
    assert!(RESTARTED.take().is_empty());
    scope.control(&[0, 9, 0, 0, 0, 0, 0, 0], &[]);
    scope.control(&[0, 9, 1, 0, 0, 0, 0, 0], &[]);
    assert_eq!(RESTARTED.take(), [0x81, 0x02, 0x82, 0x81, 0x02, 0x82]);
    // One packet was in the endpoint already.
    assert_eq!(scope.read(), [hex(&trace(0)[..64])]);
    scope.give(2, &request(1));
    assert_eq!(scope.read(), packets(&[0]));
    scope.control(&[2, 1, 0, 0, 0x82, 0, 0, 0], &[]);
    assert_eq!(RESTARTED.take(), [0x82]);
}

#[test]
fn forgets_all_at_a_reset_and_a_new_configuration() {
    for reset in [true, false] {
        let mut scope = Scope::ready();
        scope.give(2, &request(1));
        scope.main_runs = false;
        while scope.give(2, &[request(1); 8].concat()) == "ACK" {}
        if reset {
            scope.bus_reset();
        } else {
            scope.control(&[0, 9, 0, 0, 0, 0, 0, 0], &[]);
        }
        scope.main_runs = true;
        scope.requests = 0;
        scope.run();
        scope.control(&[0, 9, 1, 0, 0, 0, 0, 0], &[]);
        assert_eq!(scope.read().len(), !reset as usize);
        assert_eq!(scope.requests, 0);
        assert_eq!(scope.give(2, &request(1)), "ACK");
        assert_eq!(scope.read(), packets(&[0]));
    }
}

#[test]
fn sends_nothing_before_the_configuration() {
    let mut scope = Scope::new();
    for reset in [false, true] {
        if reset {
            scope.control(&[0, 9, 1, 0, 0, 0, 0, 0], &[]);
            scope.bus_reset();
        }
        scope.serial.send(&trace(0));
        assert_eq!(scope.take(0x82), "NAK");
    }
}

/// The hal clears all bits of sent packets, also of one that goes after it has read them.
#[test]
fn goes_on_when_the_hal_misses_a_packet() {
    let mut scope = Scope::ready();
    scope.give(2, &request(1));
    let mut got = Vec::new();
    for _ in 0..13 {
        got.push(hex(&scope.wire.lock().unwrap().packets.remove(&0x82).unwrap()));
        scope.run();
    }
    got[12] = "-".into();
    assert_eq!(got, packets(&[0]));
}
