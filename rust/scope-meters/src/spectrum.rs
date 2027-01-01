//! Spectrum: amplitudes per frequency of a block of samples, from a real FFT.
//!
//! The FFT is CMSIS-DSP's `arm_rfft_fast_f32` with the same operations in the same order,
//! so that the results have the same bits as those of the original.

use core::f64::consts::{LN_10, PI};

use crate::{CHANNELS, Frame, SAMPLE_RATE, fma, saturate, sqrt};

pub const COLUMNS: usize = 128;
pub const MIN_SIZE: usize = 256;
pub const MAX_SIZE: usize = 4096;
pub const NYQUIST: u32 = SAMPLE_RATE / 2;

/// The bin with the highest amplitude: in volts, or in units of 2 dB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub value: f32,
    pub bin: u16,
}

#[derive(Clone, Debug)]
pub struct Spectrum {
    pub log_frequency: bool,
    pub decibel: bool,
    /// Frequency at the right edge.
    pub max_frequency: u32,
    pub peak: Peak,
    size: usize,
    wanted: usize,
    count: usize,
    running: bool,
    /// As the original: a stopped one also takes another size, which does not fit the block that
    /// stays. Only to compare with the recordings of the original.
    pub resizes_stopped: bool,
    samples: [[i16; MAX_SIZE]; CHANNELS],
    work: [Complex; MAX_SIZE / 2],
    bins: [f32; MAX_SIZE / 2],
}

impl Spectrum {
    pub const fn new() -> Self {
        Self {
            log_frequency: false,
            decibel: false,
            max_frequency: NYQUIST,
            peak: Peak { value: 0.0, bin: 0 },
            size: 1024,
            wanted: 1024,
            count: 0,
            running: true,
            resizes_stopped: false,
            samples: [[0; MAX_SIZE]; CHANNELS],
            work: [[0.0; 2]; MAX_SIZE / 2],
            bins: [0.0; MAX_SIZE / 2],
        }
    }

    pub fn push(&mut self, frame: Frame) {
        if self.count < self.size {
            for (samples, v) in self.samples.iter_mut().zip(frame) {
                samples[self.count] = v;
            }
            self.count += 1;
        }
    }

    pub fn ready(&self) -> bool {
        self.count == self.size
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn run(&mut self) {
        if !self.running {
            self.count = 0;
            self.running = true;
            if !self.resizes_stopped {
                self.size = self.wanted;
            }
        }
    }

    /// The last block stays, and [`Self::calculate`] can be repeated on it.
    pub fn stop(&mut self) {
        self.running = false;
    }

    /// Samples per block, in use now.
    pub fn size(&self) -> usize {
        self.size
    }

    /// What the menu shows and a state keeps: a stopped one still has its old size.
    pub fn next_size(&self) -> usize {
        if self.running || self.resizes_stopped { self.size } else { self.wanted }
    }

    pub fn wanted_size(&self) -> usize {
        self.wanted
    }

    /// Takes effect after the current block, or when it runs again. Other numbers become a power of two in range.
    pub fn set_size(&mut self, size: usize) {
        self.wanted = size.clamp(MIN_SIZE, MAX_SIZE).next_power_of_two();
    }

    /// Amplitudes of the last block: in volts, or in units of 2 dB. As many as half its size.
    pub fn bins(&self) -> &[f32] {
        &self.bins
    }

    /// Turns a full block into the highest amplitude per column, in mV or in units of 0.002 dB.
    pub fn calculate(&mut self, channel: usize, columns: &mut [i16; COLUMNS]) {
        let (size, half) = (self.size, self.size / 2);
        if self.count < size {
            return;
        }
        let window = window(size);
        let volts = |i: usize| self.samples[channel][i] as f32 * 0.001 * window[i];
        for (i, pair) in self.work[..half].iter_mut().enumerate() {
            *pair = [volts(2 * i), volts(2 * i + 1)];
        }
        fft(&mut self.work[..half]);
        self.amplitudes();
        if self.log_frequency {
            self.log_columns(columns);
        } else {
            self.linear_columns(columns);
        }
        self.use_size();
    }

    /// Takes the wanted size now and starts a new block, if it runs.
    pub fn use_size(&mut self) {
        if self.running || self.resizes_stopped {
            self.size = self.wanted;
        }
        if self.running {
            self.count = 0;
        }
    }

    fn amplitudes(&mut self) {
        let window_sum = (self.size - 1) as f32 / 2.0;
        let half = self.size / 2;
        for k in 0..half {
            let [re, im] = real_bin(&self.work[..half], k);
            let gain = if k == 0 { 1.0 } else { 2.0 } / window_sum;
            let mut v = gain * sqrt(fma(re, re, im * im));
            if self.decibel {
                v = log10(v) * 10.0;
            }
            self.bins[k] = v;
            if k == 0 || v > self.peak.value {
                self.peak = Peak { value: v, bin: k as u16 };
            }
        }
    }

    fn linear_columns(&self, columns: &mut [i16; COLUMNS]) {
        let bins = &self.bins[..self.size / 2];
        let zoom = NYQUIST as f32 / self.max_frequency as f32;
        let step = (bins.len() / COLUMNS) as f32 / zoom;
        if step < 1.0 {
            for (col, out) in columns.iter_mut().enumerate() {
                *out = between(bins, col as f32 * step);
            }
        } else {
            for (out, group) in columns.iter_mut().zip(bins.chunks_exact(step as usize)) {
                *out = highest(group.iter());
            }
        }
    }

    fn log_columns(&self, columns: &mut [i16; COLUMNS]) {
        let bins = &self.bins[..self.size / 2];
        let bin_width = NYQUIST as f32 / bins.len() as f32;
        let last = (bins.len() - 1) as f32;
        let step = self.log_step();
        let mut from = pow10(1.0);
        for (col, out) in columns.iter_mut().enumerate() {
            let to = pow10(fma((col + 1) as f32, step, 1.0));
            let first_bin = from / NYQUIST as f32 * last;
            *out = if 2.0 * bin_width < to - from {
                let last_bin = to / NYQUIST as f32 * last;
                highest(bins.iter().take(last_bin as usize + 1).skip(first_bin as usize))
            } else {
                between(bins, first_bin)
            };
            from = to;
        }
    }

    /// Powers of ten per column. The left edge is 10 Hz.
    fn log_step(&self) -> f32 {
        (log10(self.max_frequency as f32) - 1.0) / COLUMNS as f32
    }

    pub fn frequency(&self, column: u8) -> f32 {
        let col = column as f32;
        if self.log_frequency {
            let step = self.log_step();
            return pow10(fma(col, step, step * 0.5) + 1.0);
        }
        let half = self.size / 2;
        col * self.max_frequency as f32 / half as f32 * (half / COLUMNS) as f32
    }

    /// Can be past the right edge.
    pub fn column(&self, frequency: f32) -> i16 {
        let col = if self.log_frequency {
            (log10(frequency) - 1.0) / self.log_step()
        } else {
            let half = self.size / 2;
            frequency / self.max_frequency as f32 * half as f32 / (half / COLUMNS) as f32
        };
        col as u32 as i16
    }

    pub fn peak_frequency(&self) -> f32 {
        (self.peak.bin as u32 * SAMPLE_RATE / self.size as u32) as f32
    }
}

impl Default for Spectrum {
    fn default() -> Self {
        Self::new()
    }
}

/// The amplitude at a position between two bins.
fn between(bins: &[f32], at: f32) -> i16 {
    let last = bins.len() - 1;
    let i = (at as usize).min(last);
    let mut v = bins[i];
    if i < last {
        v = fma(bins[i + 1] - v, at - i as f32, v);
    }
    saturate(v * 1000.0)
}

fn highest<'a>(bins: impl Iterator<Item = &'a f32>) -> i16 {
    let v = bins.fold(i16::MIN as f32, |best, &v| if v > best { v } else { best });
    saturate(v * 1000.0)
}

type Complex = [f32; 2];

fn add(a: Complex, b: Complex) -> Complex {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Complex, b: Complex) -> Complex {
    [a[0] - b[0], a[1] - b[1]]
}

/// `a` turned back by the angle of `w`.
fn turn(a: Complex, w: Complex) -> Complex {
    [fma(w[0], a[0], w[1] * a[1]), fma(w[0], a[1], -(w[1] * a[0]))]
}

/// Cosine and sine of `k / size` of a full circle.
fn angle(k: usize, size: usize) -> Complex {
    let i = k * (MAX_SIZE / size);
    [COSINES[i % MAX_SIZE], COSINES[(i + MAX_SIZE * 3 / 4) % MAX_SIZE]]
}

/// Complex FFT in place. The result is in the order of [`place`].
fn fft(p: &mut [Complex]) {
    let half = p.len() / 2;
    match p.len().trailing_zeros() % 3 {
        0 => eights(p),
        1 => {
            halves(p);
            p.chunks_exact_mut(half).for_each(eights);
        }
        _ => {
            quarters(p);
            p.chunks_exact_mut(half / 2).for_each(eights);
        }
    }
}

/// Where the FFT leaves bin `k`: the digits of `k` reversed, in base 8 except for the first.
fn place(k: usize, size: usize) -> usize {
    let bits = size.trailing_zeros();
    let first = bits % 3;
    let (mut at, mut left) = (k & ((1 << first) - 1), k >> first);
    for _ in 0..bits / 3 {
        at = at << 3 | left & 7;
        left >>= 3;
    }
    at
}

fn halves(p: &mut [Complex]) {
    let (size, quarter) = (p.len(), p.len() / 4);
    for i in 0..quarter {
        let [cos, sin] = angle(i, size);
        let [a, b, c, d] = [0, 1, 2, 3].map(|n| p[i + n * quarter]);
        p[i] = add(a, c);
        p[i + quarter] = add(b, d);
        p[i + 2 * quarter] = turn(sub(a, c), [cos, sin]);
        let [re, im] = sub(d, b);
        p[i + 3 * quarter] = [fma(re, sin, -(cos * im)), fma(im, sin, cos * re)];
    }
}

fn quarters(p: &mut [Complex]) {
    let (size, quarter) = (p.len(), p.len() / 4);
    // The original works from both ends to the middle, and rounds differently on the way back.
    for i in 0..quarter {
        let back = i > quarter / 2;
        let [w1, w2, w3] = [1, 2, 3].map(|n| angle(n * if back { quarter - i } else { i }, size));
        let [a, b, c, d] = [0, 1, 2, 3].map(|n| p[i + n * quarter]);
        let (sum, dif) = (add(a, c), sub(a, c));
        p[i] = add(add(sum, b), d);
        let opposite = sub(sub(sum, b), d);
        let im = dif[1] - b[0] + d[0];
        let [one, two, three] = if back {
            let across = b[1] - d[1];
            [
                turn([dif[0] + across, im], [w1[1], w1[0]]),
                turn(opposite, [-w2[0], w2[1]]),
                turn([across - dif[0], d[0] - b[0] - dif[1]], [w3[1], w3[0]]),
            ]
        } else {
            [
                turn([dif[0] + b[1] - d[1], im], w1),
                turn(opposite, w2),
                turn([dif[0] - b[1] + d[1], dif[1] + b[0] - d[0]], w3),
            ]
        };
        p[i + quarter] = one;
        p[i + 2 * quarter] = two;
        p[i + 3 * quarter] = three;
    }
}

/// For sizes that are a power of 8.
fn eights(p: &mut [Complex]) {
    let mut size = p.len();
    while size > 1 {
        let step = size / 8;
        for j in 0..step {
            let w = [1, 2, 3, 4, 5, 6, 7].map(|n| angle(n * j, size));
            for first in (j..p.len()).step_by(size) {
                let out = eight(core::array::from_fn(|n| p[first + n * step]));
                p[first] = out[0];
                for n in 1..8 {
                    p[first + n * step] = if j == 0 { out[n] } else { turn(out[n], w[n - 1]) };
                }
            }
        }
        size = step;
    }
}

fn eight(x: [Complex; 8]) -> [Complex; 8] {
    let diagonal = |a: Complex, b: Complex| {
        const C: f32 = core::f32::consts::FRAC_1_SQRT_2;
        ([0, 1].map(|n| fma(a[n], C, b[n])), [0, 1].map(|n| fma(-a[n], C, b[n])))
    };
    let (s0, d0) = (add(x[0], x[4]), sub(x[0], x[4]));
    let (s1, d1) = (add(x[1], x[5]), sub(x[1], x[5]));
    let (s2, d2) = (add(x[2], x[6]), sub(x[2], x[6]));
    let (s3, d3) = (add(x[3], x[7]), sub(x[3], x[7]));
    let (even, odd) = (add(s0, s2), add(s1, s3));
    let (e, o) = (sub(s0, s2), sub(s1, s3));
    let (a, b) = diagonal(sub(d1, d3), d0);
    let (c, d) = diagonal(add(d1, d3), d2);
    [
        add(even, odd),
        [a[0] + c[1], a[1] - c[0]],
        [e[0] + o[1], e[1] - o[0]],
        [b[0] - d[1], b[1] + d[0]],
        sub(even, odd),
        [b[0] + d[1], b[1] - d[0]],
        [e[0] - o[1], e[1] + o[0]],
        [a[0] - c[1], a[1] + c[0]],
    ]
}

/// Bin `k` of the real signal whose even and odd samples went into the FFT as pairs.
fn real_bin(p: &[Complex], k: usize) -> Complex {
    let [a_re, a_im] = p[place(k, p.len())];
    if k == 0 {
        // The original puts the bin at the Nyquist frequency in the imaginary part, and counts
        // it as part of the average.
        let twice = a_im + a_im;
        return [fma(a_re, 2.0, twice) * 0.5, fma(a_re, 2.0, -twice) * 0.5];
    }
    let [b_re, b_im] = p[place(p.len() - k, p.len())];
    let [cos, sin] = angle(k, 2 * p.len());
    let (dif, sum) = (b_re - a_re, b_im + a_im);
    let re = fma(cos, sum, fma(sin, dif, b_re + a_re));
    let im = fma(-sin, sum, fma(cos, dif, a_im - b_im));
    [re * 0.5, im * 0.5]
}

/// The original's `logf`, times log10(e).
fn log10(x: f32) -> f32 {
    /// `m`, and `-ln(m / 256)`.
    const STEPS: [(u32, f32); 25] = [
        (0x155, -0.28670505),
        (0x148, -0.24783616),
        (0x13b, -0.2073952),
        (0x12f, -0.16855536),
        (0x125, -0.13499516),
        (0x11a, -0.09672963),
        (0x111, -0.06429435),
        (0x108, -0.030771658),
        (0x100, 0.0),
        (0xf8, 0.031748697),
        (0xf1, 0.06038051),
        (0xea, 0.08985633),
        (0xe4, 0.115831815),
        (0xdd, 0.14701474),
        (0xd8, 0.16989903),
        (0xd2, 0.19806992),
        (0xcd, 0.22216746),
        (0xc8, 0.24686007),
        (0xc3, 0.27217788),
        (0xbf, 0.29290402),
        (0xba, 0.31943077),
        (0xb6, 0.34117076),
        (0xb2, 0.3633939),
        (0xae, 0.38612214),
        (0xab, 0.40351388),
    ];
    if x < f32::MIN_POSITIVE {
        return f32::NEG_INFINITY;
    }
    let bits = x.to_bits();
    let mut mantissa = bits & 0x7f_ffff | 0x80_0000;
    let mut exponent = (bits >> 23) as i32 - 126;
    if mantissa < 0xc0_0000 {
        mantissa <<= 1;
        exponent -= 1;
    }
    let (factor, ln_step) = STEPS[((mantissa >> 16) as usize + 4) / 8 - 24];
    // The product is close to 1, which is 2^32 here and drops out.
    let r = mantissa.wrapping_mul(factor) as i32 as f32 / (1u64 << 32) as f32;
    const LN_2: i64 = 0x58b9_0bfc;
    let ln_exponent =
        ((((exponent as i64) << 23) * LN_2 + (1 << 31)) >> 32) as f32 / 0x40_0000 as f32;
    let r2 = r * r;
    let tail = r * r2 * (1.0 / 3.0) - r2 * r2 * 0.25;
    let ln = ln_step + (r - (r2 * 0.5 - tail)) + ln_exponent;
    ln * core::f32::consts::LOG10_E
}

/// 10^x for x from 0 to 5.
fn pow10(x: f32) -> f32 {
    let x = x as f64 * 8.0;
    let i = (x as usize).min(EIGHTH_POWERS.len() - 1);
    (EIGHTH_POWERS[i] * exp((x - i as f64) * (LN_10 / 8.0), 14)) as f32
}

const fn exp(x: f64, mut terms: usize) -> f64 {
    const FACTORS: [f64; 32] = {
        let mut out = [1.0; 32];
        let mut n = 1;
        while n < out.len() {
            out[n] = out[n - 1] / n as f64;
            n += 1;
        }
        out
    };
    let mut sum = 0.0;
    while terms > 0 {
        terms -= 1;
        sum = sum * x + FACTORS[terms];
    }
    sum
}

/// 10^(i / 8)
static EIGHTH_POWERS: [f64; 40] = {
    let mut out = [1.0; 40];
    let mut i = 0;
    while i < out.len() {
        out[i] = if i < 8 { exp(i as f64 / 8.0 * LN_10, 32) } else { out[i - 8] * 10.0 };
        i += 1;
    }
    out
};

/// Exact to about 15 decimals from 0 to a full circle.
const fn cos(x: f64) -> f64 {
    let x = if x > PI { x - 2.0 * PI } else { x };
    let (mut sum, mut term, mut n) = (1.0, 1.0, 0.0);
    while n < 30.0 {
        n += 2.0;
        term *= -x * x / (n * (n - 1.0));
        sum += term;
    }
    sum
}

/// The original's tables have rounded decimals.
const fn rounded(x: f64, scale: f64) -> f32 {
    ((x * scale + if x < 0.0 { -0.5 } else { 0.5 }) as i64 as f64 / scale) as f32
}

static COSINES: [f32; MAX_SIZE] = {
    let mut out = [0.0; MAX_SIZE];
    let mut i = 0;
    while i < out.len() {
        out[i] = rounded(cos(2.0 * PI * i as f64 / MAX_SIZE as f64), 1e9);
        i += 1;
    }
    out
};

/// Hann window, zero at both ends.
const fn hann<const N: usize>() -> [f32; N] {
    let mut out = [0.0; N];
    let mut i = 0;
    while i < N {
        let x = 2.0 * PI * i as f64 / (N - 1) as f64;
        // The table for 1024 was made with less precision.
        let v = if N == 1024 {
            0.5 * (1.0 - cos(x as f32 as f64) as f32)
        } else {
            (0.5 * (1.0 - cos(x))) as f32
        };
        out[i] = if N == 1024 && i == 719 { 0.646015 } else { rounded(v as f64, 1e6) };
        i += 1;
    }
    out
}

fn window(size: usize) -> &'static [f32] {
    static HANN_256: [f32; 256] = hann();
    static HANN_512: [f32; 512] = hann();
    static HANN_1024: [f32; 1024] = hann();
    static HANN_2048: [f32; 2048] = hann();
    static HANN_4096: [f32; 4096] = hann();
    match size {
        256 => &HANN_256,
        512 => &HANN_512,
        2048 => &HANN_2048,
        4096 => &HANN_4096,
        _ => &HANN_1024,
    }
}
