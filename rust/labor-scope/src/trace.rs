//! What the Scope sends: the picture on its scope screen, as the lowest and highest value per
//! column. The range, offset and time are not in it. Version 2 sends them apart, and for the
//! original firmware the user has to say them: [`Setup`].

use rmcp::schemars;

pub use scope_protocol::CHANNELS;

pub const COLUMNS: usize = 512;
/// Bytes of one whole picture.
pub const BYTES: usize = CHANNELS * 2 * COLUMNS * 2;
/// Samples per second. The Scope aims for 48000, but its clock divider gives this.
pub const SAMPLE_RATE: f64 = 48_000_000.0 / 333.0 / 3.0;
/// The Scope's Range settings, in volts per grid line.
pub const RANGES: [f32; 8] = [5.0, 4.0, 3.0, 2.0, 1.0, 0.5, 0.2, 0.1];
pub const WIDTHS: [usize; 3] = [128, 256, 512];

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    /// Lowest and highest value per column, in millivolts after range and offset.
    columns: Box<[[[i16; COLUMNS]; 2]; CHANNELS]>,
    /// The Scope captured a new picture during the transfer, so parts can be of two pictures.
    pub torn: bool,
    /// How the picture was made, if the Scope says so.
    pub setup: Option<Setup>,
}

impl Trace {
    pub fn from_bytes(bytes: &[u8; BYTES]) -> Self {
        let mut values = bytes.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b));
        let mut columns = Box::new([[[0; COLUMNS]; 2]; CHANNELS]);
        for (to, from) in columns.as_flattened_mut().as_flattened_mut().iter_mut().zip(&mut values)
        {
            *to = from;
        }
        Self { columns, torn: false, setup: None }
    }

    /// Whether the values are the same, torn or not.
    pub fn same_picture(&self, other: &Self) -> bool {
        self.columns == other.columns
    }

    /// The last column that the Scope has drawn since `before`, if it is drawing column by
    /// column: then the columns that differ are close to each other.
    pub fn drawn_since(&self, before: &Self, width: usize) -> Option<usize> {
        let differs = |&i: &usize| {
            self.columns
                .as_flattened()
                .iter()
                .zip(before.columns.as_flattened())
                .any(|(a, b)| a[i] != b[i])
        };
        let changed: Vec<_> = (0..width).filter(differs).collect();
        // The drawing starts over at the left, so the last one comes before the largest gap.
        let gap = |&i: &usize| {
            let next = changed[(i + 1) % changed.len()];
            (next + width - changed[i] - 1) % width
        };
        let last = (0..changed.len()).max_by_key(gap)?;
        (width - gap(&last) <= width / 2).then_some(changed[last])
    }

    /// Replaces the columns up to and including `last` by those of `other`.
    pub fn copy_until(&mut self, last: usize, other: &Self) {
        let to = self.columns.as_flattened_mut().iter_mut();
        for (to, from) in to.zip(other.columns.as_flattened()) {
            to[..=last].copy_from_slice(&from[..=last]);
        }
    }

    /// The Scope Width setting as far as it shows: columns that were never in use are exactly 0,
    /// and a real input always has some noise.
    pub fn used_width(&self) -> usize {
        let rows = self.columns.as_flattened();
        let empty = |from: usize| rows.iter().all(|row| row[from..].iter().all(|v| *v == 0));
        if empty(0) {
            return COLUMNS;
        }
        WIDTHS.into_iter().find(|width| empty(*width)).unwrap_or(COLUMNS)
    }

    /// The Scope sends 16 bits, and cuts off what does not fit. Panics if the width is above [`COLUMNS`].
    pub fn clipped(&self, channel: usize, setup: &Setup) -> bool {
        let limits = [i16::MIN, i16::MAX];
        self.columns[channel].iter().any(|v| v[..setup.width].iter().any(|v| limits.contains(v)))
    }

    /// Lowest and highest volts per column at the input of `channel`.
    pub fn volts(&self, channel: usize, setup: &Setup) -> impl Iterator<Item = (f32, f32)> {
        let [low, high] = &self.columns[channel];
        let (mut low, mut high) = (low, high);
        // With one sample per column both rows are the same, unless a new picture came in between.
        // Then the lowest value is often above the highest one. If not, the Scope has another Time.
        let count = |wrong: fn(&i16, &i16) -> bool| {
            low.iter().zip(high).take(setup.width).filter(|(l, h)| wrong(l, h)).count()
        };
        if setup.time_ms == 1 && count(i16::gt) * 8 > count(i16::ne) {
            // These rows are each sent in one piece up to 256 columns, so they are never mixed.
            let one = if channel == 1 { high } else { low };
            (low, high) = (one, one);
        }
        let Input { range, offset } = setup.inputs[channel];
        // The Scope scales by 5 V / range and then adds the offset.
        let volts = move |v: i16| (v as f32 / 1000.0 - offset) * (range / RANGES[0]);
        low.iter()
            .zip(high)
            .take(setup.width)
            .map(move |(&l, &h)| (volts(l.min(h)), volts(l.max(h))))
    }
}

/// How one channel is set on the Scope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// Volts per grid line, one of [`RANGES`].
    pub range: f32,
    pub offset: f32,
}

/// The settings on the Scope that say what its picture means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub inputs: [Input; CHANNELS],
    /// The Time setting in milliseconds, which is also the samples per column.
    pub time_ms: u16,
    /// Columns in use, one of [`WIDTHS`].
    pub width: usize,
}

impl Default for Setup {
    /// The Scope's own start values.
    fn default() -> Self {
        Self {
            inputs: [Input { range: RANGES[0], offset: 0.0 }; CHANNELS],
            time_ms: 1,
            width: COLUMNS,
        }
    }
}

impl Setup {
    /// What the Scope says itself, or else this one, with a smaller width if the Scope uses fewer
    /// columns.
    pub fn fitted(self, trace: &Trace) -> Self {
        trace.setup.unwrap_or_else(|| Self { width: self.width.min(trace.used_width()), ..self })
    }

    pub fn seconds_per_column(&self) -> f64 {
        self.time_ms as f64 / SAMPLE_RATE
    }
}

/// Measurements of one channel over the whole picture, in volts and hertz.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct Measured {
    pub min: f32,
    pub max: f32,
    pub peak_to_peak: f32,
    /// None if the Time setting is too slow for this signal: there is only a lowest and a highest
    /// value per column, and the mean can be too far from their middle. The same goes for `rms`
    /// and `frequency`.
    pub mean: Option<f32>,
    pub rms: Option<f32>,
    /// Also None without at least two whole periods.
    pub frequency: Option<f64>,
    /// The signal is larger than the Range setting allows, so the real minimum or maximum is
    /// further out.
    pub clipped: bool,
}

/// Volts of noise on an input without a cable, measured on a Scope: 0.06 in one picture, 0.13 in
/// many. Smaller differences do not count.
const NOISE: f64 = 0.1;

impl Measured {
    /// Of a channel, from 0. Panics if the width is above [`COLUMNS`].
    pub fn new(trace: &Trace, channel: usize, setup: &Setup) -> Self {
        let clipped = trace.clipped(channel, setup);
        Self::of(trace.volts(channel, setup), setup.seconds_per_column(), clipped)
    }

    /// When only the lowest and highest volts are known.
    pub fn span(min: f32, max: f32) -> Self {
        let (mean, rms, frequency) = (None, None, None);
        Self { min, max, peak_to_peak: max - min, mean, rms, frequency, clipped: false }
    }

    /// Measures the lowest and highest volts of steps in a row, which each take `seconds`.
    pub fn of(steps: impl Iterator<Item = (f32, f32)>, seconds: f64, clipped: bool) -> Self {
        let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut sum, mut heights) = (0.0f64, 0.0f64);
        let (mut least, mut most) = (0.0f64, 0.0f64);
        let mut middles = Vec::with_capacity(steps.size_hint().0);
        for (low, high) in steps {
            (min, max) = (min.min(low), max.max(high));
            let (low, high) = (low as f64, high as f64);
            let middle = (low + high) / 2.0;
            sum += middle;
            heights += high - low;
            // The squares of the values nearest to and furthest from zero.
            least += low.max(-high).max(0.0).powi(2);
            most += low.abs().max(high.abs()).powi(2);
            middles.push(middle);
        }
        let count = middles.len() as f64;
        // The signal can be anywhere between the lowest and highest value of a column.
        let unknown = heights / count;
        let sure = |unknown: f64, allowed: f64| unknown <= allowed.max(NOISE);
        let peak_to_peak = (max - min) as f64;
        let mean = sum / count;
        let (least, most) = ((least / count).sqrt(), (most / count).sqrt());
        let rms = (least + most) / 2.0;
        Self {
            min,
            max,
            peak_to_peak: max - min,
            mean: (!clipped && sure(unknown, (peak_to_peak / 20.0).max(mean.abs() / 10.0)))
                .then_some(mean as f32),
            rms: (!clipped && sure(most - least, rms / 5.0)).then_some(rms as f32),
            frequency: periods_per_column(&middles)
                .filter(|_| sure(unknown, peak_to_peak / 4.0))
                .map(|f| f / seconds),
            clipped,
        }
    }
}

/// Measures between crossings of the middle, both upwards and downwards, so that two waves are
/// enough. One only counts after the signal was in the quarter on the other side, so noise does not
/// add any. A picture that is drawn column by column has a jump where the new part ends, so a period
/// that differs from most others does not count.
fn periods_per_column(values: &[f64]) -> Option<f64> {
    let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    if high - low < NOISE {
        return None;
    }
    let (middle, quarter) = ((low + high) / 2.0, (high - low) / 4.0);
    let mut periods = Vec::new();
    for up in [1.0, -1.0] {
        let (mut armed, mut last) = (false, None);
        for (i, pair) in values.windows(2).enumerate() {
            let [from, to] = [pair[0], pair[1]].map(|value| (value - middle) * up);
            armed |= from < -quarter;
            if armed && to >= 0.0 {
                let at = i as f64 + (-from / (to - from)).clamp(0.0, 1.0);
                periods.extend(last.replace(at).map(|last| at - last));
                armed = false;
            }
        }
    }
    periods.sort_by(f64::total_cmp);
    let (count, usual) = (periods.len(), *periods.get(periods.len() / 2)?);
    periods.retain(|period| (period - usual).abs() < usual / 10.0);
    let enough = periods.len() > 1 && periods.len() * 2 > count;
    enough.then(|| periods.len() as f64 / periods.iter().sum::<f64>())
}

/// The columns as the Scope draws them: upright bars, each made longer until it touches the one before
/// it, so that steep signals have no gaps.
pub(crate) fn joined(
    columns: impl Iterator<Item = (f32, f32)>,
) -> impl Iterator<Item = (f32, f32)> {
    columns.scan(None, |last, (low, high)| {
        let (last_low, last_high) = last.unwrap_or((low, high));
        *last = Some((low.min(last_high), high.max(last_low)));
        *last
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_touch_as_on_the_scope() {
        let joined = |columns: &[(f32, f32)]| joined(columns.iter().copied()).collect::<Vec<_>>();
        assert_eq!(
            joined(&[(0., 0.), (5., 6.), (1., 2.), (1., 2.)]),
            [(0., 0.), (0., 6.), (1., 2.), (1., 2.)]
        );
        assert_eq!(joined(&[(3., 4.), (0., 1.)]), [(3., 4.), (0., 3.)]);
    }
}
