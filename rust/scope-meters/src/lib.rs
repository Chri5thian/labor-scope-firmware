//! What the Lissajous, Spectrum, Voltmeter and Tuner screens calculate from the samples, apart from
//! their drawing. Shared by the firmware and the programs for the computer.
//!
//! Compared with the original machine code in the tests of `scope-core`.
#![cfg_attr(target_os = "none", no_std)]

pub mod lissajous;
pub mod spectrum;
pub mod tuner;
pub mod voltmeter;

pub use scope_protocol::{CHANNELS, Frame};
pub const SAMPLE_RATE: u32 = 48_000;

/// Software AC coupling: a one-pole high-pass filter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcCoupling {
    pub last_in: i32,
    pub last_out: i32,
}

impl AcCoupling {
    const DECAY: f32 = 0.9995;

    #[inline]
    pub fn step(&mut self, x: i16) -> i16 {
        let x = x as i32;
        self.last_out =
            ((self.last_out as f32 * Self::DECAY) as i32).wrapping_add(x - self.last_in);
        self.last_in = x;
        self.last_out as i16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub offset_mv: i16,
    /// Index into [`GAINS`].
    pub gain: u8,
}

/// Vertical zoom steps, shared by the scope and the Lissajous view.
pub const GAINS: [f32; 8] = [1.0, 1.25, 5.0 / 3.0, 2.5, 5.0, 10.0, 25.0, 50.0];

/// `a * b + c` with a single rounding, as the original's `vfma` instruction.
#[inline(always)]
pub fn fma(a: f32, b: f32, c: f32) -> f32 {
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
pub fn sqrt(x: f32) -> f32 {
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
pub fn saturate(x: f32) -> i16 {
    (x as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16
}
