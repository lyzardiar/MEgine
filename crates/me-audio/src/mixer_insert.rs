pub(crate) fn transition_frames(rate: u32) -> u32 {
    ((u64::from(rate) + 100) / 200).max(1) as u32
}

pub(crate) fn suppress_denormal(sample: f32) -> f32 {
    if !sample.is_finite() || sample.abs() < 1e-20 { 0.0 } else { sample }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct InsertBoundary {
    pub scene: u64,
    pub solo: u64,
    pub session: u64,
}

impl Default for InsertBoundary {
    fn default() -> Self {
        Self { scene: 0, solo: u64::MAX, session: 0 }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct InsertRamp {
    start: f32,
    pub target: f32,
    remaining: u32,
}

impl InsertRamp {
    pub fn steady(target: f32) -> Self {
        Self { start: target, target, remaining: 0 }
    }

    pub fn is_finished(self) -> bool {
        self.remaining == 0
    }

    pub fn value(self, duration: u32) -> f32 {
        if self.is_finished() || duration == 0 {
            return self.target;
        }
        let t = (duration - self.remaining) as f32 / duration as f32;
        self.start + (self.target - self.start) * t
    }

    pub fn retarget(&mut self, target: f32, duration: u32) {
        if self.target != target {
            *self = Self { start: self.value(duration), target, remaining: duration };
        }
    }

    pub fn advance(&mut self) {
        self.remaining = self.remaining.saturating_sub(1);
    }

    pub fn advance_by(&mut self, count: usize) {
        let step = count.min(u32::MAX as usize) as u32;
        self.remaining = self.remaining.saturating_sub(step);
    }
}

/// Shared serial latching, session/scene boundary handling, and bypass ramp state for inserts.
pub(crate) struct InsertShell<D: Copy> {
    pub target: D,
    pub serial: u64,
    pub boundary: InsertBoundary,
    pub rate: u32,
    pub duration: u32,
    pub enabled: InsertRamp,
}

impl<D: Copy> InsertShell<D> {
    pub fn new(target: D, serial: u64, rate: u32, bypass: bool) -> Self {
        Self {
            target,
            serial,
            boundary: InsertBoundary::default(),
            rate,
            duration: transition_frames(rate),
            enabled: InsertRamp::steady(if bypass { 0.0 } else { 1.0 }),
        }
    }

    pub fn is_bypassed(&self) -> bool {
        self.enabled.is_finished() && self.enabled.target == 0.0
    }

    pub fn latch(&mut self, command: Option<(u64, D)>, bypass: impl FnOnce(D) -> bool) -> Option<(D, D)> {
        let (serial, target) = command?;
        if serial <= self.serial {
            return None;
        }
        let prev = self.target;
        self.target = target;
        self.serial = serial;
        self.enabled.retarget(if bypass(target) { 0.0 } else { 1.0 }, self.duration);
        Some((prev, target))
    }

    pub fn check_boundary(&mut self, boundary: InsertBoundary) -> Option<bool> {
        if boundary == self.boundary {
            return None;
        }
        let new_session = boundary.session != self.boundary.session;
        self.boundary = boundary;
        if new_session {
            self.enabled = InsertRamp::steady(self.enabled.target);
        }
        Some(new_session)
    }
}
