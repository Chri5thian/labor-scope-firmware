//! The Labor Scope's program on its own chip. All behaviour is in `scope-core`, this is the
//! hardware around it.
#![no_std]
#![no_main]

use panic_halt as _;
use scope_core::{Frame, app::App};

mod adc;
mod board;
mod display;
#[cfg_attr(feature = "ram", path = "ram_files.rs")]
mod files;
mod leds;
mod panel;
mod uart;
mod usb;

/// Too large for the stack.
#[cfg_attr(feature = "ram", unsafe(link_section = ".app"))]
static mut APP: App = App::new();

/// For a recording, until the computer fetches it: 0.7 seconds. There is little room when the
/// program itself is in RAM too.
const KEPT: usize = if cfg!(feature = "ram") { 512 } else { 32_768 };
static mut RECORDING: [Frame; KEPT] = [[0; _]; _];

#[rp235x_hal::entry]
fn main() -> ! {
    let app = &raw mut APP;
    // SAFETY: only here, and this runs once.
    let app = unsafe { &mut *app };
    let recording = &raw mut RECORDING;
    // SAFETY: as above.
    app.stream.use_memory(unsafe { &mut *recording });

    let (mut p, usb_clock) = board::start();
    panel::start();
    let (adc, mut samples) = adc::new(p.ADC, &p.RESETS);
    let mut leds = leds::Leds::start(p.PWM);
    let mut display = display::Display::start(p.SPI0, &p.RESETS);
    let mut uart = uart::Uart::start(p.UART1, &p.RESETS);
    let board = board::revision();
    let mut files = files::Flash::mount(adc);
    app.start(&mut files, board, board::millis());
    app.find_states(&mut files);
    files.adc.start();
    let mut usb = usb::Usb::start(p.USB, p.USB_DPRAM, usb_clock, &mut p.RESETS);

    let (mut last_frame, mut frame_done) = (0, 0);
    loop {
        // A request waits while there is no room for its answer, so that none gets lost.
        if usb.is_empty() {
            if let Some(request) = usb.request() {
                app.usb_request(&request, &mut files, board::millis());
            }
            if let Some(part) = app.usb_part() {
                usb.send(&part);
            }
        }

        // The original handles each sample in the interrupt, so before what comes now.
        take(app, &mut samples);
        app.update();

        let time = board::millis();
        for event in panel::events() {
            app.event(event, &mut files, time);
        }

        let time = board::millis();
        // New: between two slow frames a recording needs time to go to the computer.
        let busy = app.stream.is_on() && time.wrapping_sub(frame_done) < 15;
        if time.wrapping_sub(last_frame) > 10 && !busy {
            last_frame = time;
            let out = app.frame(&mut files, time);
            if let Some((a, b)) = out.leds {
                leds.set(a, b);
            }
            if let Some(contrast) = out.contrast {
                display.contrast(contrast);
            }
            display.send(&app.canvas.pixels);
            frame_done = board::millis();
        }

        // The service program asks for averages.
        take(app, &mut samples);
        while let Some(byte) = uart.read() {
            app.serial(byte, &mut files, |reply| uart.send(reply));
        }
    }
}

fn take(app: &mut App, samples: &mut adc::Samples) {
    while let Some(raw) = samples.dequeue() {
        if raw == adc::GAP { app.stream.gap() } else { app.sample(raw) }
    }
}
