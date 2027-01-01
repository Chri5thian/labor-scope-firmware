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
pub mod lissajous;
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
pub mod spectrum;
pub mod spectrum_view;
pub mod storage;
pub mod text;
pub mod trig;
pub mod tuner;
pub mod tuner_view;
pub mod voltmeter;
pub mod voltmeter_view;

pub const CHANNELS: usize = 3;
pub const SAMPLE_RATE: u32 = 48_000;
pub type Frame = [i16; CHANNELS];

/// Vertical zoom steps, shared by the scope and the Lissajous view.
pub const GAINS: [f32; 8] = [1.0, 1.25, 5.0 / 3.0, 2.5, 5.0, 10.0, 25.0, 50.0];

/// `a * b + c` with a single rounding, as the original's `vfma` instruction.
#[inline(always)]
pub(crate) fn fma(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(not(target_os = "none"))]
    return a.mul_add(b, c);
    #[cfg(target_os = "none")]
    {
        let mut acc = c;
        // SAFETY: register-only FPU instruction, always present on the RP2350's Cortex-M33.
        unsafe {
            core::arch::asm!("vfma.f32 {0}, {1}, {2}", inout(sreg) acc, in(sreg) a, in(sreg) b,
                options(pure, nomem, nostack));
        }
        acc
    }
}

#[inline(always)]
pub(crate) fn sqrt(x: f32) -> f32 {
    #[cfg(not(target_os = "none"))]
    return x.sqrt();
    #[cfg(target_os = "none")]
    {
        let out: f32;
        // SAFETY: register-only FPU instruction, always present on the RP2350's Cortex-M33.
        unsafe {
            core::arch::asm!("vsqrt.f32 {0}, {1}", out(sreg) out, in(sreg) x,
                options(pure, nomem, nostack));
        }
        out
    }
}

/// Float to `i16` the way the original does it: to `i32` first, then clamp.
#[inline(always)]
pub(crate) fn saturate(x: f32) -> i16 {
    (x as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16
}
