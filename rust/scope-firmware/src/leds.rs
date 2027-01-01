//! The two LEDs, on pins 12 and 13.

use rp235x_hal::pac;

use crate::board;

pub struct Leds(pac::PWM);

impl Leds {
    pub fn start(pwm: pac::PWM) -> Self {
        let both = pwm.ch(6);
        // SAFETY: all values fit.
        unsafe {
            both.div().write(|w| w.int().bits(4));
            both.top().write(|w| w.bits(255));
        }
        both.csr().write(|w| w.en().set_bit());
        for pin in [12, 13] {
            board::pin(pin, 4);
        }
        Self(pwm)
    }

    pub fn set(&mut self, a: u8, b: u8) {
        // SAFETY: any brightness is valid.
        self.0.ch(6).cc().write(|w| unsafe { w.a().bits(a.into()).b().bits(b.into()) });
    }
}
