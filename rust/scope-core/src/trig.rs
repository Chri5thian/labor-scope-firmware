//! Sine and cosine, bit for bit as the original computes them (the Pico SDK's routines, BSD).
//! The menu and the screen saver place things with them, so rounding differences would show.

/// Angle that goes with a number of half turns.
pub(crate) fn radians(half_turns: f32) -> f32 {
    (half_turns as f64 * core::f64::consts::PI) as f32
}

pub fn sin(x: f32) -> f32 {
    evaluate(x, 0)
}

pub fn cos(x: f32) -> f32 {
    evaluate(x, 1)
}

/// `quadrant` counts quarter turns to add; an odd one makes it a cosine.
fn evaluate(x: f32, quadrant: u32) -> f32 {
    let bits = x.to_bits();
    let exponent = |bits: u32| (bits >> 23 & 0xff) as i32 - 127;
    // The cosine does not care about the sign.
    let bits = bits & !(quadrant << 31);
    if exponent(bits) < 0 {
        return near(f32::from_bits(bits), quadrant);
    }
    let quadrant = quadrant + 2 * (bits >> 31);
    let bits = bits & !(1 << 31);
    if exponent(bits) < 8 {
        const TWO_OVER_PI: f32 = f32::from_bits(0x3f22_f983);
        // Half pi in two parts, so that the remainder is exact enough.
        const HALF_PI: [f32; 2] = [f32::from_bits(0x3fc9_1000), f32::from_bits(0xb695_777a)];
        let x = f32::from_bits(bits);
        let turns = round_even(x * TWO_OVER_PI);
        let rest = crate::fma(-turns, HALF_PI[0], x);
        let rest = crate::fma(-turns, HALF_PI[1], rest);
        if exponent(rest.to_bits()) >= -7 {
            return near(rest, quadrant.wrapping_add(turns as u32));
        }
    }
    let (rest, turns) = reduce(bits, exponent(bits));
    near(rest, quadrant.wrapping_add(turns))
}

/// Rounds a number below 2^22 to an integer, halves to the even side.
fn round_even(x: f32) -> f32 {
    const SHIFT: f32 = 0x80_0000 as f32;
    (x + SHIFT) - SHIFT
}

/// Takes out quarter turns with many digits of 2/pi, for large angles and small remainders.
fn reduce(bits: u32, exponent: i32) -> (f32, u32) {
    /// 2/pi, from 32 bits before the point.
    const DIGITS: [u32; 7] =
        [0, 0x28be_60db, 0x9391_054a, 0x7f09_d5f4, 0x7d4d_3770, 0x36d8_a566, 0x4f10_e410];
    let mantissa = bits & 0x7f_ffff | 0x80_0000;
    // The angle in turns, as a fraction of 32 bits.
    let turns = |shift: u32| {
        let digit = |i: u32| DIGITS.get((shift / 32 + i) as usize).copied().unwrap_or(0);
        let wide = mantissa as u64 * (1u64 << (shift % 32));
        let (low, high) = (wide as u32, (wide >> 32) as u32);
        let carry = (digit(2) as u64 * high as u64) >> 32;
        let top = (carry as u32).wrapping_add(digit(1).wrapping_mul(high));
        let sum = (digit(1) as u64 * low as u64).wrapping_add((top as u64) << 32 | digit(1) as u64);
        ((sum >> 32) as u32).wrapping_add(digit(0).wrapping_mul(low))
    };
    let mut shift = (9 + exponent) as u32;
    let fraction = turns(shift);
    let quarters = (fraction >> 30) + (fraction >> 29 & 1);
    let mut rest = fraction.wrapping_sub(quarters << 30) as i32;
    let mut size = (rest << 2).unsigned_abs();
    let mut scale = 128;
    while size < 1 << 28 && scale > 0 {
        shift += 2;
        scale -= 2;
        rest = turns(shift) as i32;
        size = rest.unsigned_abs();
    }
    const HALF_PI: u64 = 0xc90f_daa2;
    let product = ((size as u64 * HALF_PI) >> 32) as u32;
    let zeros = product.leading_zeros();
    let product = product.wrapping_shl(zeros);
    let bits = (product >> 8)
        .wrapping_add((scale.min(126) - zeros as i32).wrapping_shl(23) as u32)
        .wrapping_add(product >> 7 & 1);
    (f32::from_bits(bits | (rest as u32) & 1 << 31), quarters)
}

/// For angles up to 1: a short series around the nearest entry of a table.
fn near(x: f32, quadrant: u32) -> f32 {
    let bits = x.abs().to_bits();
    let steps = bits >> 18 & 0x1f | 0x20;
    let shift = 127u32.wrapping_sub(bits >> 23);
    let index = steps.checked_shr(shift).unwrap_or(0)
        + (steps.checked_shr(shift.wrapping_sub(1)).unwrap_or(0) & 1);
    let [at, cos, sin] = TABLE.get(index as usize).copied().unwrap_or_default();
    let [at, cos, sin] = [at, cos, sin].map(f32::from_bits);
    let d = x.abs() - at;
    let square = d * d;
    let sin_d = d - square * d * f32::from_bits(0x3e2a_aa25);
    let versed = square * f32::from_bits(0x3eff_fec1);
    if quadrant & 1 == 1 {
        let y = cos - crate::fma(versed, cos, sin * sin_d);
        if quadrant & 2 != 0 { -y } else { y }
    } else {
        let y = sin - crate::fma(-cos, sin_d, versed * sin);
        if (quadrant & 2 != 0) != x.is_sign_negative() { -y } else { y }
    }
}

/// An angle near i / 32, its cosine and its sine.
#[rustfmt::skip]
static TABLE: [[u32; 3]; 33] = [
    [0x0000_0000, 0x3f80_0000, 0x0000_0000],
    [0x3cfc_c961, 0x3f7f_e0cd, 0x3cfc_bf1c],
    [0x3d81_0576, 0x3f7f_7dfe, 0x3d80_ef9e],
    [0x3dbf_0c09, 0x3f7e_e30f, 0x3dbe_c522],
    [0x3dff_24b6, 0x3f7e_0414, 0x3dfe_7be2],
    [0x3e1f_0713, 0x3f7c_eb48, 0x3e1e_63a0],
    [0x3e40_306d, 0x3f7b_811d, 0x3e3f_1015],
    [0x3e60_ada2, 0x3f79_dccf, 0x3e5e_e13e],
    [0x3e80_0d7b, 0x3f78_08fa, 0x3e7d_7196],
    [0x3e8f_986e, 0x3f75_ff65, 0x3e8d_b868],
    [0x3e9f_e1f4, 0x3f73_9e93, 0x3e9d_4bfd],
    [0x3eb0_54c6, 0x3f70_f7ae, 0x3eac_ddb3],
    [0x3ebf_89c5, 0x3f6e_4b60, 0x3ebb_1a0a],
    [0x3ecf_c426, 0x3f6b_35ca, 0x3eca_1c63],
    [0x3ee0_54f2, 0x3f67_d166, 0x3ed9_3907],
    [0x3eef_f0dd, 0x3f64_664b, 0x3ee7_4116],
    [0x3f00_2b31, 0x3f60_9488, 0x3ef5_c30f],
    [0x3f07_e407, 0x3f5c_c5a2, 0x3f01_992b],
    [0x3f10_1fc5, 0x3f58_7d8f, 0x3f08_a165],
    [0x3f17_f68a, 0x3f54_34b5, 0x3f0f_31ca],
    [0x3f1f_ffe2, 0x3f4f_9b59, 0x3f15_c8d7],
    [0x3f28_0646, 0x3f4a_cf6b, 0x3f1c_37c4],
    [0x3f30_3041, 0x3f45_b9e0, 0x3f22_9ae4],
    [0x3f38_1da7, 0x3f40_98ca, 0x3f28_a620],
    [0x3f3f_c72f, 0x3f3b_76ac, 0x3f2e_564a],
    [0x3f48_13db, 0x3f35_b6cc, 0x3f34_526b],
    [0x3f4f_c779, 0x3f30_352f, 0x3f39_b4d0],
    [0x3f57_dd52, 0x3f2a_4170, 0x3f3f_2d91],
    [0x3f5f_ce26, 0x3f24_3e9f, 0x3f44_5dc3],
    [0x3f68_25f1, 0x3f1d_c250, 0x3f49_9d1c],
    [0x3f70_3be1, 0x3f17_5041, 0x3f4e_7ebf],
    [0x3f78_1078, 0x3f10_ed71, 0x3f53_06af],
    [0x3f7f_f4d4, 0x3f0a_5aa7, 0x3f57_649b],
];
