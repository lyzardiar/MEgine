//! Geometry report from the same evaluated mesh used for Sprite rendering.
use super::{IkEffector2D, SpriteIk2D};
use crate::sprite_skin::SpriteSkinEvaluation2D;
use me_base::Vec3;
use serde::Serialize;

#[derive(Serialize)]
pub struct SpriteIkGeometry2D {
    pub joints: Vec<SpriteIkJointSample2D>,
    pub effectors: Vec<SpriteIkEffectorSample2D>,
    pub vertices: Vec<[f32; 3]>,
}

#[derive(Serialize)]
pub struct SpriteIkJointSample2D {
    pub id: u32,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub rotation_deg: f32,
}

#[derive(Serialize)]
pub struct SpriteIkEffectorSample2D {
    pub chain_id: u32,
    pub position: [f32; 3],
}

impl SpriteIkGeometry2D {
    pub fn sample(ik: &SpriteIk2D, geometry: &SpriteSkinEvaluation2D) -> Self {
        let joints = geometry.joints.iter().map(|joint| SpriteIkJointSample2D {
            id: joint.id, position: joint.world_from_joint.w_axis.truncate().to_array(),
            direction: joint.world_from_joint.x_axis.truncate().normalize_or_zero().to_array(), rotation_deg: joint.pose.rotation_deg,
        }).collect();
        let find = |id| geometry.joints.iter().find(|joint| joint.id == id);
        let effectors = ik.solvers.iter().take(super::MAX_IK_SOLVERS_PER_SKIN).filter_map(|chain| {
            let position = match chain.effector {
                IkEffector2D::Joint { tip_joint_id } => find(tip_joint_id)?.world_from_joint.w_axis.truncate(),
                IkEffector2D::LocalOffset { offset: [x, y] } => find(chain.mid_joint_id)?.world_from_joint.transform_point3(Vec3::new(x, y, 0.0)),
            };
            Some(SpriteIkEffectorSample2D { chain_id: chain.id, position: position.to_array() })
        }).collect();
        Self { joints, effectors, vertices: geometry.vertices.iter().map(|vertex| vertex.world_position.to_array()).collect() }
    }
}
