//! Shared authoring pose for 2D skeletal assets and animation.

use crate::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointPose2D {
    pub translation: [f32; 2],
    pub rotation_deg: f32,
    pub scale: [f32; 2],
}

impl Default for JointPose2D {
    fn default() -> Self {
        Self { translation: [0.0; 2], rotation_deg: 0.0, scale: [1.0; 2] }
    }
}

impl JointPose2D {
    pub fn is_finite(self) -> bool {
        self.rotation_deg.is_finite() && self.translation.into_iter().chain(self.scale).all(f32::is_finite)
    }

    pub fn to_mat4(self) -> Mat4 {
        let [x, y] = self.translation;
        let [sx, sy] = self.scale;
        Mat4::from_scale_rotation_translation(Vec3::new(sx, sy, 1.0), Quat::from_rotation_z(self.rotation_deg.to_radians()), Vec3::new(x, y, 0.0))
    }
}
