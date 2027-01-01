//! The serial line of the service program: 115200 baud, 8 data bits, no parity, 1 stop bit.

use crate::board;
use core::sync::atomic::{AtomicU8, Ordering, fence};
use rp235x_hal::pac;

const TX: usize = 3;
const RX: usize = 4;

/// The DMA goes round in here, so the address must be a multiple of the size.
#[repr(align(256))]
struct Ring([AtomicU8; 256]);

static RING: Ring = Ring([const { AtomicU8::new(0) }; 256]);
static REPLY: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];

pub struct Uart {
    dma: pac::DMA,
    next: u8,
}

impl Uart {
    pub fn start(uart: pac::UART1, resets: &pac::RESETS) -> Self {
        board::pin(8, 2);
        board::pin(9, 2);

        resets.reset().modify(|_, w| w.uart1().set_bit());
        resets.reset().modify(|_, w| w.uart1().clear_bit());
        while resets.reset_done().read().uart1().bit_is_clear() {}

        // SAFETY: only this file uses the channels RX and TX. All addresses are those of the
        // UART or of a static.
        let dma = unsafe { pac::DMA::steal() };
        unsafe {
            // 150 MHz / 16 / 115200 = 81 + 24/64
            uart.uartibrd().write(|w| w.bits(81));
            uart.uartfbrd().write(|w| w.bits(24));
            uart.uartlcr_h().write(|w| w.fen().set_bit().wlen().bits(3));
            uart.uartcr().write(|w| w.uarten().set_bit().txe().set_bit().rxe().set_bit());
            uart.uartdmacr().write(|w| w.rxdmae().set_bit().txdmae().set_bit());
            let data = uart.uartdr().as_ptr() as u32;

            let tx = dma.ch(TX);
            tx.ch_write_addr().write(|w| w.bits(data));
            tx.ch_al1_ctrl().write(|w| {
                w.en().set_bit().incr_read().set_bit();
                w.chain_to().bits(TX as u8).treq_sel().uart1_tx()
            });

            let rx = dma.ch(RX);
            rx.ch_read_addr().write(|w| w.bits(data));
            rx.ch_write_addr().write(|w| w.bits(RING.0.as_ptr() as u32));
            // Without end.
            rx.ch_trans_count().write(|w| w.bits(u32::MAX));
            rx.ch_ctrl_trig().write(|w| {
                w.en().set_bit().incr_write().set_bit().ring_sel().set_bit().ring_size().bits(8);
                w.chain_to().bits(RX as u8).treq_sel().uart1_rx()
            });
        }
        Self { dma, next: 0 }
    }

    pub fn read(&mut self) -> Option<u8> {
        let end = self.dma.ch(RX).ch_write_addr().read().bits() as u8;
        if self.next == end {
            return None;
        }
        fence(Ordering::Acquire);
        let byte = RING.0[self.next as usize].load(Ordering::Relaxed);
        self.next = self.next.wrapping_add(1);
        Some(byte)
    }

    /// As the original, does not wait for an earlier reply.
    pub fn send(&mut self, bytes: &[u8]) {
        for (to, from) in REPLY.iter().zip(bytes) {
            to.store(*from, Ordering::Relaxed);
        }
        fence(Ordering::Release);
        let tx = self.dma.ch(TX);
        // SAFETY: the DMA reads the static only. A reply has at most 26 bytes.
        unsafe {
            tx.ch_read_addr().write(|w| w.bits(REPLY.as_ptr() as u32));
            tx.ch_al1_trans_count_trig().write(|w| w.bits(bytes.len() as u32));
        }
    }
}
