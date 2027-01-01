//! The three inputs, 48048 times a second.

use core::sync::atomic::{AtomicBool, Ordering};

use crate::board;
use cortex_m::peripheral::NVIC;
use heapless::spsc::{Consumer, Producer, Queue};
use pac::interrupt;
use rp235x_hal::pac;

/// Must hold all samples that come in during the longest frame: a spectrum of 4096 samples in
/// decibels. From counted instructions that is 16 ms, or 750 samples, and with a slow flash 1100.
pub const WAITING: usize = 2048;
pub type Samples = Consumer<'static, [u16; 3]>;

/// DMA channel 0 copies each three values to here.
static mut LATEST: [u16; 3] = [0; 3];
static mut QUEUE: Option<Producer<'static, [u16; 3]>> = None;
static MISSED: AtomicBool = AtomicBool::new(false);
/// In the queue where samples are missing. The ADC itself has 12 bits.
pub const GAP: [u16; 3] = [u16::MAX; 3];

pub struct Adc {
    adc: pac::ADC,
    running: bool,
}

pub fn new(adc: pac::ADC, resets: &pac::RESETS) -> (Adc, Samples) {
    static mut MEMORY: Queue<[u16; 3], WAITING> = Queue::new();

    for pin in 26..=28 {
        board::pin(pin, 0x1f);
        // SAFETY: Only the main program sets pins.
        let pads = unsafe { &*pac::PADS_BANK0::ptr() };
        pads.gpio(pin).modify(|_, w| w.pue().clear_bit().pde().clear_bit().ie().clear_bit());
    }

    resets.reset().modify(|_, w| w.adc().set_bit());
    resets.reset().modify(|_, w| w.adc().clear_bit());
    while resets.reset_done().read().adc().bit_is_clear() {}
    adc.cs().write(|w| w.en().set_bit());
    while adc.cs().read().ready().bit_is_clear() {}

    // SAFETY: These are the values of the original. The interrupt that uses the queue starts last,
    // and this runs once because there is one `pac::ADC`.
    unsafe {
        adc.cs().modify(|_, w| w.rrobin().bits(0b111));
        adc.fcs().write(|w| w.en().set_bit().dreq_en().set_bit().thresh().bits(1));
        // 333 steps of 48 MHz for each value.
        adc.div().write(|w| w.int().bits(332));

        let ch = dma().ch(0);
        ch.ch_read_addr().write(|w| w.bits(adc.fifo().as_ptr() as u32));
        ch.ch_write_addr().write(|w| w.bits(&raw const LATEST as u32));
        ch.ch_trans_count().write(|w| w.bits(3));
        // On, 16 bits, next place for each write, waits for the ADC, starts no other channel.
        ch.ch_al1_ctrl().write(|w| w.bits(0x60_0045));
        dma().inte2().modify(|r, w| w.bits(r.bits() | 1));

        let memory = &raw mut MEMORY;
        let (producer, samples) = (*memory).split();
        QUEUE = Some(producer);
        let irq = pac::Interrupt::DMA_IRQ_2;
        cortex_m::Peripherals::steal().NVIC.set_priority(irq, 0);
        NVIC::unpend(irq);
        NVIC::unmask(irq);
        (Adc { adc, running: false }, samples)
    }
}

impl Adc {
    /// Does nothing if it runs already.
    pub fn start(&mut self) {
        if self.running {
            return;
        }
        while self.adc.cs().read().ready().bit_is_clear() {}
        while self.adc.fcs().read().empty().bit_is_clear() {
            self.adc.fifo().read();
        }
        next();
        // SAFETY: Input 0 is the first of the three.
        self.adc.cs().modify(|_, w| unsafe { w.ainsel().bits(0) });
        self.adc.cs().modify(|_, w| w.start_many().set_bit());
        self.running = true;
    }

    /// Returns whether it ran. What is in the queue stays there.
    fn stop(&mut self) -> bool {
        if !self.running {
            return false;
        }
        self.adc.cs().modify(|_, w| w.start_many().clear_bit());
        // The original leaves the interrupt on. If the last value comes in right now, that starts
        // the channel again, and then the original waits here forever.
        let irq = pac::Interrupt::DMA_IRQ_2;
        NVIC::mask(irq);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        // SAFETY: Bit 0 is the channel of this module. The interrupt was on before.
        unsafe {
            dma().chan_abort().write(|w| w.bits(1));
            while dma().ch(0).ch_ctrl_trig().read().busy().bit_is_set() {}
            dma().ints2().write(|w| w.bits(1));
            NVIC::unpend(irq);
            NVIC::unmask(irq);
        }
        self.running = false;
        true
    }

    /// Does not sample for as long as `act` takes.
    pub fn paused<T>(&mut self, act: impl FnOnce() -> T) -> T {
        let ran = self.stop();
        let result = act();
        if ran {
            MISSED.store(true, Ordering::Relaxed);
            self.start();
        }
        result
    }
}

#[inline(always)]
fn dma() -> &'static pac::dma::RegisterBlock {
    // SAFETY: This module uses only channel 0 and interrupt 2, and no other part does.
    unsafe { &*pac::DMA::ptr() }
}

/// Lets the DMA wait for the next three values.
#[inline(always)]
fn next() {
    // SAFETY: The channel writes three values, there is room for three.
    dma().ch(0).ch_al2_write_addr_trig().write(|w| unsafe { w.bits(&raw const LATEST as u32) });
}

/// Runs from memory, as waiting for the flash could take longer than a value does.
#[interrupt]
#[unsafe(link_section = ".data.DMA_IRQ_2")]
fn DMA_IRQ_2() {
    if dma().ints2().read().bits() & 1 == 0 {
        return;
    }
    // SAFETY: Only this interrupt uses the queue's end, and the DMA has written the values.
    unsafe {
        // The original reads after `next()`. If something holds up this interrupt for more than
        // 6.9 us, its first value is then already the one of the next three.
        let raw = (&raw const LATEST).read_volatile();
        dma().ints2().write(|w| w.bits(1));
        next();
        let queue = &raw mut QUEUE;
        if let Some(queue) = &mut *queue {
            // A full queue means that the program is far behind: the newest values are lost.
            if MISSED.load(Ordering::Relaxed) {
                if queue.enqueue(GAP).is_err() {
                    return;
                }
                MISSED.store(false, Ordering::Relaxed);
            }
            if queue.enqueue(raw).is_err() {
                MISSED.store(true, Ordering::Relaxed);
            }
        }
    }
}
