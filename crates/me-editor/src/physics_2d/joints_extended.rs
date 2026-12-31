//! Unified authoring wrapper over all five 2D impulse joint components.

use super::{Edit, KINDS};
use me_ecs::{Entity, World};
use me_physics::{
    DistanceJoint2D, FixedJoint2D, HingeJoint2D, JointKind2D, PrismaticJoint2D, RigidBody2D,
    RuntimeBodyBinding, SpringJoint2D, effective_joint_gizmo_2d, joint_anchor_local_to_world_2d,
    joint_anchor_world_to_local_2d,
};

#[derive(Clone, Copy)]
pub(in crate::physics_2d) enum Joint {
    Fixed(FixedJoint2D),
    Hinge(HingeJoint2D),
    Distance(DistanceJoint2D),
    Spring(SpringJoint2D),
    Prismatic(PrismaticJoint2D),
}

impl Joint {
    pub fn default_for(kind: JointKind2D) -> Self {
        match kind {
            JointKind2D::Fixed => Self::Fixed(FixedJoint2D::default()),
            JointKind2D::Hinge => Self::Hinge(HingeJoint2D::default()),
            JointKind2D::Distance => Self::Distance(DistanceJoint2D::default()),
            JointKind2D::Spring => Self::Spring(SpringJoint2D::default()),
            JointKind2D::Prismatic => Self::Prismatic(PrismaticJoint2D::default()),
        }
    }

    pub fn kind(self) -> JointKind2D {
        match self {
            Self::Fixed(_) => JointKind2D::Fixed,
            Self::Hinge(_) => JointKind2D::Hinge,
            Self::Distance(_) => JointKind2D::Distance,
            Self::Spring(_) => JointKind2D::Spring,
            Self::Prismatic(_) => JointKind2D::Prismatic,
        }
    }

    pub fn enabled(self) -> bool {
        match self {
            Self::Fixed(j) => j.enabled,
            Self::Hinge(j) => j.enabled,
            Self::Distance(j) => j.enabled,
            Self::Spring(j) => j.enabled,
            Self::Prismatic(j) => j.enabled,
        }
    }

    pub fn set_enabled(&mut self, value: bool) {
        match self {
            Self::Fixed(j) => j.enabled = value,
            Self::Hinge(j) => j.enabled = value,
            Self::Distance(j) => j.enabled = value,
            Self::Spring(j) => j.enabled = value,
            Self::Prismatic(j) => j.enabled = value,
        }
    }

    pub fn connected_body(self) -> RuntimeBodyBinding {
        match self {
            Self::Fixed(j) => j.connected_body,
            Self::Hinge(j) => j.connected_body,
            Self::Distance(j) => j.connected_body,
            Self::Spring(j) => j.connected_body,
            Self::Prismatic(j) => j.connected_body,
        }
    }

    pub fn set_connected_body(&mut self, value: RuntimeBodyBinding) {
        match self {
            Self::Fixed(j) => j.connected_body = value,
            Self::Hinge(j) => j.connected_body = value,
            Self::Distance(j) => j.connected_body = value,
            Self::Spring(j) => j.connected_body = value,
            Self::Prismatic(j) => j.connected_body = value,
        }
    }

    pub fn collide_connected(self) -> bool {
        match self {
            Self::Fixed(j) => j.collide_connected,
            Self::Hinge(j) => j.collide_connected,
            Self::Distance(j) => j.collide_connected,
            Self::Spring(j) => j.collide_connected,
            Self::Prismatic(j) => j.collide_connected,
        }
    }

    pub fn set_collide_connected(&mut self, value: bool) {
        match self {
            Self::Fixed(j) => j.collide_connected = value,
            Self::Hinge(j) => j.collide_connected = value,
            Self::Distance(j) => j.collide_connected = value,
            Self::Spring(j) => j.collide_connected = value,
            Self::Prismatic(j) => j.collide_connected = value,
        }
    }

    pub fn auto_configure_connected_anchor(self) -> bool {
        match self {
            Self::Fixed(j) => j.auto_configure_connected_anchor,
            Self::Hinge(j) => j.auto_configure_connected_anchor,
            Self::Distance(j) => j.auto_configure_connected_anchor,
            Self::Spring(j) => j.auto_configure_connected_anchor,
            Self::Prismatic(j) => j.auto_configure_connected_anchor,
        }
    }

    pub fn set_auto_configure_connected_anchor(&mut self, value: bool) {
        match self {
            Self::Fixed(j) => j.auto_configure_connected_anchor = value,
            Self::Hinge(j) => j.auto_configure_connected_anchor = value,
            Self::Distance(j) => j.auto_configure_connected_anchor = value,
            Self::Spring(j) => j.auto_configure_connected_anchor = value,
            Self::Prismatic(j) => j.auto_configure_connected_anchor = value,
        }
    }

    pub fn local_anchor_a(self) -> [f32; 2] {
        match self {
            Self::Fixed(j) => j.local_anchor_a,
            Self::Hinge(j) => j.local_anchor_a,
            Self::Distance(j) => j.local_anchor_a,
            Self::Spring(j) => j.local_anchor_a,
            Self::Prismatic(j) => j.local_anchor_a,
        }
    }

    pub fn set_local_anchor_a(&mut self, value: [f32; 2]) {
        match self {
            Self::Fixed(j) => j.local_anchor_a = value,
            Self::Hinge(j) => j.local_anchor_a = value,
            Self::Distance(j) => j.local_anchor_a = value,
            Self::Spring(j) => j.local_anchor_a = value,
            Self::Prismatic(j) => j.local_anchor_a = value,
        }
    }

    pub fn local_anchor_b(self) -> [f32; 2] {
        match self {
            Self::Fixed(j) => j.local_anchor_b,
            Self::Hinge(j) => j.local_anchor_b,
            Self::Distance(j) => j.local_anchor_b,
            Self::Spring(j) => j.local_anchor_b,
            Self::Prismatic(j) => j.local_anchor_b,
        }
    }

    pub fn set_local_anchor_b(&mut self, value: [f32; 2]) {
        match self {
            Self::Fixed(j) => j.local_anchor_b = value,
            Self::Hinge(j) => j.local_anchor_b = value,
            Self::Distance(j) => j.local_anchor_b = value,
            Self::Spring(j) => j.local_anchor_b = value,
            Self::Prismatic(j) => j.local_anchor_b = value,
        }
    }

    pub fn reference_angle_deg(self) -> Option<f32> {
        match self {
            Self::Fixed(j) => Some(j.reference_angle_deg),
            Self::Hinge(j) => Some(j.reference_angle_deg),
            Self::Prismatic(j) => Some(j.reference_angle_deg),
            Self::Distance(_) | Self::Spring(_) => None,
        }
    }

    pub fn set_reference_angle_deg(&mut self, value: f32) {
        match self {
            Self::Fixed(j) => j.reference_angle_deg = value,
            Self::Hinge(j) => j.reference_angle_deg = value,
            Self::Prismatic(j) => j.reference_angle_deg = value,
            Self::Distance(_) | Self::Spring(_) => {}
        }
    }

    pub fn auto_configure_distance(self) -> bool {
        match self {
            Self::Distance(j) => j.auto_configure_distance,
            Self::Spring(j) => j.auto_configure_distance,
            _ => false,
        }
    }

    pub fn set_target_distance(&mut self, value: f32) {
        match self {
            Self::Distance(j) => j.distance = value,
            Self::Spring(j) => j.rest_length = value,
            _ => {}
        }
    }

    pub fn hinge_mut(&mut self) -> Option<&mut HingeJoint2D> {
        match self { Self::Hinge(j) => Some(j), _ => None }
    }

    pub fn read(world: &World, owner: Entity, kind: JointKind2D) -> Option<Self> {
        Some(match kind {
            JointKind2D::Fixed => Self::Fixed(*world.get::<FixedJoint2D>(owner)?),
            JointKind2D::Hinge => Self::Hinge(*world.get::<HingeJoint2D>(owner)?),
            JointKind2D::Distance => Self::Distance(*world.get::<DistanceJoint2D>(owner)?),
            JointKind2D::Spring => Self::Spring(*world.get::<SpringJoint2D>(owner)?),
            JointKind2D::Prismatic => Self::Prismatic(*world.get::<PrismaticJoint2D>(owner)?),
        })
    }

    pub fn edit(self) -> Edit {
        match self {
            Self::Fixed(j) => Edit::FixedJoint2D(Some(j)),
            Self::Hinge(j) => Edit::HingeJoint2D(Some(j)),
            Self::Distance(j) => Edit::DistanceJoint2D(Some(j)),
            Self::Spring(j) => Edit::SpringJoint2D(Some(j)),
            Self::Prismatic(j) => Edit::PrismaticJoint2D(Some(j)),
        }
    }

    pub fn remove_edit(kind: JointKind2D) -> Edit {
        match kind {
            JointKind2D::Fixed => Edit::FixedJoint2D(None),
            JointKind2D::Hinge => Edit::HingeJoint2D(None),
            JointKind2D::Distance => Edit::DistanceJoint2D(None),
            JointKind2D::Spring => Edit::SpringJoint2D(None),
            JointKind2D::Prismatic => Edit::PrismaticJoint2D(None),
        }
    }

    pub fn same(self, other: Self) -> bool {
        let f = |v: f32| v.to_bits();
        let v2 = |v: [f32; 2]| [v[0].to_bits(), v[1].to_bits()];
        match (self, other) {
            (Self::Fixed(a), Self::Fixed(b)) => (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor, v2(a.local_anchor_a), v2(a.local_anchor_b), f(a.reference_angle_deg))
                == (b.enabled, b.connected_body, b.collide_connected, b.auto_configure_connected_anchor, v2(b.local_anchor_a), v2(b.local_anchor_b), f(b.reference_angle_deg)),
            (Self::Hinge(a), Self::Hinge(b)) => (
                (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor, v2(a.local_anchor_a), v2(a.local_anchor_b)),
                (f(a.reference_angle_deg), a.use_limits, a.use_motor, [f(a.limits.min_angle_deg), f(a.limits.max_angle_deg), f(a.motor.target_speed_deg), f(a.motor.max_torque)]),
            ) == (
                (b.enabled, b.connected_body, b.collide_connected, b.auto_configure_connected_anchor, v2(b.local_anchor_a), v2(b.local_anchor_b)),
                (f(b.reference_angle_deg), b.use_limits, b.use_motor, [f(b.limits.min_angle_deg), f(b.limits.max_angle_deg), f(b.motor.target_speed_deg), f(b.motor.max_torque)]),
            ),
            (Self::Distance(a), Self::Distance(b)) => (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor, v2(a.local_anchor_a), v2(a.local_anchor_b), a.auto_configure_distance, f(a.distance), a.max_distance_only)
                == (b.enabled, b.connected_body, b.collide_connected, b.auto_configure_connected_anchor, v2(b.local_anchor_a), v2(b.local_anchor_b), b.auto_configure_distance, f(b.distance), b.max_distance_only),
            (Self::Spring(a), Self::Spring(b)) => (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor, v2(a.local_anchor_a), v2(a.local_anchor_b), a.auto_configure_distance, f(a.rest_length), f(a.stiffness), f(a.damping), a.spring_model)
                == (b.enabled, b.connected_body, b.collide_connected, b.auto_configure_connected_anchor, v2(b.local_anchor_a), v2(b.local_anchor_b), b.auto_configure_distance, f(b.rest_length), f(b.stiffness), f(b.damping), b.spring_model),
            (Self::Prismatic(a), Self::Prismatic(b)) => (
                (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor, v2(a.local_anchor_a), v2(a.local_anchor_b), v2(a.local_axis)),
                (f(a.reference_angle_deg), a.use_limits, a.use_motor, [f(a.limits.min_distance), f(a.limits.max_distance), f(a.motor.target_speed), f(a.motor.max_force)]),
            ) == (
                (b.enabled, b.connected_body, b.collide_connected, b.auto_configure_connected_anchor, v2(b.local_anchor_a), v2(b.local_anchor_b), v2(b.local_axis)),
                (f(b.reference_angle_deg), b.use_limits, b.use_motor, [f(b.limits.min_distance), f(b.limits.max_distance), f(b.motor.target_speed), f(b.motor.max_force)]),
            ),
            _ => false,
        }
    }

    pub fn preview(self, world: &mut World, owner: Entity) {
        match self {
            Self::Fixed(v) => { if let Some(mut j) = world.get_mut::<FixedJoint2D>(owner) { *j = v; } }
            Self::Hinge(v) => { if let Some(mut j) = world.get_mut::<HingeJoint2D>(owner) { *j = v; } }
            Self::Distance(v) => { if let Some(mut j) = world.get_mut::<DistanceJoint2D>(owner) { *j = v; } }
            Self::Spring(v) => { if let Some(mut j) = world.get_mut::<SpringJoint2D>(owner) { *j = v; } }
            Self::Prismatic(v) => { if let Some(mut j) = world.get_mut::<PrismaticJoint2D>(owner) { *j = v; } }
        }
    }

    pub fn target(self, world: &World) -> Option<Entity> {
        match self.connected_body() {
            RuntimeBodyBinding::Entity { entity, .. } if world.get_entity(entity).is_ok() => Some(entity),
            _ => None,
        }
    }

    pub fn align(&mut self, world: &World, owner: Entity, snap: bool) {
        let auto = self.auto_configure_connected_anchor();
        let target = self.target(world).filter(|&e| e != owner && world.get::<RigidBody2D>(e).is_some());
        if (snap || auto)
            && let Some(target) = target
            && let Some(a) = joint_anchor_local_to_world_2d(world, owner, self.local_anchor_a())
            && let Some(b) = joint_anchor_world_to_local_2d(world, target, a)
        {
            self.set_local_anchor_b(b);
            if matches!(self.kind(), JointKind2D::Fixed | JointKind2D::Prismatic) && auto {
                self.set_reference_angle_deg(me_physics::wrap_joint_angle_2d(world_angle(world, owner) - world_angle(world, target)).to_degrees());
            }
        }
        if self.auto_configure_distance()
            && let Some(target) = target
            && let Some(a) = joint_anchor_local_to_world_2d(world, owner, self.local_anchor_a())
            && let Some(b) = joint_anchor_local_to_world_2d(world, target, self.local_anchor_b())
            && a.distance(b).is_finite()
        {
            self.set_target_distance(a.distance(b));
        }
    }
}

fn world_angle(world: &World, entity: Entity) -> f32 {
    let (matrix, _) = me_physics::live_physics_transform_2d(world, entity);
    matrix.x_axis.y.atan2(matrix.x_axis.x)
}

pub(in crate::physics_2d) fn collect_owners(world: &mut World) -> Vec<(Entity, JointKind2D)> {
    let mut owners = Vec::new();
    owners.extend(world.query_filtered::<Entity, me_ecs::With<FixedJoint2D>>().iter(world).map(|e| (e, JointKind2D::Fixed)));
    owners.extend(world.query_filtered::<Entity, me_ecs::With<HingeJoint2D>>().iter(world).map(|e| (e, JointKind2D::Hinge)));
    owners.extend(world.query_filtered::<Entity, me_ecs::With<DistanceJoint2D>>().iter(world).map(|e| (e, JointKind2D::Distance)));
    owners.extend(world.query_filtered::<Entity, me_ecs::With<SpringJoint2D>>().iter(world).map(|e| (e, JointKind2D::Spring)));
    owners.extend(world.query_filtered::<Entity, me_ecs::With<PrismaticJoint2D>>().iter(world).map(|e| (e, JointKind2D::Prismatic)));
    owners
}

pub(in crate::physics_2d) fn has_any(world: &World, entity: Entity) -> bool {
    KINDS.into_iter().any(|kind| Joint::read(world, entity, kind).is_some())
}

pub(crate) fn refresh_auto_anchors(world: &mut World) {
    let owners = collect_owners(world);
    let changes: Vec<_> = owners.into_iter().filter_map(|(owner, kind)| {
        let before = Joint::read(world, owner, kind)?;
        if !before.auto_configure_connected_anchor() && !before.auto_configure_distance() { return None; }
        let mut joint = before;
        let geometry = effective_joint_gizmo_2d(world, owner, kind).filter(|g| g.world_anchor_b.is_some())?;
        if joint.auto_configure_connected_anchor() {
            if joint.local_anchor_b().iter().all(|v| v.is_finite()) { joint.set_local_anchor_b(geometry.local_anchor_b); }
            if matches!(kind, JointKind2D::Fixed | JointKind2D::Prismatic)
                && joint.reference_angle_deg().is_some_and(|v| v.is_finite())
            {
                joint.set_reference_angle_deg(geometry.reference_angle_deg);
            }
        }
        if joint.auto_configure_distance() && let Some(distance) = geometry.target_distance {
            joint.set_target_distance(distance);
        }
        (!joint.same(before)).then_some((owner, joint))
    }).collect();
    for (owner, joint) in changes { joint.preview(world, owner); }
}
