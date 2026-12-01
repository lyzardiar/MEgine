
use crate::ColliderShape3D;
use me_base::Vec3;
use rapier3d::prelude::{ActiveCollisionTypes, ColliderBuilder, Group, InteractionGroups, InteractionTestMode, SharedShape};

impl ColliderShape3D {
    pub(crate) fn scaled(self, scale: Vec3) -> Option<Self> {
        if !self.is_valid() { return None; }
        let shape = match self {
            Self::Cuboid { half_extents } => Self::Cuboid { half_extents: half_extents * scale },
            Self::Ball { radius } => Self::Ball { radius: radius * scale.max_element() },
            Self::CapsuleX { half_height, radius } => Self::CapsuleX { half_height: half_height * scale.x, radius: radius * scale.y.max(scale.z) },
            Self::CapsuleY { half_height, radius } => Self::CapsuleY { half_height: half_height * scale.y, radius: radius * scale.x.max(scale.z) },
            Self::CapsuleZ { half_height, radius } => Self::CapsuleZ { half_height: half_height * scale.z, radius: radius * scale.x.max(scale.y) },
        };
        let positive = |v: f32| v.is_finite() && v > 0.0;
        let valid = match shape {
            Self::Cuboid { half_extents } => half_extents.to_array().into_iter().all(positive),
            Self::Ball { radius } => positive(radius),
            Self::CapsuleX { half_height, radius } | Self::CapsuleY { half_height, radius } | Self::CapsuleZ { half_height, radius } => half_height.is_finite() && positive(radius),
        };
        valid.then_some(shape)
    }

    pub(crate) fn rapier_shape(self) -> SharedShape {
        match self {
            Self::Cuboid { half_extents: h } => ColliderBuilder::cuboid(h.x, h.y, h.z),
            Self::Ball { radius } => ColliderBuilder::ball(radius),
            Self::CapsuleX { half_height, radius } => ColliderBuilder::capsule_x(half_height, radius),
            Self::CapsuleY { half_height, radius } => ColliderBuilder::capsule_y(half_height, radius),
            Self::CapsuleZ { half_height, radius } => ColliderBuilder::capsule_z(half_height, radius),
        }.shape
    }
}

pub(crate) fn collision_groups(layer: u8, mask: u32) -> InteractionGroups {
    InteractionGroups::new(Group::from_bits_retain(1u32 << layer.min(31)), Group::from_bits_retain(mask), InteractionTestMode::And)
}

pub(crate) fn collision_types(sensor: bool) -> ActiveCollisionTypes {
    let mut types = ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED | ActiveCollisionTypes::KINEMATIC_KINEMATIC;
    // Standalone trigger volumes must also see other static colliders.
    if sensor { types |= ActiveCollisionTypes::FIXED_FIXED; }
    types
}
