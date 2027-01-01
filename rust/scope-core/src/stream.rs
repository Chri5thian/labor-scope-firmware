//! Keeps the samples of a recording until the computer fetches them.

use scope_protocol::{Frame, Samples};

#[derive(Debug)]
pub struct Stream {
    memory: &'static mut [Frame],
    on: bool,
    /// Where the oldest sample is, and how many there are.
    start: usize,
    len: usize,
    /// Number of the oldest sample.
    first: u32,
    /// Samples that came in since the memory was full.
    lost: u32,
    gaps: u16,
    /// So many samples come before the next gap.
    until_gap: Option<usize>,
}

impl Stream {
    pub const fn new() -> Self {
        Self {
            memory: &mut [],
            on: false,
            start: 0,
            len: 0,
            first: 0,
            lost: 0,
            gaps: 0,
            until_gap: None,
        }
    }

    /// Gives it room for so many samples. Without any it loses them all.
    pub fn use_memory(&mut self, memory: &'static mut [Frame]) {
        self.memory = memory;
        self.stop();
    }

    pub fn begin(&mut self) {
        (self.start, self.len, self.first, self.lost, self.gaps) = (0, 0, 0, 0, 0);
        self.until_gap = None;
        self.on = true;
    }

    pub fn stop(&mut self) {
        self.on = false;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Whether it misses samples, as the computer does not fetch them, or is gone.
    pub fn is_full(&self) -> bool {
        self.lost > 0
    }

    /// The Scope did not sample for a while. A second one before the first is fetched does not count.
    pub fn gap(&mut self) {
        self.until_gap.get_or_insert(self.len);
    }

    pub fn push(&mut self, frame: Frame) {
        if !self.on {
            return;
        }
        // Once full it stays so until all is fetched, so that only the first number of an answer is
        // needed to see what is missing. It also costs no time when the computer is gone.
        if self.lost > 0 || self.len == self.memory.len() {
            self.lost = self.lost.wrapping_add(1).max(1);
            return;
        }
        let at = (self.start + self.len) % self.memory.len();
        self.memory[at] = frame;
        self.len += 1;
    }

    /// Takes out the oldest samples.
    pub fn take(&mut self) -> Samples {
        // Samples from both sides of a gap never go together.
        if self.until_gap == Some(0) {
            self.until_gap = None;
            self.gaps = self.gaps.wrapping_add(1);
        }
        let count = self.len.min(Samples::MOST).min(self.until_gap.unwrap_or(usize::MAX));
        self.until_gap = self.until_gap.map(|left| left - count);
        let frames = (0..count).map(|i| self.memory[(self.start + i) % self.memory.len()]);
        let samples = Samples::new(self.first, self.gaps, (self.len - count) as u16, frames);
        self.first = self.first.wrapping_add(count as u32);
        self.len -= count;
        if self.len == 0 {
            self.start = 0;
            self.first = self.first.wrapping_add(self.lost);
            self.lost = 0;
        } else {
            self.start = (self.start + count) % self.memory.len();
        }
        samples
    }
}

impl Default for Stream {
    fn default() -> Self {
        Self::new()
    }
}
