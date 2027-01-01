//! Positions that move together to their targets, slower towards the end.

/// Like [`crate::menu::Slide`], for `N` positions in `MS` milliseconds. The target may change
/// during a move without starting a new one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glide<const N: usize, const MS: u32> {
    pub now: [i16; N],
    pub target: [i16; N],
    from: [i16; N],
    started: u32,
    clock: u32,
    moving: bool,
}

impl<const N: usize, const MS: u32> Glide<N, MS> {
    pub const fn new() -> Self {
        Self { now: [0; N], target: [0; N], from: [0; N], started: 0, clock: 0, moving: false }
    }

    /// Starts a move to `target`, from the last [`Glide::update`] on.
    pub fn start(&mut self) {
        (self.from, self.started, self.moving) = (self.now, self.clock, true);
    }

    /// Call once at the start of every frame.
    pub fn update(&mut self, time: u32) {
        const ONE: u32 = 0x10000;
        self.clock = time;
        // As in `Slide`, a running move stands still when the clock runs over.
        if !self.moving || time < self.started {
            return;
        }
        let elapsed = time - self.started;
        self.moving = elapsed < MS;
        let left = ONE - elapsed.min(MS) * ONE / MS;
        // Without any time elapsed this wraps to the end position, as in the original.
        let part = (ONE - (left.wrapping_mul(left) >> 16)) as i32;
        for ((now, from), to) in self.now.iter_mut().zip(self.from).zip(self.target) {
            *now = from + ((part * (to - from) as i32) >> 16) as i16;
        }
    }
}
