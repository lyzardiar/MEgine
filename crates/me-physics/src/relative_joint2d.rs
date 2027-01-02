use me_base::Vec2;
use me_ecs::{Component, Entity, Resource, World, bevy_ecs};
use crate::components2d::finite_or;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum RelativeBodyBinding2D {
    #[default]
    World,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

/// Optional scene-owner callback for worlds that host multiple scene instances.
#[derive(Resource)]
pub struct RelativeJointSceneFilter2D(pub fn(&World, Entity, Entity) -> bool);

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RelativeJoint2D {
    pub enabled: bool,
    pub connected_body: RelativeBodyBinding2D,
    pub auto_configure_offset: bool,
    pub linear_offset: [f32; 2],
    pub angular_offset_deg: f32,
    pub max_force: f32,
    pub max_torque: f32,
    pub correction_factor: f32,
    pub collide_connected: bool,
}

impl Default for RelativeJoint2D {
    fn default() -> Self {
        Self { enabled: true, connected_body: RelativeBodyBinding2D::World, auto_configure_offset: true, linear_offset: [0.0; 2],
            angular_offset_deg: 0.0, max_force: 1000.0, max_torque: 1000.0, correction_factor: 0.3, collide_connected: false }
    }
}

/// Rigid-body origin in world space. Angles are counterclockwise radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RelativeJointPose2D {
    pub position: Vec2,
    pub angle_rad: f32,
}

impl RelativeJointPose2D {
    pub const WORLD: Self = Self { position: Vec2::ZERO, angle_rad: 0.0 };

    fn is_finite(self) -> bool { self.position.is_finite() && self.angle_rad.is_finite() }
}

impl RelativeJoint2D {
    pub fn normalized(self) -> Self {
        Self {
            linear_offset: self.linear_offset.map(|value| canonical(finite_or(value, 0.0))),
            angular_offset_deg: wrap_angle(finite_or(self.angular_offset_deg, 0.0), 180.0),
            max_force: canonical(finite_or(self.max_force, 0.0).max(0.0)),
            max_torque: canonical(finite_or(self.max_torque, 0.0).max(0.0)),
            correction_factor: canonical(finite_or(self.correction_factor, 0.3).clamp(0.0, 1.0)),
            ..self
        }
    }

    #[cfg(feature = "physics-2d")]
    pub(crate) fn needs_normalization(self, normalized: Self) -> bool {
        [self.linear_offset[0], self.linear_offset[1], self.angular_offset_deg, self.max_force, self.max_torque, self.correction_factor]
            .map(f32::to_bits) != [normalized.linear_offset[0], normalized.linear_offset[1], normalized.angular_offset_deg,
                normalized.max_force, normalized.max_torque, normalized.correction_factor].map(f32::to_bits)
    }

    /// Pass the connected body's rigid pose for an entity binding. World uses the identity pose.
    pub fn target_pose(&self, connected: RelativeJointPose2D) -> Option<RelativeJointPose2D> {
        let connected = match self.connected_body {
            RelativeBodyBinding2D::World => RelativeJointPose2D::WORLD,
            RelativeBodyBinding2D::Entity { .. } => connected,
            RelativeBodyBinding2D::Missing(_) => return None,
        };
        if !connected.is_finite() { return None; }
        let settings = self.normalized();
        let target = RelativeJointPose2D {
            position: connected.position + Vec2::from_angle(connected.angle_rad).rotate(Vec2::from_array(settings.linear_offset)),
            angle_rad: wrap_relative_joint_angle_2d(wrap_relative_joint_angle_2d(connected.angle_rad) + settings.angular_offset_deg.to_radians()),
        };
        target.is_finite().then_some(target)
    }
}

/// Capture both authored offsets together from committed rigid poses. The angle result is in degrees.
pub fn capture_relative_joint_offset_2d(owner: RelativeJointPose2D, connected: RelativeJointPose2D) -> Option<([f32; 2], f32)> {
    if !owner.is_finite() || !connected.is_finite() { return None; }
    let offset = Vec2::from_angle(-connected.angle_rad).rotate(owner.position - connected.position);
    let angle = wrap_relative_joint_angle_2d(wrap_relative_joint_angle_2d(owner.angle_rad) - wrap_relative_joint_angle_2d(connected.angle_rad));
    offset.is_finite().then(|| (offset.to_array().map(canonical), wrap_angle(angle.to_degrees(), 180.0)))
}

pub fn wrap_relative_joint_angle_2d(angle_rad: f32) -> f32 { wrap_angle(angle_rad, std::f32::consts::PI) }

fn wrap_angle(value: f32, half_turn: f32) -> f32 {
    let mut angle = value % (2.0 * half_turn);
    if angle >= half_turn { angle -= 2.0 * half_turn; }
    if angle < -half_turn { angle += 2.0 * half_turn; }
    canonical(angle)
}

fn canonical(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }
