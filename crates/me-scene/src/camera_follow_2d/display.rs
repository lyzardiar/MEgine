//! Convert committed fixed-step poses and camera centers into runtime-only transforms.

use super::{CameraFollowViewport2D, CameraProjection, live_pose, scene_has_3d_draws};
use bevy_ecs::prelude::*;
use me_base::{Affine3A, Mat4, Vec2};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform, transform::{RuntimeDisplayBody2D, RuntimeDisplayTransforms}};
use me_physics::{BodyDisplaySample2D, BodyKind, PhysicsWorld2D, RigidBody2D, RigidBodyInterpolation2D};
use me_render::{Camera3D, CameraFollow2D, RuntimeEntityBinding};
use std::collections::HashMap;

type FollowTarget = (Entity, Option<(Entity, u64)>);

#[derive(Clone, Copy)]
pub(crate) struct TargetPose {
    pub entity: Entity,
    pub affine: Affine3A,
    pub boundary: Option<(Entity, u64)>,
}

pub(super) struct CameraCenter {
    pub center: [f64; 2],
    pub target: Option<FollowTarget>,
    pub snap: bool,
}

#[derive(Clone, Copy, Component)]
pub(super) struct CameraCenterHistory {
    previous: [f64; 2],
    current: [f64; 2],
    target: Option<FollowTarget>,
}

impl CameraCenterHistory {
    pub(super) fn settle(&mut self) { self.previous = self.current; }

    pub(super) fn record(prior: Option<Self>, sample: CameraCenter, fixed_step: bool) -> Self {
        if let Some(prior) = prior.filter(|prior| !sample.snap && prior.target == sample.target) {
            if fixed_step { return Self { previous: prior.current, current: sample.center, target: sample.target }; }
            if prior.current == sample.center { return prior; }
        }
        Self { previous: sample.center, current: sample.center, target: sample.target }
    }

    fn center(self, displayed: &RuntimeDisplayTransforms, latest: bool, binding: RuntimeEntityBinding) -> [f64; 2] {
        if !latest && let Some((target, Some((body, _)))) = self.target
            && matches!(binding, RuntimeEntityBinding::Entity { entity, .. } if entity == target)
            && displayed.interpolation_source(target) == Some(body)
        {
            let alpha = f64::from(displayed.alpha());
            std::array::from_fn(|axis| self.previous[axis] + alpha * (self.current[axis] - self.previous[axis]))
        } else { self.current }
    }
}

fn committed_body(world: &World, entity: Entity) -> Option<(&PhysicsWorld2D, &RigidBody2D, BodyDisplaySample2D)> {
    let body = world.get::<RigidBody2D>(entity).filter(|body| body.enabled)?;
    let physics = world.get_resource::<PhysicsWorld2D>()?;
    Some((physics, body, physics.display_sample(entity)?))
}

fn display_body(physics: &PhysicsWorld2D, entity: Entity, sample: BodyDisplaySample2D, world: Mat4, alpha: Option<f32>, interpolating: bool) -> RuntimeDisplayBody2D {
    let pose = alpha.map_or(sample.current, |alpha| sample.previous.interpolate(sample.current, alpha));
    let world_angle = world.x_axis.y.atan2(world.x_axis.x);
    let current_angle = physics.display_basis_angle(entity, world_angle).unwrap_or(sample.current.angle);
    RuntimeDisplayBody2D { position: pose.position, angle_delta: pose.angle - current_angle, interpolating }
}

pub(crate) fn committed_pose(world: &World, entity: Entity, remaining: usize) -> Option<TargetPose> {
    let local = world.get::<LocalTransform>(entity)?.to_affine();
    if let Some((physics, _, sample)) = committed_body(world, entity) {
        let raw = Mat4::from(live_pose(world, entity, remaining)?);
        if !raw.is_finite() { return None; }
        let matrix = display_body(physics, entity, sample, raw, None, false).apply(raw);
        if !matrix.is_finite() { return None; }
        return Some(TargetPose { entity, affine: Affine3A::from_mat4(matrix), boundary: Some((entity, sample.revision)) });
    }
    let Some(parent) = world.get::<ParentEntity>(entity) else { return Some(TargetPose { entity, affine: local, boundary: None }); };
    let parent = committed_pose(world, parent.0, remaining.checked_sub(1)?)?;
    Some(TargetPose { entity, affine: parent.affine * local, boundary: parent.boundary })
}

pub(super) fn publish_display(world: &mut World, alpha: f32, latest: bool) {
    let bodies: HashMap<Entity, RuntimeDisplayBody2D> = if crate::hierarchy::has_live_component::<RigidBody2D>(world) {
        let mut query = world.query_filtered::<(Entity, &WorldTransform), With<RigidBody2D>>();
        query.iter(world).filter_map(|(entity, transform)| {
            let (physics, body, sample) = committed_body(world, entity)?;
            let interpolating = body.kind != BodyKind::Fixed && body.interpolation == RigidBodyInterpolation2D::Interpolate;
            let fraction = (interpolating && !latest).then_some(alpha);
            Some((entity, display_body(physics, entity, sample, transform.to_mat4(), fraction, interpolating)))
        }).collect()
    } else {
        HashMap::new()
    };
    let has_follow_history = crate::hierarchy::has_live_component::<CameraFollow2D>(world)
        && crate::hierarchy::has_live_component::<CameraCenterHistory>(world);
    if !has_follow_history {
        let tree = RuntimeDisplayTransforms::sample(world, alpha, &bodies, &HashMap::new());
        world.insert_resource(tree);
        return;
    }

    let viewport = *world.resource::<CameraFollowViewport2D>();
    let virtual_viewport = crate::virtual_camera_2d::follow_viewport(world, viewport);
    let mut cameras = world.query::<(Entity, Option<&Camera3D>, Option<&me_render::VirtualCamera2D>, &CameraFollow2D, &CameraCenterHistory, Option<&WorldTransform>)>();
    let has_bounds = cameras.iter(world).any(|(_, _, _, follow, _, _)| follow.bounds_enabled);
    let has_draws = has_bounds && scene_has_3d_draws(world);

    // Fast path: when there are no 2D rigid bodies, compute centers directly from WorldTransform
    // so RuntimeDisplayTransforms::sample runs only once even when camera_centers is non-empty.
    if bodies.is_empty() {
        let centers: HashMap<_, _> = cameras.iter(world).filter_map(|(entity, camera, virtual_camera, follow, history, world_transform)| {
            let virtual_camera = virtual_camera.filter(|vc| vc.supplies_follow(camera.is_some()));
            let camera = virtual_camera.map(|vc| vc.follow_camera()).or(camera.copied())?;
            if !camera.active || !follow.enabled || camera.projection != CameraProjection::Orthographic { return None; }
            let transform = world_transform?;
            let mut center = history.current;
            if let Some(bounds) = follow.active_bounds(&camera) {
                let pose = Affine3A::from_mat4(transform.to_mat4());
                let vp = if virtual_camera.is_some() { virtual_viewport } else { viewport };
                let half = vp.half_extents(&camera, pose, has_draws)?;
                center = bounds.clamp_center(center, half);
            }
            let center = Vec2::new(center[0] as f32, center[1] as f32);
            (center != transform.translation().truncate()).then_some((entity, center))
        }).collect();
        let tree = RuntimeDisplayTransforms::sample(world, alpha, &bodies, &centers);
        world.insert_resource(tree);
        return;
    }

    let tree = RuntimeDisplayTransforms::sample(world, alpha, &bodies, &HashMap::new());
    let mut cameras = world.query::<(Entity, Option<&Camera3D>, Option<&me_render::VirtualCamera2D>, &CameraFollow2D, &CameraCenterHistory, Option<&WorldTransform>)>();
    let centers: HashMap<_, _> = cameras.iter(world).filter_map(|(entity, camera, virtual_camera, follow, history, world_transform)| {
        let virtual_camera = virtual_camera.filter(|virtual_camera| virtual_camera.supplies_follow(camera.is_some()));
        let camera = virtual_camera.map(|camera| camera.follow_camera()).or(camera.copied())?;
        let camera = &camera;
        if !camera.active || !follow.enabled || camera.projection != CameraProjection::Orthographic { return None; }
        let transform = tree.get(entity).or(world_transform)?;
        let mut center = history.center(&tree, latest, follow.target);
        // Polygon confinement is the last screen-plan operation, after selecting the
        // real camera, final target and optional virtual override.
        if let Some(bounds) = follow.active_bounds(camera) {
            let pose = Affine3A::from_mat4(transform.to_mat4());
            let viewport = if virtual_camera.is_some() { virtual_viewport } else { viewport };
            let half = viewport.half_extents(camera, pose, has_draws)?;
            center = bounds.clamp_center(center, half);
        }
        let center = Vec2::new(center[0] as f32, center[1] as f32);
        (center != transform.translation().truncate()).then_some((entity, center))
    }).collect();
    let tree = if centers.is_empty() { tree } else { RuntimeDisplayTransforms::sample(world, alpha, &bodies, &centers) };
    world.insert_resource(tree);
}
