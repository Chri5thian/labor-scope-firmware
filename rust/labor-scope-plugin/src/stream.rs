//! From the clock of the Scope to that of the music program. The Scope makes about 48048 samples a
//! second, and no two clocks are the same, so the speed follows how many samples wait.

use std::f64::consts::PI;

use labor_scope::{Frame, trace::SAMPLE_RATE};
use rtrb::Consumer;

/// A longer filter keeps more of the highest tones, and adds half its length to the delay.
const TAPS: usize = 64;
const PHASES: usize = 256;
/// So many samples stay in reserve: 3 ms, and more once that was not enough.
const RESERVE: f64 = 144.0;
const MOST_RESERVE: f64 = 960.0;
/// How much faster for each sample too many. Slow, so that nobody hears it: one cent is 0.0006.
const FOLLOW: f64 = 4e-6;
const MOST_FOLLOW: f64 = 1e-3;

pub struct Stream {
    samples: Consumer<Frame>,
    /// For each place between two samples, the weights of those around it.
    filter: Box<[[f32; TAPS]]>,
    /// The last samples, twice, so that they are always in a row somewhere.
    last: [[f32; 2]; 2 * TAPS],
    at: usize,
    /// How far the next output is past the middle of `last`.
    place: f64,
    /// Samples of the Scope for one of the music program.
    step: f64,
    speed: f64,
    /// The music program asks for at most this many samples of the Scope at a time.
    block: f64,
    reserve: f64,
    /// The fewest samples that waited after a block, in the time of `watched`.
    fewest: usize,
    watched: usize,
    rate: f64,
    playing: bool,
}

impl Stream {
    pub fn new(samples: Consumer<Frame>, rate: f64, most_frames: usize) -> Self {
        let step = SAMPLE_RATE / rate;
        Self {
            samples,
            filter: filter(1.0 / step),
            last: [[0.0; 2]; 2 * TAPS],
            at: 0,
            place: 0.0,
            step,
            speed: 1.0,
            block: most_frames as f64 * step,
            reserve: RESERVE,
            fewest: usize::MAX,
            watched: 0,
            rate,
            playing: false,
        }
    }

    /// Fills both with the next samples. `pick` takes left and right out of the three channels.
    pub fn fill(&mut self, left: &mut [f32], right: &mut [f32], pick: impl Fn(&Frame) -> [i16; 2]) {
        let wanted = (self.block + self.reserve) as usize;
        let waiting = self.samples.slots();
        if !self.playing && waiting >= wanted || waiting > 2 * wanted + 2400 {
            // What is too old would only be a delay that stays.
            for _ in wanted..waiting {
                self.samples.pop().ok();
            }
            self.playing = true;
            (self.fewest, self.watched, self.speed) = (usize::MAX, 0, 1.0);
            self.place = 0.0;
        }
        for (left, right) in left.iter_mut().zip(right) {
            [*left, *right] = if self.playing { self.next(&pick) } else { [0.0; 2] };
        }
        self.follow(left.len());
    }

    fn next(&mut self, pick: impl Fn(&Frame) -> [i16; 2]) -> [f32; 2] {
        while self.place >= 1.0 {
            let Ok(frame) = self.samples.pop() else {
                self.playing = false;
                self.reserve = (self.reserve * 1.5).min(MOST_RESERVE);
                self.last = [[0.0; 2]; 2 * TAPS];
                return [0.0; 2];
            };
            // 10 V is full scale, as in a recording.
            let frame = pick(&frame).map(|mv| mv as f32 / 10_000.0);
            (self.last[self.at], self.last[self.at + TAPS]) = (frame, frame);
            self.at = (self.at + 1) % TAPS;
            self.place -= 1.0;
        }
        let place = self.place * PHASES as f64;
        let (phase, part) = (place as usize, place.fract() as f32);
        let mut out = [0.0; 2];
        let weights = self.filter[phase].iter().zip(&self.filter[phase + 1]);
        for (frame, (a, b)) in self.last[self.at..][..TAPS].iter().zip(weights) {
            let weight = a + (b - a) * part;
            out[0] += frame[0] * weight;
            out[1] += frame[1] * weight;
        }
        self.place += self.step * self.speed;
        out
    }

    /// Twice a second: a little faster with too many samples in reserve, or slower with too few.
    fn follow(&mut self, frames: usize) {
        if !self.playing {
            return;
        }
        self.fewest = self.fewest.min(self.samples.slots());
        self.watched += frames;
        if self.watched as f64 > self.rate / 2.0 {
            let more = (self.fewest as f64 - self.reserve) * FOLLOW;
            self.speed = 1.0 + more.clamp(-MOST_FOLLOW, MOST_FOLLOW);
            (self.fewest, self.watched) = (usize::MAX, 0);
        }
    }
}

/// A windowed sinc for each place. `ratio` is the output rate divided by the input rate: below 1, tones
/// that are too high for the output must go.
fn filter(ratio: f64) -> Box<[[f32; TAPS]]> {
    let half = TAPS as f64 / 2.0;
    let pass = 0.92 * ratio.min(1.0);
    let row = |phase: usize| {
        let place = half - 1.0 + phase as f64 / PHASES as f64;
        let weights: [f64; TAPS] = std::array::from_fn(|tap| {
            let x = tap as f64 - place;
            let sinc = if x == 0.0 { pass } else { (PI * pass * x).sin() / (PI * x) };
            // Blackman
            let w = (x / half).clamp(-1.0, 1.0) * PI;
            sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
        });
        let sum: f64 = weights.iter().sum();
        weights.map(|weight| (weight / sum) as f32)
    };
    (0..=PHASES).map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    /// Plays a tone through it in blocks. The Scope's clock is `off` from what it should be, and
    /// its samples come in groups, `late` seconds late at times.
    fn play(
        rate: f64,
        block: usize,
        off: f64,
        late: f64,
        seconds: f64,
        hertz: f64,
    ) -> Vec<[f32; 2]> {
        let (mut scope, samples) = RingBuffer::new(24_000);
        let mut stream = Stream::new(samples, rate, block);
        let (mut sent, mut out) = (0, Vec::new());
        let true_rate = SAMPLE_RATE * (1.0 + off);
        for n in 1..=(seconds * rate) as usize / block {
            let time = (n * block) as f64 / rate - if n % 7 == 3 { late } else { 0.0 };
            let due = (time * true_rate / 40.0) as i64 * 40;
            while sent < due {
                let wave = (sent as f64 * hertz / true_rate * 2.0 * PI).sin() * 5000.0;
                scope.push([wave as i16, 1000, -2000]).ok();
                sent += 1;
            }
            let (mut left, mut right) = (vec![9.0; block], vec![9.0; block]);
            stream.fill(&mut left, &mut right, |frame| [frame[0], frame[1]]);
            out.extend(left.into_iter().zip(right).map(|(l, r)| [l, r]));
        }
        out
    }

    /// Level of the tone, and of all that is not the tone. Needs a whole number of waves.
    fn tone(out: &[[f32; 2]], rate: f64, hertz: f64) -> (f64, f64) {
        let fit = |hertz: f64| {
            let (mut s, mut c, mut all) = (0.0, 0.0, 0.0);
            for (i, [x, _]) in out.iter().enumerate() {
                let (sin, cos) = (i as f64 * hertz / rate * 2.0 * PI).sin_cos();
                (s, c, all) = (s + *x as f64 * sin, c + *x as f64 * cos, all + (*x as f64).powi(2));
            }
            let n = out.len() as f64;
            let level = (s * s + c * c).sqrt() * 2.0 / n;
            (level, (all / n - level * level / 2.0).max(0.0).sqrt())
        };
        // The speed may be a little off.
        let best = |near: f64, step: f64| {
            let all = (-50..=50).map(|i| near * (1.0 + i as f64 * step));
            all.min_by(|a, b| fit(*a).1.total_cmp(&fit(*b).1)).unwrap()
        };
        fit(best(best(best(hertz, 2e-5), 5e-7), 2e-8))
    }

    #[test]
    fn keeps_tones_clean_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for hertz in [100.0, 1000.0, 15_000.0] {
                let out = play(rate, 256, 0.0, 0.0, 6.0, hertz);
                // The speed changes twice a second, so not in all of these.
                let parts = out[out.len() - rate as usize..].chunks(rate as usize / 10);
                let parts = parts.map(|part| tone(part, rate, hertz));
                let (level, rest) = parts.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                assert!((level - 0.5).abs() < 0.01, "{rate} {hertz}: level {level}");
                // The Scope itself has 0.0006 of noise.
                assert!(rest < 0.0006, "{rate} {hertz}: rest {rest}");
            }
        }
    }

    #[test]
    fn never_stops_with_clocks_that_differ() {
        for block in [64, 441, 1024] {
            for off in [-3e-4, 0.0, 3e-4] {
                let out = play(48_000.0, block, off, 0.002, 60.0, 200.0);
                // The second channel has a steady voltage, so 0 is a hole.
                let start = out.iter().position(|x| x[1] != 0.0).unwrap();
                assert!(start < 3 * block + 1500, "{block}: starts after {start}");
                let hole = out[start + 200..].iter().position(|x| (x[1] - 0.1).abs() > 1e-4);
                assert_eq!(hole, None, "{block} {off}");
            }
        }
    }

    #[test]
    fn takes_more_reserve_when_the_samples_come_very_late() {
        let out = play(48_000.0, 128, 0.0, 0.008, 60.0, 200.0);
        let end = &out[out.len() / 2..];
        assert!(end.iter().all(|x| (x[1] - 0.1).abs() < 1e-4));
    }

    #[test]
    fn does_not_stay_late() {
        let (mut scope, samples) = RingBuffer::new(24_000);
        let mut stream = Stream::new(samples, 48_000.0, 256);
        (0..20_000).for_each(|_| scope.push([0; 3]).unwrap());
        stream.fill(&mut [0.0; 256], &mut [0.0; 256], |frame| [frame[0]; 2]);
        assert!(stream.samples.slots() < 200);
    }
}
