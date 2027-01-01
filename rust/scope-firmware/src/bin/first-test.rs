//! The very first test on the real Scope: clocks, display and LEDs. It shows a frame at the edges
//! of the screen, a different mark in each corner, and every second the other LED. After 5 seconds
//! it also tells the version of the board and whether it can read the calibration from the factory.
#![no_std]
#![no_main]

use panic_halt as _;
use scope_core::{
    assets::{SMALL, TITLE},
    canvas::{Align, Canvas, Rect},
};

#[allow(dead_code, reason = "only for the files")]
#[path = "../adc.rs"]
mod adc;
#[path = "../board.rs"]
mod board;
#[allow(dead_code, reason = "the contrast stays as it is")]
#[path = "../display.rs"]
mod display;
#[allow(dead_code, reason = "only looks for the files")]
#[path = "../ram_files.rs"]
mod files;
#[path = "../leds.rs"]
mod leds;

#[rp235x_hal::entry]
fn main() -> ! {
    let (p, _) = board::start();
    let mut leds = leds::Leds::start(p.PWM);
    let mut display = display::Display::start(p.SPI0, &p.RESETS);

    let mut c = Canvas::new();
    c.rect(Rect::new(0, 0, 128, 64), true);
    for (i, (x, y)) in [(4, 4), (114, 4), (4, 50), (114, 50)].into_iter().enumerate() {
        c.text(x, y, &[b'1' + i as u8], &TITLE, true, Align::Left);
    }
    c.text(64, 8, b"Labor Scope", &TITLE, true, Align::Center);
    c.text(64, 24, b"first test", &SMALL, true, Align::Center);

    let mut told = false;
    loop {
        // Not before the picture was there for a while, in case this goes wrong.
        if !told && board::millis() > 5000 {
            told = true;
            let found = match files::find() {
                None => b"no files".as_slice(),
                Some(mut files) => {
                    let mut has = |name| files.read(name, &mut [0; 180]);
                    if has("factory_0") && has("factory_1") && has("factory_2") {
                        b"calibration found".as_slice()
                    } else {
                        b"no calibration"
                    }
                }
            };
            c.text(64, 34, &[b'v', b'0' + board::revision()], &SMALL, true, Align::Center);
            c.text(64, 44, found, &SMALL, true, Align::Center);
        }
        let (a, b) = if (board::millis() / 1000).is_multiple_of(2) { (255, 0) } else { (0, 255) };
        leds.set(a, b);
        display.send(&c.pixels);
    }
}
