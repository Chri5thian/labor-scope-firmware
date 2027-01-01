//! Knob and button.

use core::cell::RefCell;

use cortex_m::peripheral::NVIC;
use critical_section::Mutex;
use rp235x_hal::pac::{self, Interrupt, interrupt};
use scope_core::{menu::Event, panel::Panel};

use crate::board;

const BUTTON: usize = 11;
/// The knob's pins, with their bits for both edges in the second register for pins 8 to 15.
const B: usize = 14;
const A: usize = 15;
const EDGES: [u32; 2] = [0xc << 24, 0xc << 28];

static PANEL: Mutex<RefCell<Panel>> = Mutex::new(RefCell::new(Panel::new()));

pub fn start() {
    for pin in [A, B, BUTTON] {
        // The pull-downs of the chip stay on, as in the original. The board pulls up.
        board::pin(pin, 5);
    }
    // SAFETY: nothing else uses these registers of the pins and alarm 3, and the interrupts are
    // still off. Their handlers only need statics that are ready.
    unsafe {
        let io = &*pac::IO_BANK0::PTR;
        io.intr(1).write(|w| w.bits(EDGES[0] | EDGES[1]));
        io.proc0_inte(1).write(|w| w.bits(EDGES[0] | EDGES[1]));
        let timer = &*pac::TIMER0::PTR;
        timer.inte().modify(|_, w| w.alarm_3().set_bit());
        timer.alarm3().write(|w| w.bits(board::micros().wrapping_add(2000)));
        for interrupt in [Interrupt::IO_IRQ_BANK0, Interrupt::TIMER0_IRQ_3] {
            cortex_m::Peripherals::steal().NVIC.set_priority(interrupt, 0x80);
            NVIC::unmask(interrupt);
        }
    }
}

/// What happened since the last call, in the order of the original. `None` is the button going
/// down or up.
pub fn events() -> impl Iterator<Item = Option<Event>> {
    critical_section::with(|cs| PANEL.borrow_ref_mut(cs).events())
}

fn is_high(pin: usize) -> bool {
    // SAFETY: only reads the levels of the pins.
    unsafe { (*pac::SIO::PTR).gpio_in().read().bits() >> pin & 1 != 0 }
}

#[interrupt]
fn IO_IRQ_BANK0() {
    // SAFETY: after the start only this uses these registers.
    let io = unsafe { &*pac::IO_BANK0::PTR };
    let changed = io.proc0_ints(1).read().bits();
    // Once for each pin that changed, so twice when both did: the decoder needs that.
    for edges in EDGES.map(|edges| edges & changed).into_iter().filter(|&edges| edges != 0) {
        // SAFETY: clears only what is handled now.
        io.intr(1).write(|w| unsafe { w.bits(edges) });
        critical_section::with(|cs| PANEL.borrow_ref_mut(cs).knob(is_high(A), is_high(B)));
    }
}

/// Every 2 ms from start to start. While a file is written the interrupts are off. What was missed
/// then is made up for at once, as in the original.
#[interrupt]
fn TIMER0_IRQ_3() {
    // SAFETY: after the start only this uses the alarm.
    let timer = unsafe { &*pac::TIMER0::PTR };
    loop {
        timer.intr().write(|w| w.alarm_3().clear_bit_by_one());
        let due = timer.alarm3().read().bits();
        if (board::micros().wrapping_sub(due) as i32) < 0 {
            return;
        }
        let (up, time) = (is_high(BUTTON), board::millis());
        critical_section::with(|cs| PANEL.borrow_ref_mut(cs).button(up, time));
        // SAFETY: any time is valid.
        timer.alarm3().write(|w| unsafe { w.bits(due.wrapping_add(2000)) });
    }
}
