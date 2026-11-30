//! Rapier 3D physics world resource, ECS components, fixed-step integration, and raycast.

use me_base::{
    FieldConstraints, FieldKind, FieldMeta, Quat, ReflectedType, SchemaVersion, TypeMeta,
    TypeUuid, Vec3,
};
use me_ecs::{
    bevy_ecs, Changed, Component, Entity, LocalTransform, Query, Res, ResMut, Resource, With,
    Without,
};
use rapier3d::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum BodyKind {
    Fixed,
    #[default]
    Dynamic,
    KinematicPosition,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct RigidBody3D {
    pub kind: BodyKind,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
}

impl Default for RigidBody3D {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            linear_damping: 0.0,
            angular_damping: 0.05,
            gravity_scale: 1.0,
        }
    }
}

impl ReflectedType for RigidBody3D {
    fn type_meta() -> TypeMeta {
        static FIELDS: [FieldMeta; 3] = [
            FieldMeta {
                name: "linear_damping",
                kind: FieldKind::F32,
                offset: 4,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((0.0, 100.0)),
                    step: Some(0.05),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "angular_damping",
                kind: FieldKind::F32,
                offset: 8,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((0.0, 100.0)),
                    step: Some(0.05),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "gravity_scale",
                kind: FieldKind::F32,
                offset: 12,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((-10.0, 10.0)),
                    step: Some(0.1),
                    read_only: false,
                },
            },
        ];
        TypeMeta {
            uuid: TypeUuid::from_name("me.physics.RigidBody3D"),
            name: "me.physics.RigidBody3D",
            version: SchemaVersion(1),
            size: std::mem::size_of::<Self>(),
            align: std::mem::align_of::<Self>(),
            is_pod: false,
            fields: &FIELDS,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ColliderShape3D {
    Cuboid { half_extents: Vec3 },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Collider3D {
    pub shape: ColliderShape3D,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
}

impl Default for Collider3D {
    fn default() -> Self {
        Self {
            shape: ColliderShape3D::Cuboid {
                half_extents: Vec3::splat(0.5),
            },
            friction: 0.6,
            restitution: 0.1,
            is_sensor: false,
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct PhysicsHandle3D(pub RigidBodyHandle);

#[derive(Clone, Copy, Debug)]
pub struct PhysicsRayHit3D {
    pub entity: Option<Entity>,
    pub toi: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Resource)]
pub struct PhysicsWorld3D {
    pub gravity: Vec3,
    pub integration_parameters: IntegrationParameters,
    pub physics_pipeline: PhysicsPipeline,
    pub island_manager: IslandManager,
    pub broad_phase: DefaultBroadPhase,
    pub narrow_phase: NarrowPhase,
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    pub impulse_joint_set: ImpulseJointSet,
    pub multibody_joint_set: MultibodyJointSet,
    pub soft_body_set: SoftBodySet,
    pub ccd_solver: CCDSolver,
    pub collider_to_entity: HashMap<ColliderHandle, Entity>,
}

impl Default for PhysicsWorld3D {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            soft_body_set: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
            collider_to_entity: HashMap::new(),
        }
    }
}

impl PhysicsWorld3D {
    pub fn step(&mut self, dt: f32) {
        self.integration_parameters.dt = dt.max(1e-4);
        let gravity = Vector::new(self.gravity.x, self.gravity.y, self.gravity.z);
        self.physics_pipeline.step(
            gravity,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.soft_body_set,
            &mut self.ccd_solver,
            &(),
            &(),
        );
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_toi: f32) -> Option<PhysicsRayHit3D> {
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 1e-8 {
            return None;
        }
        let ray = Ray::new(
            Vector::new(origin.x, origin.y, origin.z),
            Vector::new(dir.x, dir.y, dir.z),
        );
        let query = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.rigid_body_set,
            &self.collider_set,
            QueryFilter::default(),
        );
        let (handle, inter) = query.cast_ray_and_get_normal(&ray, max_toi, true)?;
        let hit_p = ray.point_at(inter.time_of_impact);
        Some(PhysicsRayHit3D {
            entity: self.collider_to_entity.get(&handle).copied(),
            toi: inter.time_of_impact,
            point: Vec3::new(hit_p.x, hit_p.y, hit_p.z),
            normal: Vec3::new(inter.normal.x, inter.normal.y, inter.normal.z),
        })
    }
}

pub fn sync_spawned_bodies_3d(
    mut commands: me_ecs::Commands,
    mut phys: ResMut<PhysicsWorld3D>,
    q_new: Query<(Entity, &LocalTransform, &RigidBody3D, Option<&Collider3D>), Without<PhysicsHandle3D>>,
) {
    let phys = &mut *phys;
    for (entity, tr, rb, col) in &q_new {
        let builder = match rb.kind {
            BodyKind::Fixed => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::KinematicPosition => RigidBodyBuilder::kinematic_position_based(),
        };
        let q = tr.rotation_quat();
        let body = builder
            .translation(Vector::new(
                tr.translation[0],
                tr.translation[1],
                tr.translation[2],
            ))
            .rotation(Rotation::from_xyzw(q.x, q.y, q.z, q.w).to_scaled_axis())
            .linear_damping(rb.linear_damping)
            .angular_damping(rb.angular_damping)
            .gravity_scale(rb.gravity_scale)
            .build();
        let rb_handle = phys.rigid_body_set.insert(body);

        if let Some(c) = col {
            let cb = match c.shape {
                ColliderShape3D::Cuboid { half_extents: h } => {
                    ColliderBuilder::cuboid(h.x, h.y, h.z)
                }
                ColliderShape3D::Ball { radius } => ColliderBuilder::ball(radius),
                ColliderShape3D::CapsuleY {
                    half_height,
                    radius,
                } => ColliderBuilder::capsule_y(half_height, radius),
            };
            let collider = cb
                .friction(c.friction)
                .restitution(c.restitution)
                .sensor(c.is_sensor)
                .build();
            let c_handle =
                phys.collider_set
                    .insert_with_parent(collider, rb_handle, &mut phys.rigid_body_set);
            phys.collider_to_entity.insert(c_handle, entity);
        }
        commands.entity(entity).insert(PhysicsHandle3D(rb_handle));
    }
}

pub fn push_kinematic_transforms_3d(
    mut phys: ResMut<PhysicsWorld3D>,
    q_changed: Query<(&LocalTransform, &RigidBody3D, &PhysicsHandle3D), Changed<LocalTransform>>,
) {
    for (tr, rb, handle) in &q_changed {
        if rb.kind != BodyKind::KinematicPosition {
            continue;
        }
        if let Some(body) = phys.rigid_body_set.get_mut(handle.0) {
            let q = tr.rotation_quat();
            body.set_next_kinematic_position(Pose::from_parts(
                Vector::new(tr.translation[0], tr.translation[1], tr.translation[2]),
                Rotation::from_xyzw(q.x, q.y, q.z, q.w),
            ));
        }
    }
}

pub fn step_physics_3d_system(
    time: Res<me_app::Time>,
    mut phys: ResMut<PhysicsWorld3D>,
    mut q_dyn: Query<(&mut LocalTransform, &RigidBody3D, &PhysicsHandle3D), With<PhysicsHandle3D>>,
) {
    if phys.rigid_body_set.is_empty() {
        return;
    }
    phys.step(time.fixed_dt);
    for (mut tr, rb, handle) in &mut q_dyn {
        if rb.kind != BodyKind::Dynamic {
            continue;
        }
        if let Some(body) = phys.rigid_body_set.get(handle.0) {
            let p = body.translation();
            let r = body.rotation();
            tr.translation = [p.x, p.y, p.z];
            tr.rotation = Quat::from_xyzw(r.x, r.y, r.z, r.w).to_array();
        }
    }
}
