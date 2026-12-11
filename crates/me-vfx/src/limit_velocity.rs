//! Per-fixed-step speed limit in the particle's simulation space.

use me_base::Vec3;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleLimitVelocity2D {
    pub enabled: bool,
    pub speed_limit: f32,
    pub dampen: f32,
}

impl Default for ParticleLimitVelocity2D {
    fn default() -> Self { Self { enabled: false, speed_limit: 1.0, dampen: 1.0 } }
}

impl ParticleLimitVelocity2D {
    pub fn is_default(&self) -> bool { *self == Self::default() }

    pub(crate) fn apply(self, velocity: &mut Vec3) {
        if !self.enabled || self.dampen == 0.0 || !velocity.is_finite() { return; }
        let (x, y) = (f64::from(velocity.x), f64::from(velocity.y));
        let speed = (x * x + y * y).sqrt();
        let limit = f64::from(self.speed_limit);
        if speed <= limit { return; }
        if self.speed_limit == 0.0 && self.dampen == 1.0 {
            velocity.x = 0.0;
            velocity.y = 0.0;
            return;
        }
        let scale = (limit + (1.0 - f64::from(self.dampen)) * (speed - limit)) / speed;
        velocity.x = (x * scale) as f32;
        velocity.y = (y * scale) as f32;
    }
}
