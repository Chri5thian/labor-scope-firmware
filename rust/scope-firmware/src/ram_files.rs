//! The files for a program that runs from RAM to try it. It reads what the original has stored and
//! never changes the flash, so there must be no code for that here.

use core::slice;

use rp235x_hal::rom_data;
use scope_core::{
    app::Files,
    storage::{BLOCK, BLOCKS, Memory, Storage},
};

use crate::adc::Adc;

/// The place of the files, without the flash's cache. As in `files.rs`.
const FILES: usize = 0x1400_0000 + 0x3c_0000;

pub struct Flash {
    pub adc: Adc,
    /// Without it the program uses its own start values.
    storage: Option<Storage<Chip>>,
}

impl Flash {
    pub fn mount(adc: Adc) -> Self {
        Self { adc, storage: find() }
    }
}

pub fn find() -> Option<Storage<Chip>> {
    // SAFETY: nothing uses the flash yet. Only a program that runs from it finds it ready to
    // read, and these two make it so.
    unsafe {
        rom_data::connect_internal_flash();
        rom_data::flash_exit_xip();
    }
    Storage::find(Chip)
}

impl Files for Flash {
    fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool {
        let storage = self.storage.as_mut();
        self.adc.paused(|| storage.is_some_and(|storage| storage.read(name, bytes)))
    }
    fn write(&mut self, _: &str, _: &[u8]) -> bool {
        false
    }
    fn remove(&mut self, _: &str) {}
    fn format(&mut self) {}
    /// Starts the program in the flash.
    fn restart(&mut self) {
        rom_data::reboot(0, 10, 0, 0);
    }
}

pub struct Chip;

impl Memory for Chip {
    fn read(&mut self, at: usize, bytes: &mut [u8]) {
        assert!(at + bytes.len() <= BLOCKS * BLOCK);
        // SAFETY: this is in the flash, and nothing changes it.
        let flash = unsafe { slice::from_raw_parts((FILES + at) as *const u8, bytes.len()) };
        bytes.copy_from_slice(flash);
    }
    fn program(&mut self, _: usize, _: &[u8]) {}
    fn erase(&mut self, _: usize) {}
}
