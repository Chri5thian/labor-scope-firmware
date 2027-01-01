//! The USB serial port with the descriptors of the original.

use core::array::from_fn;
use heapless::Deque;
use usb_device::{
    bus::{UsbBus, UsbBusAllocator},
    class::{ControlIn, ControlOut, UsbClass},
    control::{Recipient, Request, RequestType},
    endpoint::{EndpointAddress, EndpointIn, EndpointOut, EndpointType},
};

const DEVICE: [u8; 18] = [
    18, 1, 0x00, 0x02, 0xEF, 2, 1, 64, // USB 2.0, consists of functions
    0x1A, 0x38, 0x02, 0x10, 0x00, 0x01, // vendor, product, version 1.0
    1, 2, 3, 1, // strings, one configuration
];

#[rustfmt::skip]
const CONFIGURATION: [u8; 75] = [
    9, 2, 75, 0, 2, 1, 0, 0x80, 50, // 2 interfaces, 100 mA
    8, 11, 0, 2, 2, 2, 0, 0, // both are one serial port
    9, 4, 0, 0, 1, 2, 2, 0, 4, // control
    5, 0x24, 0, 0x20, 1, // serial port 1.2
    5, 0x24, 1, 0, 1,
    4, 0x24, 2, 6,
    5, 0x24, 6, 0, 1,
    7, 5, 0x81, 3, 8, 0, 16,
    9, 4, 1, 0, 2, 10, 0, 0, 0, // data
    7, 5, 0x02, 2, 64, 0, 0,
    7, 5, 0x82, 2, 64, 0, 0,
];

const PACKET: usize = 64;
/// What `send` gets at a time.
const PART: usize = 768;
/// Each request starts with this.
const START: [u8; 4] = [0xee, 0xff, 0xc0, 0xa5];

pub struct Serial<'a, B: UsbBus> {
    _notify: EndpointIn<'a, B>,
    output: EndpointOut<'a, B>,
    input: EndpointIn<'a, B>,
    /// Makes an endpoint count its packets from 0 again.
    restart: fn(EndpointAddress),
    id: [u8; 16],
    configured: bool,
    line_coding: [u8; 7],
    received: Deque<u8, { 2 * PACKET }>,
    /// A packet waits in the endpoint, as there is no room for it.
    pub held: bool,
    queue: Deque<[u8; PART], 2>,
    /// So much of the first part has gone.
    sent: usize,
    /// The last packet was full.
    full: bool,
    /// The computer asked for the start-up program with 1200 baud.
    pub boot: bool,
}

impl<'a, B: UsbBus> Serial<'a, B> {
    pub fn new(alloc: &'a UsbBusAllocator<B>, id: u64, restart: fn(EndpointAddress)) -> Self {
        let bulk = EndpointType::Bulk;
        Self {
            _notify: alloc.alloc(Some(0x81.into()), EndpointType::Interrupt, 8, 16).unwrap(),
            output: alloc.alloc(Some(0x02.into()), bulk, PACKET as u16, 0).unwrap(),
            input: alloc.alloc(Some(0x82.into()), bulk, PACKET as u16, 0).unwrap(),
            restart,
            id: from_fn(|i| b"0123456789ABCDEF"[(id >> (60 - 4 * i)) as usize & 15]),
            configured: false,
            line_coding: [0x00, 0xC2, 0x01, 0x00, 0, 0, 8],
            received: Deque::new(),
            held: false,
            queue: Deque::new(),
            sent: 0,
            full: false,
            boot: false,
        }
    }

    /// The next 8 bytes from the start of a request, once there are as many.
    pub fn request(&mut self) -> Option<[u8; 8]> {
        // Bytes of another program must not shift all requests after them.
        while self.received.iter().zip(&START).any(|(byte, start)| byte != start) {
            self.received.pop_front();
        }
        if self.received.len() < 8 {
            if self.held {
                self.receive();
            }
            return None;
        }
        let request = from_fn(|_| self.received.pop_front().unwrap());
        self.receive();
        Some(request)
    }

    /// Nothing waits behind the part that is on its way to the computer.
    pub fn is_empty(&mut self) -> bool {
        // The hal can miss that a packet has gone when another event comes at the same time.
        self.transmit();
        self.queue.len() < 2
    }

    pub fn send(&mut self, part: &[u8; PART]) {
        self.queue.push_back(*part).ok();
        self.transmit();
    }

    fn receive(&mut self) {
        self.held = self.received.len() > PACKET;
        let mut packet = [0; PACKET];
        if !self.held
            && let Ok(len) = self.output.read(&mut packet)
        {
            self.received.extend(&packet[..len]);
        }
    }

    fn transmit(&mut self) {
        let packet = self.queue.front().map_or(&[][..], |part| &part[self.sent..][..PACKET]);
        // A full packet means that more comes, so an empty one must follow the last.
        if !self.configured || packet.is_empty() && !self.full {
            return;
        }
        if self.input.write(packet).is_ok() {
            self.full = !packet.is_empty();
            self.sent += packet.len();
            if self.sent == PART {
                self.sent = 0;
                self.queue.pop_front();
            }
        }
    }

    fn clear(&mut self) {
        self.received.clear();
        self.receive(); // a packet that waits is old too
        self.received.clear();
        self.queue.clear();
        self.sent = 0;
        self.full = false;
    }
}

impl<B: UsbBus> UsbClass<B> for Serial<'_, B> {
    fn reset(&mut self) {
        self.configured = false;
        self.clear();
    }

    fn endpoint_out(&mut self, _: EndpointAddress) {
        self.receive();
    }

    fn endpoint_in_complete(&mut self, _: EndpointAddress) {
        self.transmit();
    }

    fn control_in(&mut self, transfer: ControlIn<B>) {
        let request = *transfer.request();
        let done = match (request.request_type, request.recipient, request.request) {
            (RequestType::Standard, Recipient::Device, Request::GET_DESCRIPTOR) => {
                let text: &[u8] = match request.descriptor_type_index() {
                    (1, _) => return transfer.accept_with_static(&DEVICE).unwrap_or(()),
                    (2, _) => return transfer.accept_with_static(&CONFIGURATION).unwrap_or(()),
                    (3, 0) => return transfer.accept_with_static(&[4, 3, 9, 4]).unwrap_or(()),
                    (3, 1) => b"Erica Synths",
                    (3, 2) => b"EDU Labor Scope",
                    (3, 3) => &self.id,
                    (3, 4) => b"EDU Scope CDC",
                    _ => return transfer.reject().unwrap_or(()),
                };
                transfer.accept(|out| {
                    let len = 2 + 2 * text.len();
                    out[..len].fill(0);
                    out[0] = len as u8;
                    out[1] = 3;
                    for (to, from) in out[2..len].iter_mut().step_by(2).zip(text) {
                        *to = *from;
                    }
                    Ok(len)
                })
            }
            // GET_LINE_CODING
            (RequestType::Class, _, 0x21) if request.index == 0 => {
                transfer.accept_with(&self.line_coding)
            }
            _ => Ok(()),
        };
        done.ok();
    }

    fn control_out(&mut self, transfer: ControlOut<B>) {
        let request = *transfer.request();
        match (request.request_type, request.recipient, request.request) {
            // SET_LINE_CODING
            (RequestType::Class, _, 0x20) if request.index == 0 => {
                for (to, from) in self.line_coding.iter_mut().zip(transfer.data()) {
                    *to = *from;
                }
                self.boot = self.line_coding[..4] == 1200u32.to_le_bytes();
                transfer.accept().ok();
            }
            // SET_CONTROL_LINE_STATE and SEND_BREAK change nothing.
            (RequestType::Class, _, 0x22 | 0x23) if request.index == 0 => {
                transfer.accept().ok();
            }
            // The device answers the next two itself, but does not tell the bus to restart.
            (RequestType::Standard, Recipient::Device, Request::SET_CONFIGURATION)
                if request.value <= 1 && self.configured != (request.value == 1) =>
            {
                self.configured = request.value == 1;
                self.clear();
                for endpoint in [0x81, 0x02, 0x82] {
                    (self.restart)(endpoint.into());
                }
            }
            (RequestType::Standard, Recipient::Endpoint, Request::CLEAR_FEATURE)
                if request.value == Request::FEATURE_ENDPOINT_HALT =>
            {
                (self.restart)((request.index as u8).into());
            }
            _ => {}
        }
    }
}
