//! Rapier 2D physics world resource, ECS components, and fixed-step integration.

use crate::world3d::BodyKind;
use me_base::{Quat, Vec2};
use me_ecs::{
    bevy_ecs, Component, Entity, LocalTransform, Query, Res, ResMut, Resource, With, Without,
};
use rapier2d::prelude::*;

#[derive(Component, Clone, Copy, Debug)]
pub struct RigidBody2D {
    pub kind: BodyKind,
    pub linear_damping: f32,
    pub gravity_scale: f32,
}

impl Default for RigidBody2D {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            linear_damping: 0.0,
            gravity_scale: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ColliderShape2D {
    Cuboid { half_extents: Vec2 },
    Ball { radius: f32 },
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Collider2D {
    pub shape: ColliderShape2D,
    pub friction: f32,
    pub restitution: f32,
}

impl Default for Collider2D {
    fn default() -> Self {
        Self {
            shape: ColliderShape2D::Cuboid {
                half_extents: Vec2::splat(0.5),
            },
            friction: 0.5,
            restitution: 0.1,
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct PhysicsHandle2D(pub RigidBodyHandle);

#[derive(Resource)]
pub struct PhysicsWorld2D {
    pub gravity: Vec2,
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
}

impl Default for PhysicsWorld2D {
    fn default() -> Self {
        Self {
            gravity: Vec2::new(0.0, -9.81),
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
        }
    }
}

impl PhysicsWorld2D {
    pub fn step(&mut self, dt: f32) {
        self.integration_parameters.dt = dt.max(1e-4);
        let gravity = Vector::new(self.gravity.x, self.gravity.y);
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
}

pub fn sync_spawned_bodies_2d(
    mut commands: me_ecs::Commands,
    mut phys: ResMut<PhysicsWorld2D>,
    q_new: Query<(Entity, &LocalTransform, &RigidBody2D, Option<&Collider2D>), Without<PhysicsHandle2D>>,
) {
    let phys = &mut *phys;
    for (entity, tr, rb, col) in &q_new {
        let builder = match rb.kind {
            BodyKind::Fixed => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::KinematicPosition => RigidBodyBuilder::kinematic_position_based(),
        };
        let body = builder
            .translation(Vector::new(tr.translation[0], tr.translation[1]))
            .linear_damping(rb.linear_damping)
            .gravity_scale(rb.gravity_scale)
            .build();
        let handle = phys.rigid_body_set.insert(body);
        if let Some(c) = col {
            let cb = match c.shape {
                ColliderShape2D::Cuboid { half_extents: h } => ColliderBuilder::cuboid(h.x, h.y),
                ColliderShape2D::Ball { radius } => ColliderBuilder::ball(radius),
            };
            let collider = cb.friction(c.friction).restitution(c.restitution).build();
            phys.collider_set
                .insert_with_parent(collider, handle, &mut phys.rigid_body_set);
        }
        commands.entity(entity).insert(PhysicsHandle2D(handle));
    }
}

pub fn step_physics_2d_system(
    time: Res<me_app::Time>,
    mut phys: ResMut<PhysicsWorld2D>,
    mut q_dyn: Query<(&mut LocalTransform, &RigidBody2D, &PhysicsHandle2D), With<PhysicsHandle2D>>,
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
            let angle = body.rotation().angle();
            tr.translation[0] = p.x;
            tr.translation[1] = p.y;
            tr.rotation = Quat::from_rotation_z(angle).to_array();
        }
    }
}
