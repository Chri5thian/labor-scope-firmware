//! Says which note is on each channel, until Ctrl+C. Needs version 2 of the firmware.
//!
//!     cargo run --no-default-features --example tuner -- --demo

use std::io;

use labor_scope::{link::Source, meters::Meters};

fn main() -> io::Result<()> {
    let demo = std::env::args().any(|word| word == "--demo");
    let mut scope = if demo { Source::demo() } else { Source::open(None)? };
    let Some(settings) = scope.settings()? else {
        return Err(io::Error::other(
            "This Scope has its original firmware, which sends no samples.",
        ));
    };
    let mut meters = Meters::new(&settings);
    scope.start_watching()?;
    let mut samples = 0;
    loop {
        // At least twice a second, as the Scope cannot keep more.
        let batch = scope.samples()?;
        meters.add(&batch.frames);
        samples += batch.frames.len();
        if samples < 48_000 {
            continue;
        }
        samples = 0;
        for channel in 0..3 {
            match meters.note(channel) {
                Some(note) => print!("{}: {} {:+} cents   ", channel + 1, note.name, note.cents),
                None => print!("{}: -   ", channel + 1),
            }
        }
        println!();
    }
}
