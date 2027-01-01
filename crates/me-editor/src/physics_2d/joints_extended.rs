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

macro_rules! joint_field {
    ($get:ident, $set:ident, $field:ident : $ty:ty) => {
        pub fn $get(self) -> $ty {
            match self {
                Self::Fixed(j) => j.$field, Self::Hinge(j) => j.$field,
                Self::Distance(j) => j.$field, Self::Spring(j) => j.$field, Self::Prismatic(j) => j.$field,
            }
        }
        pub fn $set(&mut self, value: $ty) {
            match self {
                Self::Fixed(j) => j.$field = value, Self::Hinge(j) => j.$field = value,
                Self::Distance(j) => j.$field = value, Self::Spring(j) => j.$field = value, Self::Prismatic(j) => j.$field = value,
            }
        }
    };
}

macro_rules! each_kind {
    ($($variant:ident => $ty:ident),+ $(,)?) => {
        pub fn default_for(kind: JointKind2D) -> Self {
            match kind { $(JointKind2D::$variant => Self::$variant($ty::default()),)+ }
        }
        pub fn kind(self) -> JointKind2D {
            match self { $(Self::$variant(_) => JointKind2D::$variant,)+ }
        }
        pub fn read(world: &World, owner: Entity, kind: JointKind2D) -> Option<Self> {
            Some(match kind { $(JointKind2D::$variant => Self::$variant(*world.get::<$ty>(owner)?),)+ })
        }
        pub fn edit(self) -> Edit {
            match self { $(Self::$variant(j) => Edit::$ty(Some(j)),)+ }
        }
        pub fn remove_edit(kind: JointKind2D) -> Edit {
            match kind { $(JointKind2D::$variant => Edit::$ty(None),)+ }
        }
        pub fn preview(self, world: &mut World, owner: Entity) {
            match self { $(Self::$variant(v) => { if let Some(mut j) = world.get_mut::<$ty>(owner) { *j = v; } })+ }
        }
    };
}

impl Joint {
    each_kind! {
        Fixed => FixedJoint2D, Hinge => HingeJoint2D, Distance => DistanceJoint2D,
        Spring => SpringJoint2D, Prismatic => PrismaticJoint2D,
    }
    joint_field!(enabled, set_enabled, enabled: bool);
    joint_field!(connected_body, set_connected_body, connected_body: RuntimeBodyBinding);
    joint_field!(collide_connected, set_collide_connected, collide_connected: bool);
    joint_field!(auto_configure_connected_anchor, set_auto_configure_connected_anchor, auto_configure_connected_anchor: bool);
    joint_field!(local_anchor_a, set_local_anchor_a, local_anchor_a: [f32; 2]);
    joint_field!(local_anchor_b, set_local_anchor_b, local_anchor_b: [f32; 2]);

    pub fn reference_angle_deg(self) -> Option<f32> {
        match self { Self::Fixed(j) => Some(j.reference_angle_deg), Self::Hinge(j) => Some(j.reference_angle_deg), Self::Prismatic(j) => Some(j.reference_angle_deg), Self::Distance(_) | Self::Spring(_) => None }
    }
    pub fn set_reference_angle_deg(&mut self, value: f32) {
        match self { Self::Fixed(j) => j.reference_angle_deg = value, Self::Hinge(j) => j.reference_angle_deg = value, Self::Prismatic(j) => j.reference_angle_deg = value, Self::Distance(_) | Self::Spring(_) => {} }
    }
    pub fn auto_configure_distance(self) -> bool {
        match self { Self::Distance(j) => j.auto_configure_distance, Self::Spring(j) => j.auto_configure_distance, _ => false }
    }
    pub fn set_target_distance(&mut self, value: f32) {
        match self { Self::Distance(j) => j.distance = value, Self::Spring(j) => j.rest_length = value, _ => {} }
    }
    pub fn hinge_mut(&mut self) -> Option<&mut HingeJoint2D> {
        match self { Self::Hinge(j) => Some(j), _ => None }
    }

    pub fn same(self, other: Self) -> bool {
        let f = f32::to_bits;
        let v2 = |v: [f32; 2]| [f(v[0]), f(v[1])];
        if self.kind() != other.kind() { return false; }
        let common = |j: Self| (j.enabled(), j.connected_body(), j.collide_connected(), j.auto_configure_connected_anchor(), v2(j.local_anchor_a()), v2(j.local_anchor_b()));
        if common(self) != common(other) { return false; }
        match (self, other) {
            (Self::Fixed(a), Self::Fixed(b)) => f(a.reference_angle_deg) == f(b.reference_angle_deg),
            (Self::Hinge(a), Self::Hinge(b)) => (f(a.reference_angle_deg), a.use_limits, a.use_motor, [f(a.limits.min_angle_deg), f(a.limits.max_angle_deg), f(a.motor.target_speed_deg), f(a.motor.max_torque)])
                == (f(b.reference_angle_deg), b.use_limits, b.use_motor, [f(b.limits.min_angle_deg), f(b.limits.max_angle_deg), f(b.motor.target_speed_deg), f(b.motor.max_torque)]),
            (Self::Distance(a), Self::Distance(b)) => (a.auto_configure_distance, f(a.distance), a.max_distance_only) == (b.auto_configure_distance, f(b.distance), b.max_distance_only),
            (Self::Spring(a), Self::Spring(b)) => (a.auto_configure_distance, f(a.rest_length), f(a.stiffness), f(a.damping), a.spring_model) == (b.auto_configure_distance, f(b.rest_length), f(b.stiffness), f(b.damping), b.spring_model),
            (Self::Prismatic(a), Self::Prismatic(b)) => (v2(a.local_axis), f(a.reference_angle_deg), a.use_limits, a.use_motor, [f(a.limits.min_distance), f(a.limits.max_distance), f(a.motor.target_speed), f(a.motor.max_force)])
                == (v2(b.local_axis), f(b.reference_angle_deg), b.use_limits, b.use_motor, [f(b.limits.min_distance), f(b.limits.max_distance), f(b.motor.target_speed), f(b.motor.max_force)]),
            _ => false,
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
        if (snap || auto) && let Some(target) = target && let Some(a) = joint_anchor_local_to_world_2d(world, owner, self.local_anchor_a()) && let Some(b) = joint_anchor_world_to_local_2d(world, target, a) {
            self.set_local_anchor_b(b);
            if matches!(self.kind(), JointKind2D::Fixed | JointKind2D::Prismatic) && auto {
                self.set_reference_angle_deg(me_physics::wrap_joint_angle_2d(world_angle(world, owner) - world_angle(world, target)).to_degrees());
            }
        }
        if self.auto_configure_distance() && let Some(target) = target && let Some(a) = joint_anchor_local_to_world_2d(world, owner, self.local_anchor_a()) && let Some(b) = joint_anchor_local_to_world_2d(world, target, self.local_anchor_b()) && a.distance(b).is_finite() {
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
    macro_rules! push { ($($ty:ty => $kind:ident),+) => { $(owners.extend(world.query_filtered::<Entity, me_ecs::With<$ty>>().iter(world).map(|e| (e, JointKind2D::$kind)));)+ }; }
    push!(FixedJoint2D => Fixed, HingeJoint2D => Hinge, DistanceJoint2D => Distance, SpringJoint2D => Spring, PrismaticJoint2D => Prismatic);
    owners
}

pub(in crate::physics_2d) fn has_any(world: &World, entity: Entity) -> bool {
    KINDS.into_iter().any(|kind| Joint::read(world, entity, kind).is_some())
}

pub(crate) fn refresh_auto_anchors(world: &mut World) {
    let changes: Vec<_> = collect_owners(world).into_iter().filter_map(|(owner, kind)| {
        let before = Joint::read(world, owner, kind)?;
        if !before.auto_configure_connected_anchor() && !before.auto_configure_distance() { return None; }
        let mut joint = before;
        let geometry = effective_joint_gizmo_2d(world, owner, kind).filter(|g| g.world_anchor_b.is_some())?;
        if joint.auto_configure_connected_anchor() {
            if joint.local_anchor_b().iter().all(|v| v.is_finite()) { joint.set_local_anchor_b(geometry.local_anchor_b); }
            if matches!(kind, JointKind2D::Fixed | JointKind2D::Prismatic) && joint.reference_angle_deg().is_some_and(|v| v.is_finite()) {
                joint.set_reference_angle_deg(geometry.reference_angle_deg);
            }
        }
        if joint.auto_configure_distance() && let Some(distance) = geometry.target_distance { joint.set_target_distance(distance); }
        (!joint.same(before)).then_some((owner, joint))
    }).collect();
    for (owner, joint) in changes { joint.preview(world, owner); }
}
