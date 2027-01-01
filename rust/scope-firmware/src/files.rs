//! The files, at the end of the flash, where the original has them too.

use core::{array, mem, ptr, slice};

use cortex_m::{asm, interrupt};
use rp235x_hal::{pac, rom_data};
use scope_core::{
    app::Files,
    storage::{BLOCK, BLOCKS, Memory, Storage},
};

use crate::adc::Adc;

/// From the start of the flash. The original is made for 4 MB, but the chip has 2 MB and shows them
/// twice, so the files really are at 0x1c0000.
const FILES: usize = 0x3c_0000;
/// The flash without its cache.
const FLASH: usize = 0x1400_0000;

pub struct Flash {
    pub adc: Adc,
    storage: Storage<Chip>,
}

impl Flash {
    /// Erases all files if there is no working file system, as the original does. But not after
    /// a single bad read: the calibration from the factory is there.
    pub fn mount(adc: Adc) -> Self {
        let storage = (0..3).find_map(|_| Storage::find(Chip));
        Self { adc, storage: storage.unwrap_or_else(|| Storage::mount(Chip)) }
    }
}

impl Files for Flash {
    fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool {
        self.adc.paused(|| self.storage.read(name, bytes))
    }
    fn write(&mut self, name: &str, bytes: &[u8]) -> bool {
        self.adc.paused(|| self.storage.write(name, bytes))
    }
    fn remove(&mut self, name: &str) {
        self.adc.paused(|| self.storage.remove(name));
    }
    fn format(&mut self) {
        self.adc.paused(|| self.storage.format());
    }
    fn restart(&mut self) {
        rom_data::reboot(0, 10, 0, 0);
    }
}

struct Chip;

impl Memory for Chip {
    fn read(&mut self, at: usize, bytes: &mut [u8]) {
        assert!(at + bytes.len() <= BLOCKS * BLOCK);
        // SAFETY: this is in the flash, and only `change` changes it, not at the same time.
        let flash =
            unsafe { slice::from_raw_parts((FLASH + FILES + at) as *const u8, bytes.len()) };
        bytes.copy_from_slice(flash);
    }
    fn program(&mut self, at: usize, bytes: &[u8]) {
        change(at, bytes.len(), Some(bytes));
    }
    fn erase(&mut self, at: usize) {
        change(at, BLOCK, None);
    }
}

/// Writes the bytes, which must be in RAM, or erases if there are none.
fn change(at: usize, size: usize, bytes: Option<&[u8]>) {
    assert!(at + size <= BLOCKS * BLOCK);
    // While the chip cannot read the flash, nothing in the flash can run.
    interrupt::free(|_| {
        let bytes = bytes.map_or(ptr::null(), |bytes| bytes.as_ptr());
        // SAFETY: the place is in the files, and interrupts are off. The program only uses the
        // first core.
        unsafe { change_in_ram(&Rom::new(), (FILES + at) as u32, size, bytes) };
    });
}

type Plain = unsafe extern "C" fn();

/// What must be known before the flash stops working.
struct Rom {
    connect: Plain,
    leave_reading: Plain,
    erase: unsafe extern "C" fn(u32, usize, u32, u8),
    program: unsafe extern "C" fn(u32, *const u8, usize),
    clear_cache: Plain,
    /// The code with which the ROM made the flash readable at the start.
    read_again: [u32; 64],
}

impl Rom {
    fn new() -> Self {
        let code = 0x400e_0000 as *const u32;
        Self {
            connect: rom_data::connect_internal_flash::ptr(),
            leave_reading: rom_data::flash_exit_xip::ptr(),
            erase: rom_data::flash_range_erase::ptr(),
            program: rom_data::flash_range_program::ptr(),
            clear_cache: rom_data::flash_flush_cache::ptr(),
            // SAFETY: the ROM keeps its code at the start of the boot RAM.
            read_again: array::from_fn(|i| unsafe { code.add(i).read_volatile() }),
        }
    }
}

/// Must not use anything in the flash between the calls of the ROM, so no functions either.
///
/// # Safety
/// Interrupts must be off, and `bytes` null or `size` bytes in RAM. It changes that place.
#[inline(never)]
#[unsafe(link_section = ".data.change_in_ram")]
unsafe fn change_in_ram(rom: &Rom, at: u32, size: usize, bytes: *const u8) {
    // SAFETY: the same steps as in the original, which has them from the chip's maker.
    unsafe {
        // Writes back each line of the cache. The 1 is for that.
        let mut line = 0x1bff_c001;
        while line < 0x1c00_0000 {
            (line as *mut u8).write_volatile(0);
            line += 8;
        }
        asm::dsb();
        asm::isb();

        let erase = bytes.is_null();
        // The 1 is for Thumb code.
        let read_again = (&raw const rom.read_again).cast::<u8>().add(1);
        let read_again = mem::transmute::<*const u8, Plain>(read_again);

        // The ROM's functions change these.
        let qmi = &*pac::QMI::ptr();
        let timing = qmi.m1_timing().read().bits();
        let command = qmi.m1_rcmd().read().bits();
        let format = qmi.m1_rfmt().read().bits();

        // From here the flash does not work, until `read_again`.
        (rom.connect)();
        (rom.leave_reading)();
        if erase {
            (rom.erase)(at, size, 0x1_0000, 0xd8);
        } else {
            (rom.program)(at, bytes, size);
        }
        (rom.clear_cache)();
        read_again();

        qmi.m1_timing().write(|w| w.bits(timing));
        qmi.m1_rcmd().write(|w| w.bits(command));
        qmi.m1_rfmt().write(|w| w.bits(format));
    }
}
