//! A recording in memory: every sample of all channels, fast to look at from far and near.

use std::ops::Range;

use crate::{
    link::Batch,
    trace::{CHANNELS, Measured, SAMPLE_RATE},
};
use scope_protocol::Frame;

/// Samples that share one lowest and highest value.
const BLOCK: usize = 256;
/// Above this a mean, RMS or frequency is not worth the wait: 21 seconds.
const LONG: usize = 1_000_000;

/// Where samples are missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The first sample after it.
    pub at: usize,
    /// How many are missing, filled up with the value before. None if the Scope does not know.
    pub lost: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    frames: Vec<Frame>,
    /// Lowest and highest of each whole block.
    blocks: Vec<[(i16, i16); CHANNELS]>,
    pub gaps: Vec<Gap>,
}

fn widen((low, high): (i16, i16), value: i16) -> (i16, i16) {
    (low.min(value), high.max(value))
}

const NOTHING: (i16, i16) = (i16::MAX, i16::MIN);

impl Timeline {
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn seconds(&self) -> f64 {
        self.len() as f64 / SAMPLE_RATE
    }

    /// Millivolts at the inputs, one of each channel per sample.
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn add(&mut self, batch: &Batch) {
        if batch.lost > 0 {
            let last = self.frames.last().copied().unwrap_or_default();
            for _ in 0..batch.lost {
                self.push(last);
            }
        }
        let lost = (batch.lost > 0).then_some(Some(batch.lost));
        let gaps = lost.into_iter().chain(batch.gap.then_some(None));
        self.gaps.extend(gaps.map(|lost| Gap { at: self.frames.len(), lost }));
        batch.frames.iter().for_each(|&frame| self.push(frame));
    }

    fn push(&mut self, frame: Frame) {
        self.frames.push(frame);
        if let (last, []) = self.frames.as_chunks::<BLOCK>()
            && let Some(block) = last.last()
        {
            let extremes = |ch| block.iter().map(|f| f[ch]).fold(NOTHING, widen);
            self.blocks.push(std::array::from_fn(extremes));
        }
    }

    /// Lowest and highest millivolts in a range of samples. None if there are none.
    pub fn extremes(&self, channel: usize, range: Range<usize>) -> Option<(i16, i16)> {
        let end = range.end.min(self.len());
        let start = range.start.min(end);
        let plain = |range: Range<usize>, from| {
            self.frames[range].iter().map(|f| f[channel]).fold(from, widen)
        };
        let (first, last) = (start.div_ceil(BLOCK), end / BLOCK);
        let found = if first >= last {
            plain(start..end, NOTHING)
        } else {
            let edges = plain(last * BLOCK..end, plain(start..first * BLOCK, NOTHING));
            self.blocks[first..last]
                .iter()
                .fold(edges, |(l, h), block| (l.min(block[channel].0), h.max(block[channel].1)))
        };
        (start < end).then_some(found)
    }

    /// Measures a range of samples. None if there are none. In a long range only the lowest and
    /// highest values are certain.
    pub fn measure(&self, channel: usize, range: Range<usize>) -> Option<Measured> {
        let (low, high) = self.extremes(channel, range.clone())?;
        if range.len() > LONG {
            return Some(Measured::span(low as f32 / 1000.0, high as f32 / 1000.0));
        }
        let samples = &self.frames[range.start..range.end.min(self.len())];
        let volts = samples.iter().map(|frame| frame[channel] as f32 / 1000.0);
        Some(Measured::of(volts.map(|v| (v, v)), 1.0 / SAMPLE_RATE, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(frames: Vec<Frame>, lost: u64, gap: bool) -> Batch {
        Batch { frames, lost, gap }
    }

    #[test]
    fn extremes_are_those_of_the_samples() {
        let value = |i: usize| ((i * 7919) % 4001) as i16 - 2000;
        let mut timeline = Timeline::default();
        let frames: Vec<_> = (0..2000).map(|i| [value(i), -value(i), i as i16]).collect();
        for part in frames.chunks(126) {
            timeline.add(&batch(part.to_vec(), 0, false));
        }
        assert_eq!(timeline.frames(), frames);
        for start in (0..2000).step_by(37) {
            for end in [start, start + 1, start + 255, start + 256, start + 700, 2000, 9000] {
                for ch in 0..CHANNELS {
                    let slow = frames[start..end.min(2000)].iter().map(|f| f[ch]);
                    let slow = slow.clone().min().zip(slow.max());
                    assert_eq!(timeline.extremes(ch, start..end), slow, "{start}..{end}");
                }
            }
        }
        assert_eq!(timeline.extremes(0, 5000..6000), None);
    }

    #[test]
    fn missing_samples_keep_the_time_right() {
        let mut timeline = Timeline::default();
        timeline.add(&batch(vec![[1, 2, 3]; 10], 0, false));
        timeline.add(&batch(vec![[9; 3]; 5], 300, false));
        timeline.add(&batch(vec![[8; 3]; 5], 0, true));
        assert_eq!(timeline.len(), 320);
        assert_eq!(timeline.frames()[309..311], [[1, 2, 3], [9; 3]]);
        let gaps = [Gap { at: 310, lost: Some(300) }, Gap { at: 315, lost: None }];
        assert_eq!(timeline.gaps, gaps);
    }

    #[test]
    fn measures_a_part() {
        let sine = |i: usize| {
            let t = i as f64 / SAMPLE_RATE;
            (3000.0 * (t * 440.0 * std::f64::consts::TAU).sin()) as i16
        };
        let mut timeline = Timeline::default();
        timeline.add(&batch((0..50_000).map(|i| [sine(i), 1500, 0]).collect(), 0, false));
        let m = timeline.measure(0, 1000..49_000).unwrap();
        assert!((m.frequency.unwrap() - 440.0).abs() < 0.1, "{m:?}");
        assert!((m.rms.unwrap() - 2.121).abs() < 0.01 && m.mean.unwrap().abs() < 0.01, "{m:?}");
        assert_eq!(timeline.measure(1, 0..100).unwrap().mean, Some(1.5));
        assert!(timeline.measure(0, 50_000..50_001).is_none());
        timeline.add(&batch(vec![[7, 7, 7]; LONG], 0, false));
        let long = timeline.measure(0, 0..timeline.len()).unwrap();
        assert!((long.peak_to_peak - 6.0).abs() < 0.01 && long.rms.is_none(), "{long:?}");
    }
}
