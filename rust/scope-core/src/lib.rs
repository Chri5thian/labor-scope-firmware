//! Measuring code of the Labor Scope, rewritten from its firmware v1.0.
//!
//! Each part is compared with the original machine code in `tests/original.rs`.
//! Samples are signed millivolts at 48 kHz, for the two inputs and the audio output of the Labor.
#![cfg_attr(target_os = "none", no_std)]

pub mod app;
pub mod assets;
pub mod calibration_view;
pub mod canvas;
mod glide;
pub mod input;
pub mod lissajous_view;
pub mod main_menu;
pub mod menu;
pub mod overlay;
pub mod panel;
pub mod scope;
pub mod scope_view;
pub mod screen_saver;
pub mod screens;
pub mod settings;
pub mod spectrum_view;
pub mod storage;
pub mod stream;
pub mod text;
pub mod trig;
pub mod tuner_view;
pub mod voltmeter_view;

pub use scope_meters::{GAINS, SAMPLE_RATE, lissajous, spectrum, tuner, voltmeter};
pub(crate) use scope_meters::{fma, saturate, sqrt};
pub use scope_protocol::{CHANNELS, Frame};
