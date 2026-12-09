use me_ecs::{Component, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Archive, RkyvDeserialize, RkyvSerialize, Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstantForce2D {
    pub enabled: bool,
    pub world_force: [f32; 2],
    pub local_force: [f32; 2],
    pub torque: f32,
}

impl Default for ConstantForce2D {
    fn default() -> Self { Self { enabled: true, world_force: [0.0; 2], local_force: [0.0; 2], torque: 0.0 } }
}

impl ConstantForce2D {
    pub fn normalized(self) -> Self {
        Self { enabled: self.enabled, world_force: self.world_force.map(finite_scalar), local_force: self.local_force.map(finite_scalar), torque: finite_scalar(self.torque) }
    }

    pub fn is_normalized(self) -> bool {
        let normalized = self.normalized();
        self.world_force.map(f32::to_bits) == normalized.world_force.map(f32::to_bits)
            && self.local_force.map(f32::to_bits) == normalized.local_force.map(f32::to_bits)
            && self.torque.to_bits() == normalized.torque.to_bits()
    }
}

fn finite_scalar(value: f32) -> f32 {
    if value.is_finite() && value != 0.0 { value } else { 0.0 }
}
