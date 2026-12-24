pub(crate) fn transition_frames(rate: u32) -> u32 { ((u64::from(rate) + 100) / 200).max(1) as u32 }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct InsertBoundary {
    pub scene: u64,
    pub solo: u64,
    pub session: u64,
}

impl Default for InsertBoundary {
    fn default() -> Self { Self { scene: 0, solo: u64::MAX, session: 0 } }
}

#[derive(Clone, Copy)]
pub(crate) struct InsertRamp {
    start: f32,
    pub target: f32,
    remaining: u32,
}

impl InsertRamp {
    pub fn steady(target: f32) -> Self { Self { start: target, target, remaining: 0 } }

    pub fn is_finished(self) -> bool { self.remaining == 0 }

    pub fn value(self, duration: u32) -> f32 {
        if self.is_finished() { return self.target; }
        let t = (duration - self.remaining) as f32 / duration as f32;
        self.start + (self.target - self.start) * t
    }

    pub fn retarget(&mut self, target: f32, duration: u32) {
        if self.target != target { *self = Self { start: self.value(duration), target, remaining: duration }; }
    }

    pub fn advance(&mut self) { self.remaining = self.remaining.saturating_sub(1); }

    pub fn advance_by(&mut self, count: usize) {
        let step = count.min(u32::MAX as usize) as u32;
        self.remaining = self.remaining.saturating_sub(step);
    }
}
