//! Records two seconds of every sample to take.wav. Needs version 2 of the firmware.
//!
//!     cargo run --no-default-features --example record -- --demo

use std::{io, path::Path, time::Duration};

use labor_scope::{link::Source, record};

fn main() -> io::Result<()> {
    let demo = std::env::args().any(|word| word == "--demo");
    let mut scope = if demo { Source::demo() } else { Source::open(None)? };
    // `false`: do not replace a file that is there already. The last one says when to stop earlier.
    let done =
        record::tape(Path::new("take.wav"), &mut scope, Duration::from_secs(2), false, |_| false)?;
    println!("{:.3} seconds in take.wav, {} samples missing", done.seconds(), done.lost);
    Ok(())
}
