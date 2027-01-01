//! Reads, measures and records the three channels of a [Labor Scope] over USB, and changes its
//! settings. The program `labor-scope` is made with it.
//!
//! [`link::Source`] is the connection. [`link::Source::demo`] makes up signals, so all of this also
//! works without a Scope:
//!
//! ```
//! use labor_scope::{link::Source, settings, trace::{Measured, Setup}};
//!
//! let mut scope = Source::demo(); // or Source::open(None)? for the only Scope that is connected
//!
//! // The picture on the scope screen, and what is in it.
//! let picture = scope.read()?;
//! let setup = Setup::default().fitted(&picture);
//! let first = Measured::new(&picture, 0, &setup);
//! assert_eq!(first.frequency.unwrap().round(), 440.0);
//!
//! // The settings have the same names as in the program. This one needs version 2 of the firmware.
//! let now = scope.change(&settings::parse("range2=500mV")?)?;
//! assert_eq!(settings::map(&now)["range2"], "500mV");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! - [`trace`]: a picture in volts, and its measurements.
//! - [`record`]: recordings to `.wav` and `.csv` files. Every sample needs version 2 of the firmware;
//!   with the original one there are separate pictures.
//! - [`meters`]: voltmeter, spectrum, tuner and Lissajous figure, from the samples.
//! - [`settings`]: the names and values of all settings.
//!
//! Channels count from 0 here, and so do the states. Without `default-features = false` you also get
//! the window of the program, which needs many more libraries.
//!
//! [Labor Scope]: https://www.ericasynths.lv/edu-diy-labor-scope-3236/

// Parts of the program. They can change in every version.
#[doc(hidden)]
pub mod cli;
mod guide;
pub mod link;
#[doc(hidden)]
pub mod mcp;
pub mod meters;
pub mod record;
pub mod settings;
#[doc(hidden)]
pub mod timeline;
pub mod trace;
mod tui;
#[cfg(feature = "window")]
#[doc(hidden)]
pub mod window;

/// What the Scope and the computer say to each other.
pub use scope_protocol as protocol;
