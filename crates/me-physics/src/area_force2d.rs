use me_base::Vec2;
use me_ecs::{Component, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Archive, RkyvDeserialize, RkyvSerialize, Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AreaDirectionalForce2D {
    pub enabled: bool,
    pub direction_degrees: f32,
    pub force_newtons: f32,
    pub affected_layers: u32,
}

impl Default for AreaDirectionalForce2D {
    fn default() -> Self {
        Self { enabled: true, direction_degrees: 0.0, force_newtons: 0.0, affected_layers: u32::MAX }
    }
}

impl AreaDirectionalForce2D {
    pub fn normalized(mut self) -> Self {
        self.direction_degrees = if self.direction_degrees.is_finite() { self.direction_degrees.rem_euclid(360.0) } else { 0.0 };
        if self.direction_degrees == 0.0 || self.direction_degrees == 360.0 { self.direction_degrees = 0.0; }
        if !self.force_newtons.is_finite() || self.force_newtons <= 0.0 { self.force_newtons = 0.0; }
        self
    }

    pub fn is_normalized(self) -> bool {
        let normalized = self.normalized();
        self.direction_degrees.to_bits() == normalized.direction_degrees.to_bits() && self.force_newtons.to_bits() == normalized.force_newtons.to_bits()
    }

    /// `physical_angle_radians` comes from the effective Collider2D pose (including mirrored ancestors).
    pub fn world_direction(self, physical_angle_radians: f32) -> Vec2 {
        let local = f64::from(self.normalized().direction_degrees);
        let physical = f64::from(physical_angle_radians.to_degrees());
        // Strip the authored half-turn before adding the body angle. Opposite authored
        // angles then evaluate the same trigonometry even under the same rotated parent.
        let world = (local % 180.0 + if physical.is_finite() { physical } else { 0.0 }).rem_euclid(360.0);
        let world_reversed = (180.0..360.0).contains(&world);
        let half = if world_reversed { world - 180.0 } else { world % 360.0 };
        let unit = match half {
            0.0 => Vec2::X,
            90.0 => Vec2::Y,
            _ => { let (sin, cos) = half.to_radians().sin_cos(); Vec2::new(cos as f32, sin as f32) }
        };
        if world_reversed ^ (local >= 180.0) { -unit } else { unit }
    }
}
