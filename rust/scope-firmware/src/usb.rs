//! The USB port: a serial port for the program on the computer.

use core::cell::RefCell;
use critical_section::{Mutex, RawRestoreState};
use rp235x_hal::{
    clocks::UsbClock,
    pac::{self, interrupt},
    rom_data,
    usb::UsbBus,
};
use usb_device::{
    bus::UsbBusAllocator,
    device::{UsbDevice, UsbDeviceBuilder, UsbVidPid},
    endpoint::EndpointAddress,
};

mod serial;

use serial::Serial;

/// The hal's own locks stop all interrupts, and too long for the samples. These let priority 0
/// through, which is the sample interrupt only. So that one must not use a lock.
struct Lock;
critical_section::set_impl!(Lock);

// SAFETY: the program runs on one core, and nothing with priority 0 uses a lock.
unsafe impl critical_section::Impl for Lock {
    unsafe fn acquire() -> RawRestoreState {
        let before = cortex_m::register::basepri::read();
        cortex_m::register::basepri_max::write(0x10);
        before
    }

    unsafe fn release(before: RawRestoreState) {
        // SAFETY: the value from `acquire`.
        unsafe { cortex_m::register::basepri::write(before) };
    }
}

struct Port {
    device: UsbDevice<'static, UsbBus>,
    serial: Serial<'static, UsbBus>,
}

static PORT: Mutex<RefCell<Option<Port>>> = Mutex::new(RefCell::new(None));

pub struct Usb;

impl Usb {
    pub fn start(
        usb: pac::USB,
        dpram: pac::USB_DPRAM,
        clock: UsbClock,
        resets: &mut pac::RESETS,
    ) -> Self {
        let bus = UsbBusAllocator::new(UsbBus::new(usb, dpram, clock, true, resets));
        let bus = cortex_m::singleton!(: UsbBusAllocator<UsbBus> = bus).unwrap();
        let chip = rom_data::sys_info_api::chip_info().ok().flatten();
        let id = chip.map_or(0, |chip| (chip.wafer_id as u64) << 32 | chip.device_id as u64);
        let serial = Serial::new(bus, id, restart);
        // `Serial` answers with its own descriptors, so the numbers here are not used.
        let device = UsbDeviceBuilder::new(bus, UsbVidPid(0x381A, 0x1002))
            .max_packet_size_0(64)
            .unwrap()
            .build();
        critical_section::with(|cs| PORT.borrow_ref_mut(cs).replace(Port { device, serial }));
        // SAFETY: the handler finds the port ready.
        unsafe {
            let mut core = cortex_m::Peripherals::steal();
            core.NVIC.set_priority(pac::Interrupt::USBCTRL_IRQ, 0x80);
            cortex_m::peripheral::NVIC::unmask(pac::Interrupt::USBCTRL_IRQ);
        }
        Self
    }

    /// The next 8 bytes, once there are as many.
    pub fn request(&mut self) -> Option<[u8; 8]> {
        with_serial(Serial::request)
    }

    /// Nothing waits to be sent.
    pub fn is_empty(&self) -> bool {
        with_serial(Serial::is_empty)
    }

    pub fn send(&mut self, bytes: &[u8; 768]) {
        with_serial(|serial| serial.send(bytes));
    }
}

fn with_serial<T>(f: impl FnOnce(&mut Serial<'static, UsbBus>) -> T) -> T {
    critical_section::with(|cs| f(&mut PORT.borrow_ref_mut(cs).as_mut().unwrap().serial))
}

/// A packet that waits becomes number 0, otherwise the next one. The hal has nothing for this.
fn restart(endpoint: EndpointAddress) {
    // SAFETY: called with the lock held, and the computer does not use the endpoint meanwhile.
    let dpram = unsafe { pac::USB_DPRAM::steal() };
    dpram
        .ep_buffer_control(endpoint.index() * 2 + endpoint.is_out() as usize)
        .modify(|r, w| w.pid_0().bit(r.available_0().bit_is_clear()));
}

#[interrupt]
fn USBCTRL_IRQ() {
    critical_section::with(|cs| {
        let mut port = PORT.borrow_ref_mut(cs);
        let Port { device, serial } = port.as_mut().unwrap();
        // SAFETY: the bus has the registers, but the lock is held.
        let usb = unsafe { pac::USB::steal() };
        let control_data = usb.ints().read().setup_req().bit_is_clear()
            && usb.buff_status().read().ep0_out().bit_is_set();
        // The answer to the request has gone out, as this is the next event.
        let boot = serial.boot;
        device.poll(&mut [serial]);
        // These packets stay unread, and their interrupt would come back for ever.
        let done = (control_data as u32) << 1 | (serial.held as u32) << 5;
        // SAFETY: a 1 clears the bit.
        usb.buff_status().write(|w| unsafe { w.bits(done) });
        if boot {
            // To the start-up program in 10 ms, with its drive and without a light.
            rom_data::reboot(0x102, 10, 0, u32::MAX);
        }
    });
}
