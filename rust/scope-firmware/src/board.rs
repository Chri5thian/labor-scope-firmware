//! Pins, time and the version of the board.

use cortex_m::asm;
use rp235x_hal::{
    Watchdog, block, clocks,
    clocks::UsbClock,
    pac::{self, Peripherals},
    rom_data,
    vector_table::VectorTable,
};

/// Tells the chip's own program what this is.
#[cfg(not(feature = "ram"))]
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: block::ImageDef = block::ImageDef::secure_exe();

/// In RAM also where the table with the start address is: at the very start.
#[cfg(feature = "ram")]
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: block::Block<3> = block::ImageDef::secure_exe()
    .extend(block::item_generic_1bs(0, 2, block::ITEM_1BS_VECTOR_TABLE))
    .extend(0x2000_0000);

/// All blocks but those that the program in the flash and the clocks run on.
const RESTARTED: u32 = 0xefef_3b7f;
const ALL: u32 = 0x1fff_ffff;

/// Starts the clocks and everything else that the parts of the program build on. To call once, as
/// the very first.
pub fn start() -> (Peripherals, UsbClock) {
    // SAFETY: nothing else has them yet. The second is only for what the clocks use, and the caller
    // leaves that alone.
    let (mut p, own) = unsafe { (Peripherals::steal(), Peripherals::steal()) };
    let clocks = clocks::init_clocks_and_plls(
        12_000_000,
        own.XOSC,
        own.CLOCKS,
        own.PLL_SYS,
        own.PLL_USB,
        &mut p.RESETS,
        &mut Watchdog::new(own.WATCHDOG),
    )
    .ok()
    .unwrap();
    unreset(&p.RESETS);
    (p, clocks.usb_clock)
}

/// Takes all blocks out of reset, as the original does before it starts.
fn unreset(resets: &pac::RESETS) {
    /// The hal gives it 128, but the chip finds 68 entries only from a multiple of 512. From
    /// another place, a turn of the knob would end in the entry for a crash.
    #[repr(align(512))]
    struct Vectors(VectorTable);
    static mut VECTORS: Vectors = Vectors(VectorTable::new());

    // SAFETY: The program has just started, it uses none of these blocks and no interrupt yet. The
    // table is filled before the chip uses it.
    unsafe {
        // State of the chip's own program: 4 all of it, 1 what belongs to this core.
        rom_data::bootrom_state_reset(4 | 1);
        resets.reset().modify(|r, w| w.bits(r.bits() | RESTARTED));
        resets.reset().modify(|r, w| w.bits(r.bits() & !ALL));
        while resets.reset_done().read().bits() != ALL {}

        // An interrupt must not wait for the flash.
        let vectors = &raw mut VECTORS;
        let mut ppb = pac::Peripherals::steal().PPB;
        (*vectors).0.init(&mut ppb);
        (*vectors).0.activate(&mut ppb);
        // The chip uses it from here on.
        asm::dsb();
        asm::isb();

        let nvic = &*cortex_m::peripheral::NVIC::PTR;
        for priority in &nvic.ipr[..52] {
            priority.write(0x80);
        }
    }
}

/// Gives a pin to a part of the chip. `select` is the number in the data sheet.
pub fn pin(pin: usize, select: u8) {
    // SAFETY: Only the registers of this pin change, and only the main program sets pins.
    let (pads, io) = unsafe { (&*pac::PADS_BANK0::ptr(), &*pac::IO_BANK0::ptr()) };
    pads.gpio(pin).modify(|_, w| w.ie().set_bit().od().clear_bit());
    // SAFETY: The other fields at 0 leave the signals as they are.
    io.gpio(pin).gpio_ctrl().write(|w| unsafe { w.bits(select.into()) });
    pads.gpio(pin).modify(|_, w| w.iso().clear_bit());
}

/// Microseconds since the start. Runs over after 71 minutes.
pub fn micros() -> u32 {
    timer().timerawl().read().bits()
}

/// Milliseconds since the start. Runs over after 49.7 days.
pub fn millis() -> u32 {
    let mut high = timer().timerawh().read().bits();
    loop {
        let low = micros();
        let again = timer().timerawh().read().bits();
        if high == again {
            return ((u64::from(high) << 32 | u64::from(low)) / 1000) as u32;
        }
        high = again;
    }
}

fn timer() -> &'static pac::timer0::RegisterBlock {
    // SAFETY: Reading these registers changes nothing.
    unsafe { &*pac::TIMER0::ptr() }
}

/// The version of the board from the chip's fixed memory, 0 if it is unknown.
pub fn revision() -> u8 {
    let text = fixed_memory(0x10f).and_then(|place| {
        let [length, offset, ..] = place;
        let text = fixed_memory(0x100 + u32::from(offset))?;
        Some((text, usize::from(length)))
    });
    let Some((text, length)) = text else { return 0 };
    match text[..length.min(text.len())].split(|&b| b == 0).next() {
        Some(b"EDUSCP4") => 4,
        Some(b"EDUSCP3") => 3,
        Some(b"EDUSCP2") => 2,
        _ => 0,
    }
}

/// Reads 32 bytes of the memory that is protected by check bits.
fn fixed_memory(row: u32) -> Option<[u8; 32]> {
    const CHECKED: u32 = 0x20000;
    #[repr(align(2))]
    struct Rows([u8; 32]);
    let mut rows = Rows([0; 32]);
    // SAFETY: The buffer has the length that is given, and this only reads.
    let error = unsafe { rom_data::otp_access(rows.0.as_mut_ptr(), 32, CHECKED | row) };
    (error == 0).then_some(rows.0)
}
