//! Authored `Ragdoll3D` component and runtime skeleton/physics synchronization.

use bevy_ecs::prelude::*;
use me_anim::{Skeleton, SkinMatrices, SkinMatrixGpu, SkinPlaybackSet3D};
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{IntoScheduleConfigs, LocalTransform, ParentEntity};
use me_physics::{
    ConeTwistLimits3D, PhysicsWorld3D, RagdollBonePose, RagdollBoneSource, RagdollBuildConfig,
    RagdollHandle, RagdollLocalPose, RagdollMode, build_ragdoll_definition,
    estimate_bone_velocities, evaluate_skin_matrices_3d, pose_from_matrix_3d,
    write_ragdoll_to_local_poses,
};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct Ragdoll3D {
    pub enabled: bool,
    pub start_as_ragdoll: bool,
    pub default_mass_per_bone: f32,
    pub capsule_radius_ratio: f32,
    pub cone_half_angle_deg: f32,
    pub twist_min_angle_deg: f32,
    pub twist_max_angle_deg: f32,
    pub blend_out_duration: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub friction: f32,
    pub excluded_bones: Vec<String>,
}

impl Default for Ragdoll3D {
    fn default() -> Self {
        Self {
            enabled: true,
            start_as_ragdoll: false,
            default_mass_per_bone: 5.0,
            capsule_radius_ratio: 0.18,
            cone_half_angle_deg: 45.0,
            twist_min_angle_deg: -35.0,
            twist_max_angle_deg: 35.0,
            blend_out_duration: 0.35,
            linear_damping: 0.15,
            angular_damping: 0.5,
            friction: 0.6,
            excluded_bones: Vec::new(),
        }
    }
}

impl Ragdoll3D {
    pub fn is_valid(&self) -> bool {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        let non_neg = |v: f32| v.is_finite() && v >= 0.0;
        positive(self.default_mass_per_bone)
            && positive(self.capsule_radius_ratio)
            && self.capsule_radius_ratio <= 0.5
            && self.cone_half_angle_deg.is_finite()
            && (0.0..=180.0).contains(&self.cone_half_angle_deg)
            && self.twist_min_angle_deg.is_finite()
            && self.twist_max_angle_deg.is_finite()
            && (-180.0..=180.0).contains(&self.twist_min_angle_deg)
            && (-180.0..=180.0).contains(&self.twist_max_angle_deg)
            && self.twist_min_angle_deg <= self.twist_max_angle_deg
            && non_neg(self.blend_out_duration)
            && non_neg(self.linear_damping)
            && non_neg(self.angular_damping)
            && non_neg(self.friction)
    }

    pub fn to_build_config(&self) -> RagdollBuildConfig {
        RagdollBuildConfig {
            default_mass_per_bone: self.default_mass_per_bone.max(0.01),
            capsule_radius_ratio: self.capsule_radius_ratio.clamp(0.01, 0.45),
            default_limits: ConeTwistLimits3D {
                use_cone_limit: true,
                cone_half_angle_deg: self.cone_half_angle_deg,
                use_twist_limit: true,
                twist_min_angle_deg: self.twist_min_angle_deg,
                twist_max_angle_deg: self.twist_max_angle_deg,
            }
            .sanitized(),
            linear_damping: self.linear_damping.max(0.0),
            angular_damping: self.angular_damping.max(0.0),
            friction: self.friction.max(0.0),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RagdollImpulseTarget {
    BoneIndex(usize),
    BoneName(String),
}

#[derive(Clone, Debug)]
struct PendingImpulse {
    target: RagdollImpulseTarget,
    impulse: Vec3,
    world_point: Option<Vec3>,
}

/// Live runtime state managed by `sync_ragdoll_3d_*` systems (never serialized).
#[derive(Component, Clone, Debug, Default)]
pub struct RagdollRuntime3D {
    pub handle: Option<RagdollHandle>,
    pub mode: RagdollMode,
    pub body_count: usize,
    pub joint_count: usize,
    pub last_blend_weight: Option<f32>,
    built_config: Option<Ragdoll3D>,
    built_joint_count: usize,
    cached_parents: Vec<Option<usize>>,
    cached_inverse_binds: Vec<Mat4>,
    previous_world_poses: Vec<RagdollBonePose>,
    last_local_poses: Vec<RagdollLocalPose>,
    auto_started: bool,
    pending_enable: bool,
    pending_disable_blend: Option<f32>,
    pending_impulses: Vec<PendingImpulse>,
}

impl RagdollRuntime3D {
    fn clear_binding(&mut self) {
        self.handle = None;
        self.mode = RagdollMode::Animated;
        self.body_count = 0;
        self.joint_count = 0;
        self.last_blend_weight = None;
        self.built_config = None;
        self.built_joint_count = 0;
        self.cached_parents.clear();
        self.cached_inverse_binds.clear();
        self.previous_world_poses.clear();
        self.last_local_poses.clear();
    }
}

fn skeleton_cache(skeleton: &Skeleton) -> (Vec<Option<usize>>, Vec<Mat4>) {
    (
        skeleton.joints.iter().map(|j| j.parent).collect(),
        skeleton.joints.iter().map(|j| j.inverse_bind_matrix).collect(),
    )
}

#[derive(Resource, Default)]
struct RagdollRegistry3D {
    handles: HashMap<Entity, RagdollHandle>,
}

pub fn register_ragdoll_3d_systems(app: &mut App) {
    app.world.init_resource::<RagdollRegistry3D>();
    app.add_systems(
        Stage::FixedUpdate,
        (
            sync_ragdoll_3d_before_physics
                .after(me_script::ScriptFixedUpdate)
                .before(PhysicsFixedUpdate)
                .run_if(any_ragdoll_or_active),
            sync_ragdoll_3d_after_physics
                .after(PhysicsFixedUpdate)
                .after(SkinPlaybackSet3D)
                .run_if(any_ragdoll_or_active),
        ),
    );
}

fn any_ragdoll_or_active(
    ragdolls: Query<(), With<Ragdoll3D>>,
    registry: Option<Res<RagdollRegistry3D>>,
) -> bool {
    !ragdolls.is_empty() || registry.is_some_and(|r| !r.handles.is_empty())
}

/// Clear the scene-side handles after replacing its physics world.
pub fn clear_ragdoll_3d_runtime(world: &mut World) {
    world.remove_resource::<RagdollRegistry3D>();
    let entities: Vec<_> = world.query_filtered::<Entity, With<RagdollRuntime3D>>().iter(world).collect();
    for entity in entities { world.entity_mut(entity).remove::<RagdollRuntime3D>(); }
}

pub fn enable_ragdoll_3d(world: &mut World, entity: Entity) -> bool {
    let Ok(mut row) = world.get_entity_mut(entity) else { return false; };
    if row.get::<Ragdoll3D>().is_none_or(|r| !r.enabled) { return false; }
    if let Some(mut runtime) = row.get_mut::<RagdollRuntime3D>() {
        runtime.pending_enable = true;
        runtime.pending_disable_blend = None;
    } else {
        row.insert(RagdollRuntime3D { pending_enable: true, ..Default::default() });
    }
    true
}

pub fn disable_ragdoll_3d(world: &mut World, entity: Entity, blend_duration: Option<f32>) -> bool {
    let Ok(mut row) = world.get_entity_mut(entity) else { return false; };
    let Some(default_blend) = row.get::<Ragdoll3D>().map(|r| r.blend_out_duration) else {
        return false;
    };
    let duration = blend_duration.unwrap_or(default_blend);
    let duration = if duration.is_finite() { duration.max(0.0) } else { 0.0 };
    if let Some(mut runtime) = row.get_mut::<RagdollRuntime3D>() {
        runtime.pending_disable_blend = Some(duration);
        runtime.pending_enable = false;
    } else {
        row.insert(RagdollRuntime3D { pending_disable_blend: Some(duration), ..Default::default() });
    }
    true
}

pub fn apply_ragdoll_impulse_3d(
    world: &mut World,
    entity: Entity,
    target: RagdollImpulseTarget,
    impulse: Vec3,
    world_point: Option<Vec3>,
) -> bool {
    if !impulse.is_finite() || world_point.is_some_and(|p| !p.is_finite()) {
        return false;
    }
    let Ok(mut row) = world.get_entity_mut(entity) else { return false; };
    if row.get::<Ragdoll3D>().is_none() { return false; }
    let entry = PendingImpulse { target, impulse, world_point };
    if let Some(mut runtime) = row.get_mut::<RagdollRuntime3D>() {
        runtime.pending_impulses.push(entry);
    } else {
        row.insert(RagdollRuntime3D { pending_impulses: vec![entry], ..Default::default() });
    }
    true
}

/// Build a rig-independent bone source list from an ECS `Skeleton`.
pub fn build_ragdoll_sources_from_skeleton(
    skeleton: &Skeleton,
    ragdoll: &Ragdoll3D,
) -> Vec<RagdollBoneSource> {
    let n = skeleton.joints.len();
    let mut bind_models = vec![Mat4::IDENTITY; n];
    for (i, joint) in skeleton.joints.iter().enumerate() {
        let ibm = joint.inverse_bind_matrix;
        let det = ibm.determinant();
        if det.is_finite() && det.abs() > 1e-8 {
            bind_models[i] = ibm.inverse();
        } else {
            let local = joint.rest_pose.to_mat4();
            bind_models[i] = match joint.parent {
                Some(p) if p < i => bind_models[p] * local,
                _ => local,
            };
        }
    }
    skeleton
        .joints
        .iter()
        .enumerate()
        .map(|(i, joint)| {
            let mut src = RagdollBoneSource::new(&joint.name, joint.parent, bind_models[i]);
            src.include = !ragdoll.excluded_bones.iter().any(|name| name == &joint.name);
            src
        })
        .collect()
}

pub(crate) fn entity_world_matrix(world: &World, entity: Entity) -> Mat4 {
    const MAX_DEPTH: usize = 256;
    let mut chain = [Entity::PLACEHOLDER; MAX_DEPTH];
    let mut len = 0usize;
    let mut cursor = Some(entity);
    while let Some(e) = cursor {
        if len >= MAX_DEPTH || chain[..len].contains(&e) {
            return Mat4::IDENTITY;
        }
        chain[len] = e;
        len += 1;
        cursor = world.get::<ParentEntity>(e).map(|p| p.0);
    }
    let mut mat = Mat4::IDENTITY;
    for &e in chain[..len].iter().rev() {
        if let Some(local) = world.get::<LocalTransform>(e) {
            mat *= Mat4::from_scale_rotation_translation(
                Vec3::from_array(local.scale),
                local.rotation_quat(),
                Vec3::from_array(local.translation),
            );
        }
    }
    mat
}

fn current_model_matrices(skeleton: &Skeleton, matrices: Option<&SkinMatrices>) -> Vec<Mat4> {
    let n = skeleton.joints.len();
    if let Some(m) = matrices.filter(|m| m.model_space.len() == n) {
        return m.model_space.clone();
    }
    let mut out = vec![Mat4::IDENTITY; n];
    for (i, joint) in skeleton.joints.iter().enumerate() {
        let local = joint.rest_pose.to_mat4();
        out[i] = match joint.parent {
            Some(p) if p < i => out[p] * local,
            _ => local,
        };
    }
    out
}

fn local_poses_from_models(skeleton: &Skeleton, models: &[Mat4]) -> Vec<RagdollLocalPose> {
    skeleton
        .joints
        .iter()
        .enumerate()
        .map(|(i, joint)| {
            let Some(&model) = models.get(i) else {
                return RagdollLocalPose {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: joint.rest_pose.scale,
                };
            };
            let local_mat = match joint.parent {
                Some(p) if p < i => match models.get(p) {
                    Some(&pm) => pm.inverse() * model,
                    None => model,
                },
                _ => model,
            };
            let pose = pose_from_matrix_3d(local_mat).unwrap_or_default();
            RagdollLocalPose {
                translation: pose.translation,
                rotation: pose.rotation,
                scale: joint.rest_pose.scale,
            }
        })
        .collect()
}

fn prune_stale_ragdolls(world: &mut World) {
    let physics = world.resource::<PhysicsWorld3D>();
    let removed: Vec<_> = world.resource::<RagdollRegistry3D>().handles.iter().filter_map(|(&entity, &handle)| {
        let exists_in_physics = physics.ragdoll_definition(handle).is_some();
        let keep = exists_in_physics && world.get_entity(entity).is_ok_and(|row| {
            row.get::<Ragdoll3D>().is_some_and(|r| r.enabled)
                && row.get::<Skeleton>().is_some_and(|skeleton| !skeleton.joints.is_empty())
                && row.get::<RagdollRuntime3D>().is_some_and(|runtime| runtime.handle == Some(handle))
        });
        (!keep).then_some((entity, handle, exists_in_physics))
    }).collect();
    for (entity, handle, exists_in_physics) in removed {
        if exists_in_physics { world.resource_mut::<PhysicsWorld3D>().remove_ragdoll(handle); }
        world.resource_mut::<RagdollRegistry3D>().handles.remove(&entity);
        if let Some(mut runtime) = world.get_mut::<RagdollRuntime3D>(entity) {
            runtime.clear_binding();
            if !exists_in_physics { runtime.auto_started = false; }
        }
    }
}

pub fn sync_ragdoll_3d_before_physics(world: &mut World) {
    if !world.contains_resource::<PhysicsWorld3D>() { return; }
    world.init_resource::<RagdollRegistry3D>();
    prune_stale_ragdolls(world);
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |t| t.fixed_dt.max(1e-4));
    let entities: Vec<Entity> = world
        .query_filtered::<Entity, (With<Ragdoll3D>, With<Skeleton>)>()
        .iter(world)
        .collect();

    for entity in entities {
        let Some((enabled, start_as_ragdoll)) = world.get::<Ragdoll3D>(entity).map(|r| (r.enabled, r.start_as_ragdoll)) else {
            continue;
        };
        if !enabled {
            if let Some(old) = world.resource_mut::<RagdollRegistry3D>().handles.remove(&entity) {
                world.resource_mut::<PhysicsWorld3D>().remove_ragdoll(old);
            }
            if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
                rt.clear_binding();
            }
            continue;
        }
        let Some(joint_count) = world.get::<Skeleton>(entity).map(|s| s.joints.len()) else {
            continue;
        };
        if joint_count == 0 { continue; }
        if world.get::<RagdollRuntime3D>(entity).is_none() {
            world.entity_mut(entity).insert(RagdollRuntime3D::default());
        }

        let needs_rebuild = {
            let Some(ragdoll) = world.get::<Ragdoll3D>(entity) else { continue; };
            let Some(rt) = world.get::<RagdollRuntime3D>(entity) else { continue; };
            rt.handle.is_none()
                || rt.built_config.as_ref() != Some(ragdoll)
                || rt.built_joint_count != joint_count
        };
        if needs_rebuild {
            let Some(ragdoll) = world.get::<Ragdoll3D>(entity).cloned() else { continue; };
            if let Some(old) = world.get::<RagdollRuntime3D>(entity).and_then(|rt| rt.handle) {
                world.resource_mut::<PhysicsWorld3D>().remove_ragdoll(old);
                world.resource_mut::<RagdollRegistry3D>().handles.remove(&entity);
                if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
                    rt.clear_binding();
                }
            }
            let Some(sources) = world.get::<Skeleton>(entity).map(|s| build_ragdoll_sources_from_skeleton(s, &ragdoll)) else {
                continue;
            };
            let Ok(def) = build_ragdoll_definition(&sources, &ragdoll.to_build_config()) else {
                continue;
            };
            let Ok(handle) = world.resource_mut::<PhysicsWorld3D>().create_ragdoll(def) else {
                continue;
            };
            world.resource_mut::<RagdollRegistry3D>().handles.insert(entity, handle);
            let cached = world.get::<Skeleton>(entity).map(skeleton_cache);
            if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
                rt.handle = Some(handle);
                rt.mode = RagdollMode::Animated;
                rt.body_count = 0;
                rt.joint_count = 0;
                rt.built_config = Some(ragdoll);
                rt.built_joint_count = joint_count;
                if let Some((parents, inverse_binds)) = cached {
                    rt.cached_parents = parents;
                    rt.cached_inverse_binds = inverse_binds;
                }
                rt.previous_world_poses.clear();
            }
        }

        let Some(handle) = world.get::<RagdollRuntime3D>(entity).and_then(|rt| rt.handle) else {
            continue;
        };
        let (has_pending_work, need_captured_locals) = {
            let Some(rt) = world.get::<RagdollRuntime3D>(entity) else { continue; };
            let auto_enable = start_as_ragdoll && !rt.auto_started;
            let pending = rt.pending_enable
                || auto_enable
                || rt.pending_disable_blend.is_some()
                || !rt.pending_impulses.is_empty();
            (pending, pending && rt.last_local_poses.len() != joint_count)
        };
        let root_world = entity_world_matrix(world, entity);
        let Some(models) = world.get::<Skeleton>(entity).map(|s| current_model_matrices(s, world.get::<SkinMatrices>(entity))) else {
            continue;
        };
        let bone_world_poses: Vec<RagdollBonePose> = {
            let physics = world.resource::<PhysicsWorld3D>();
            let Some(def) = physics.ragdoll_definition(handle) else { continue; };
            def.bones
                .iter()
                .map(|b| {
                    models
                        .get(b.bone_index)
                        .and_then(|&m| pose_from_matrix_3d(root_world * m))
                        .unwrap_or_default()
                })
                .collect()
        };

        if !has_pending_work {
            if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
                rt.previous_world_poses = bone_world_poses;
            }
            continue;
        }

        let fallback_locals = need_captured_locals
            .then(|| world.get::<Skeleton>(entity).map(|s| local_poses_from_models(s, &models)))
            .flatten();
        let (do_enable, disable_blend, impulses, prev_poses, captured_locals, bone_world_poses) = {
            let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) else { continue; };
            let auto_enable = start_as_ragdoll && !rt.auto_started;
            if auto_enable { rt.auto_started = true; }
            let do_enable = rt.pending_enable || auto_enable;
            rt.pending_enable = false;
            let disable_blend = rt.pending_disable_blend.take();
            let impulses = std::mem::take(&mut rt.pending_impulses);
            let (prev, current_poses) = if do_enable {
                let prev = std::mem::replace(&mut rt.previous_world_poses, bone_world_poses.clone());
                (prev, Some(bone_world_poses))
            } else {
                rt.previous_world_poses = bone_world_poses;
                (Vec::new(), None)
            };
            let captured = if rt.last_local_poses.len() == joint_count {
                rt.last_local_poses.clone()
            } else {
                fallback_locals.unwrap_or_default()
            };
            (do_enable, disable_blend, impulses, prev, captured, current_poses)
        };

        if do_enable && let Some(bone_world_poses) = bone_world_poses {
            let velocities = if prev_poses.len() == bone_world_poses.len() {
                estimate_bone_velocities(&prev_poses, &bone_world_poses, dt)
            } else {
                Vec::new()
            };
            if world
                .resource_mut::<PhysicsWorld3D>()
                .enable_ragdoll(handle, &bone_world_poses, &velocities)
                .is_ok()
                && let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity)
            {
                rt.last_local_poses = captured_locals.clone();
                rt.previous_world_poses = bone_world_poses;
            }
        }
        if let Some(blend_duration) = disable_blend {
            world.resource_mut::<PhysicsWorld3D>().disable_ragdoll(
                handle,
                blend_duration,
                (blend_duration > 0.0).then_some(captured_locals),
            );
        }
        for pending in impulses {
            let bone_index = match pending.target {
                RagdollImpulseTarget::BoneIndex(idx) => Some(idx),
                RagdollImpulseTarget::BoneName(name) => world
                    .get::<Skeleton>(entity)
                    .and_then(|s| s.joints.iter().position(|j| j.name == name)),
            };
            if let Some(idx) = bone_index {
                world.resource_mut::<PhysicsWorld3D>().apply_ragdoll_impulse(
                    handle,
                    idx,
                    pending.impulse,
                    pending.world_point,
                );
            }
        }
        let (mode, bodies, joints) = {
            let physics = world.resource::<PhysicsWorld3D>();
            (
                physics.ragdoll_mode(handle).unwrap_or(RagdollMode::Animated),
                physics.ragdoll_body_count(handle),
                physics.ragdoll_joint_count(handle),
            )
        };
        if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
            rt.mode = mode;
            rt.body_count = bodies;
            rt.joint_count = joints;
        }
    }
}

pub fn sync_ragdoll_3d_after_physics(world: &mut World) {
    if !world.contains_resource::<PhysicsWorld3D>() { return; }
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |t| t.fixed_dt.max(1e-4));
    let entities: Vec<Entity> = world
        .query_filtered::<Entity, (With<Ragdoll3D>, With<RagdollRuntime3D>, With<Skeleton>)>()
        .iter(world)
        .collect();

    for entity in entities {
        if !world.get::<Ragdoll3D>(entity).is_some_and(|r| r.enabled)
            || !crate::hierarchy::is_hierarchy_active(world, entity)
        {
            continue;
        }
        let Some(handle) = world.get::<RagdollRuntime3D>(entity).and_then(|rt| rt.handle) else {
            continue;
        };
        let Some(joint_count) = world.get::<Skeleton>(entity).map(|s| s.joints.len()) else {
            continue;
        };
        if joint_count == 0 { continue; }
        let mode = world.resource::<PhysicsWorld3D>().ragdoll_mode(handle).unwrap_or(RagdollMode::Animated);
        if mode == RagdollMode::Animated {
            continue;
        }

        let cache_stale = world
            .get::<RagdollRuntime3D>(entity)
            .is_none_or(|rt| rt.cached_parents.len() != joint_count || rt.cached_inverse_binds.len() != joint_count);
        if cache_stale {
            let refreshed = world.get::<Skeleton>(entity).map(skeleton_cache);
            if let (Some((parents, inverse_binds)), Some(mut rt)) = (refreshed, world.get_mut::<RagdollRuntime3D>(entity)) {
                rt.cached_parents = parents;
                rt.cached_inverse_binds = inverse_binds;
            }
        }
        let Some((parents, inverse_binds)) = world.get::<RagdollRuntime3D>(entity).map(|rt| {
            (rt.cached_parents.clone(), rt.cached_inverse_binds.clone())
        }) else {
            continue;
        };
        let Some(models) = world.get::<Skeleton>(entity).map(|s| current_model_matrices(s, world.get::<SkinMatrices>(entity))) else {
            continue;
        };
        let root_world = entity_world_matrix(world, entity);
        let root_inv = root_world.inverse();
        let root_rot = pose_from_matrix_3d(root_world).map_or(Quat::IDENTITY, |p| p.rotation);

        let fallback_locals = world
            .get::<RagdollRuntime3D>(entity)
            .is_some_and(|rt| rt.last_local_poses.len() != joint_count)
            .then(|| world.get::<Skeleton>(entity).map(|s| local_poses_from_models(s, &models)))
            .flatten();
        let mut local_poses = match world.get::<RagdollRuntime3D>(entity) {
            Some(rt) if rt.last_local_poses.len() == joint_count => rt.last_local_poses.clone(),
            Some(_) => fallback_locals.unwrap_or_default(),
            None => continue,
        };
        let mut blend_weight = None;
        let updated = match mode {
            RagdollMode::Ragdoll => {
                let sampled = world.resource::<PhysicsWorld3D>().sample_ragdoll_poses(handle);
                let def = world.resource::<PhysicsWorld3D>().ragdoll_definition(handle).cloned();
                if let (Some(poses), Some(def)) = (sampled, def) {
                    write_ragdoll_to_local_poses(
                        &parents,
                        root_inv,
                        root_rot,
                        &def,
                        &poses,
                        &mut local_poses,
                    );
                    true
                } else {
                    false
                }
            }
            RagdollMode::BlendingToAnimated => {
                let Some(animated) = world.get::<Skeleton>(entity).map(|s| local_poses_from_models(s, &models)) else {
                    continue;
                };
                let mut out = animated.clone();
                blend_weight = world
                    .resource_mut::<PhysicsWorld3D>()
                    .advance_ragdoll_blend(handle, dt, &animated, &mut out);
                if blend_weight.is_some() {
                    local_poses = out;
                    true
                } else {
                    false
                }
            }
            RagdollMode::Animated => false,
        };

        if updated {
            let mut out_model = Vec::new();
            let mut out_palette = Vec::new();
            evaluate_skin_matrices_3d(&parents, &local_poses, &inverse_binds, &mut out_model, &mut out_palette);
            if let Some(mut skin_mats) = world.get_mut::<SkinMatrices>(entity) {
                skin_mats.model_space = out_model;
                skin_mats.palette = out_palette.into_iter().map(SkinMatrixGpu::from_mat4).collect();
            } else {
                world.entity_mut(entity).insert(SkinMatrices {
                    model_space: out_model,
                    palette: out_palette.into_iter().map(SkinMatrixGpu::from_mat4).collect(),
                });
            }
            let next_mode = world.resource::<PhysicsWorld3D>().ragdoll_mode(handle).unwrap_or(RagdollMode::Animated);
            if let Some(mut rt) = world.get_mut::<RagdollRuntime3D>(entity) {
                rt.mode = next_mode;
                rt.last_local_poses = local_poses;
                rt.last_blend_weight = blend_weight;
            }
        }
    }
}

#[cfg(test)]
#[path = "ragdoll_3d_tests.rs"]
mod ragdoll_3d_tests;
