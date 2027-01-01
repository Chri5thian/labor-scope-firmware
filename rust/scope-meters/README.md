# labor-scope-meters

What the Lissajous, Spectrum, Voltmeter and Tuner screens of a
[Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/) calculate from its samples. Without the standard library,
as the [unofficial firmware](https://github.com/Chri5thian/labor-scope-firmware) uses it too. It does the same as the original
firmware, down to the last digit.

To measure with a Scope from your own program, take [labor-scope](https://crates.io/crates/labor-scope), which uses this.

On a chip it needs an Arm processor with an FPU that has `vfma`, such as a Cortex-M4F or M33.

## License

MIT, but the FFT follows Arm's CMSIS-DSP (Apache-2.0) and the logarithms the Raspberry Pi Pico SDK (BSD-3-Clause). See
[NOTICE](https://github.com/Chri5thian/labor-scope-firmware/blob/main/rust/scope-meters/NOTICE).
