//! The display: 128 x 64 pixels behind SPI, in 8 pages of 8 rows. Each byte is 8 pixels of a column.

use core::{
    hint::spin_loop,
    sync::atomic::{AtomicU8, Ordering, fence},
};

use cortex_m::peripheral::NVIC;
use rp235x_hal::pac::{self, Interrupt, interrupt};

use crate::board;

// Pins, as bits.
const RESET: u32 = 1 << 4;
const SELECT: u32 = 1 << 5;
/// High for pixels, low for commands.
const DATA: u32 = 1 << 6;

// DMA channels.
const SEND: usize = 1;
/// What the display seems to answer is thrown away, but when it is in, all is sent.
const RECEIVE: usize = 2;

const SETUP: [u8; 25] = [
    0xb0, 0x10, 0x00, // page and column
    0xa4, // show the memory
    0xd5, 0x80, // clock
    0xa8, 0x3f, // 64 rows
    0xd3, 0x00, 0x40, // no offset, first row at the top
    0xad, 0x8a, // converter off
    0xa1, 0xc8, // mirrored both ways
    0xda, 0x12, // pins of the rows
    0x81, 0x80, // contrast
    0xd9, 0x22, // precharge
    0xdb, 0x35, // level of the rows
    0xa6, // not inverted
    ON,
];
const ON: u8 = 0xaf;

/// The display has 132 columns, the first two cannot be seen.
fn select_page(page: usize) -> [u8; 3] {
    [0xb0 | page as u8, 2, 0x10]
}

/// The picture on its way, each page after its command, so that the program can draw meanwhile.
/// It must be in RAM: flash cannot be read while a file is written.
static mut PICTURE: [[u8; 3 + 128]; 8] = [[0; _]; 8];
static mut ANSWER: u8 = 0;

/// The part of the picture that goes next: the command and the pixels of each page.
static NEXT: AtomicU8 = AtomicU8::new(IDLE);
const PARTS: u8 = 16;
/// The last part has arrived.
const IDLE: u8 = PARTS + 1;

fn set(pins: u32, high: bool) {
    // SAFETY: changes only the given pins, and only this file uses them.
    unsafe {
        let sio = &*pac::SIO::PTR;
        if high {
            sio.gpio_out_set().write(|w| w.bits(pins));
        } else {
            sio.gpio_out_clr().write(|w| w.bits(pins));
        }
    }
}

fn wait(ms: u32) {
    let start = board::micros();
    while board::micros().wrapping_sub(start) < 1000 * ms {}
}

pub struct Display(pac::SPI0);

impl Display {
    /// Resets, sets up and clears the display.
    pub fn start(spi: pac::SPI0, resets: &pac::RESETS) -> Self {
        set(SELECT, true);
        set(RESET | DATA, false);
        // SAFETY: only this file uses these pins.
        unsafe { (*pac::SIO::PTR).gpio_oe_set().write(|w| w.bits(RESET | SELECT | DATA)) };
        for (pin, select) in [(6, 5), (4, 5), (3, 1), (2, 1), (5, 5)] {
            board::pin(pin, select);
        }

        resets.reset().modify(|_, w| w.spi0().set_bit());
        resets.reset().modify(|_, w| w.spi0().clear_bit());
        while resets.reset_done().read().spi0().bit_is_clear() {}
        // 150 MHz / 2 / 8 = 9.375 MHz. The clock rests high and the second edge counts.
        // SAFETY: all values are valid.
        unsafe {
            spi.sspcpsr().write(|w| w.cpsdvsr().bits(2));
            spi.sspcr0().write(|w| w.scr().bits(7).sph().set_bit().spo().set_bit().dss().bits(7));
        }
        spi.sspdmacr().write(|w| w.txdmae().set_bit().rxdmae().set_bit());
        spi.sspcr1().write(|w| w.sse().set_bit());

        let data = spi.sspdr().as_ptr() as u32;
        // SAFETY: only this file uses these two channels, and their interrupt is still off. The
        // handler only needs statics that are ready.
        unsafe {
            let dma = &*pac::DMA::PTR;
            // A channel that chains to itself does not chain.
            dma.ch(SEND).ch_al1_ctrl().write(|w| {
                w.treq_sel().spi0_tx().chain_to().bits(SEND as u8).incr_read().set_bit();
                w.en().set_bit()
            });
            dma.ch(SEND).ch_write_addr().write(|w| w.bits(data));
            dma.ch(RECEIVE)
                .ch_al1_ctrl()
                .write(|w| w.treq_sel().spi0_rx().chain_to().bits(RECEIVE as u8).en().set_bit());
            dma.ch(RECEIVE).ch_read_addr().write(|w| w.bits(data));
            dma.ch(RECEIVE).ch_write_addr().write(|w| w.bits(&raw mut ANSWER as u32));
            dma.inte0().modify(|r, w| w.bits(r.bits() | 1 << RECEIVE));
            cortex_m::Peripherals::steal().NVIC.set_priority(Interrupt::DMA_IRQ_0, 0x80);
            NVIC::unmask(Interrupt::DMA_IRQ_0);
        }

        let mut display = Self(spi);
        wait(1);
        set(RESET, true);
        wait(1 + 10);
        display.write(false, &SETUP);
        display.clear();
        display.write(false, &[ON]);
        display.clear();
        display
    }

    /// Waits for the last picture first.
    pub fn contrast(&mut self, value: u8) {
        while NEXT.load(Ordering::Acquire) != IDLE {
            spin_loop();
        }
        self.write(false, &[0x81, value]);
    }

    /// Starts sending and returns. Drops the picture if the last one is still on its way.
    pub fn send(&mut self, pixels: &[u8; 1024]) {
        if NEXT.load(Ordering::Acquire) != IDLE {
            return;
        }
        let picture = &raw mut PICTURE;
        // SAFETY: nothing is on its way, so nothing else uses it.
        let pages = unsafe { &mut *picture }.iter_mut().zip(pixels.as_chunks::<128>().0);
        for (i, (page, pixels)) in pages.enumerate() {
            page[..3].copy_from_slice(&select_page(i));
            page[3..].copy_from_slice(pixels);
        }
        NEXT.store(0, Ordering::Release);
        send_next();
    }

    fn clear(&mut self) {
        for page in 0..8 {
            self.write(false, &select_page(page));
            for _ in 0..128 {
                self.write(true, &[0]);
            }
        }
    }

    /// Sends and waits. Nothing else may be on its way.
    fn write(&mut self, is_data: bool, bytes: &[u8]) {
        set(DATA, is_data);
        set(SELECT, false);
        for &byte in bytes {
            // SAFETY: any byte is valid.
            self.0.sspdr().write(|w| unsafe { w.data().bits(byte.into()) });
            while self.0.sspsr().read().rne().bit_is_clear() {}
            self.0.sspdr().read();
        }
        while self.0.sspsr().read().bsy().bit_is_set() {}
        set(SELECT, true);
    }
}

fn send_next() {
    let part = NEXT.load(Ordering::Relaxed);
    NEXT.store(part + 1, Ordering::Release);
    if part == PARTS {
        return;
    }
    let is_data = part % 2 == 1;
    let (from, len) = if is_data { (3, 128) } else { (0, 3) };
    set(DATA, is_data);
    set(SELECT, false);
    // The picture must be in RAM before the DMA reads it.
    fence(Ordering::SeqCst);
    // SAFETY: nothing is on its way, and nothing writes the picture until `NEXT` is `IDLE`.
    unsafe {
        let dma = &*pac::DMA::PTR;
        let from = &raw const PICTURE[part as usize / 2][from];
        dma.ch(SEND).ch_read_addr().write(|w| w.bits(from as u32));
        for channel in [SEND, RECEIVE] {
            dma.ch(channel).ch_trans_count().write(|w| w.bits(len));
        }
        dma.multi_chan_trigger().write(|w| w.bits(1 << SEND | 1 << RECEIVE));
    }
}

#[interrupt]
fn DMA_IRQ_0() {
    // SAFETY: clears only the channel of this file.
    unsafe { (*pac::DMA::PTR).ints0().write(|w| w.bits(1 << RECEIVE)) };
    set(SELECT, true);
    send_next();
}
