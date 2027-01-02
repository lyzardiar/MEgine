//! Shared scene simulation for orthographic camera follow.

use crate::{is_camera_follow_target_allowed, record_keys::SceneRecordId};
use bevy_ecs::{prelude::*, system::RunSystemOnce};
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage, Time};
use me_base::{Affine3A, FollowTransitionMode, Vec3, camera_follow_2d::{FollowBounds2D, SanitizedFollowParams2D}, camera_polygon_2d::ConvexPolygon2D};
use me_ecs::{HierarchyBuckets, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform, propagate_transforms_system};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_render::{Camera3D, CameraFollow2D, CameraFollowBoundsShape, CameraFollowRuntimeState2D, CameraFollowViewport2D, CameraProjection, MeshRenderer, RuntimeEntityBinding};

pub(crate) mod display;
use display::{CameraCenter, CameraCenterHistory, TargetPose, committed_pose, publish_display};

#[derive(Default, Resource)]
struct CameraFollowSession {
    playing: bool,
    sim_tick_active: bool,
    stepped: bool,
}

pub struct CameraFollow2DPlugin;

impl Plugin for CameraFollow2DPlugin {
    fn name(&self) -> &'static str { "me.camera_follow_2d" }

    fn build(&self, app: &mut App) {
        app.world.init_resource::<CameraFollowSession>();
        app.world.init_resource::<CameraFollowViewport2D>();
        app.add_systems(Stage::First, camera_follow_2d_begin_frame);
        app.add_systems(Stage::FixedUpdate, camera_follow_2d_fixed_update_system.after(me_script::ScriptFixedUpdate).after(PhysicsFixedUpdate).after(me_script::ScriptPhysicsEvents));
        app.add_systems(Stage::PostUpdate, camera_follow_2d_post_update_snap_system.after(me_physics::refresh_display_bindings).before(propagate_transforms_system));
        app.add_systems(Stage::PostUpdate, camera_follow_2d_publish_display_system.after(propagate_transforms_system));
        app.add_systems(Stage::Last, |mut session: ResMut<CameraFollowSession>| session.sim_tick_active = false);
    }
}

fn has_live_component<T: Component>(world: &World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

fn has_physics_2d(world: &World) -> bool {
    has_live_component::<me_physics::RigidBody2D>(world)
        || has_live_component::<me_physics::Collider2D>(world)
        || has_live_component::<me_physics::TilemapCollider2D>(world)
}

/// Call after script session startup and before the first render. Pending script requests from startup are retained.
pub fn begin_play_camera_follow_2d(world: &mut World) {
    begin_play_camera_follow_2d_with_propagate(world, true);
}

/// Same as `begin_play_camera_follow_2d`, allowing callers that immediately invoke
/// `propagate_transforms_system` (e.g. `tick_edit_only`) to skip a redundant full-world propagation
/// when no 2D follow camera, virtual camera rig, or 2D physics body is active.
pub fn begin_play_camera_follow_2d_with_propagate(world: &mut World, always_propagate: bool) {
    world.init_resource::<CameraFollowViewport2D>();
    world.insert_resource(CameraFollowSession { playing: true, ..Default::default() });
    clear_center_history(world);
    let has_follow = has_live_component::<CameraFollow2D>(world);
    let has_virtual = has_live_component::<me_render::VirtualCameraRig2D>(world);
    let has_physics = has_physics_2d(world);
    let needs_display = has_follow || has_virtual || has_physics;
    if (has_follow || has_physics) && world.contains_resource::<me_physics::PhysicsWorld2D>() {
        me_physics::sync_bodies_and_colliders_2d(world);
        world.resource_mut::<me_physics::PhysicsWorld2D>().settle_display_samples();
    }
    if has_follow {
        advance(world, None, true);
    }
    world.init_resource::<HierarchyBuckets>();
    if always_propagate || needs_display {
        world.run_system_once(propagate_transforms_system).expect("runtime display startup transform propagation");
    }
    if needs_display {
        publish_display(world, 0.0, false);
    } else {
        world.remove_resource::<RuntimeDisplayTransforms>();
    }
    crate::virtual_camera_2d::clear(world);
    if has_virtual {
        crate::virtual_camera_2d::publish(world, 0);
    }
}

/// Clear session-local simulation and diagnostics when the host stops Play.
pub fn end_play_camera_follow_2d(world: &mut World) {
    if let Some(mut session) = world.get_resource_mut::<CameraFollowSession>() { *session = CameraFollowSession::default(); }
    world.remove_resource::<RuntimeDisplayTransforms>();
    crate::virtual_camera_2d::clear(world);
    clear_center_history(world);
    let cameras: Vec<_> = world.query_filtered::<Entity, With<CameraFollowRuntimeState2D>>().iter(world).collect();
    for camera in cameras { world.entity_mut(camera).remove::<CameraFollowRuntimeState2D>(); }
}

fn clear_center_history(world: &mut World) {
    let cameras: Vec<_> = world.query_filtered::<Entity, With<CameraCenterHistory>>().iter(world).collect();
    for camera in cameras { world.entity_mut(camera).remove::<CameraCenterHistory>(); }
}

fn camera_follow_2d_begin_frame(world: &mut World) {
    let stepped = world.resource::<Time>().single_fixed_step;
    let mut session = world.resource_mut::<CameraFollowSession>();
    session.sim_tick_active = session.playing;
    let resuming = session.playing && session.stepped && !stepped;
    session.stepped = stepped;
    if resuming {
        if let Some(mut physics) = world.get_resource_mut::<me_physics::PhysicsWorld2D>() { physics.settle_display_samples(); }
        for mut history in world.query::<&mut CameraCenterHistory>().iter_mut(world) { history.settle(); }
    }
}

fn camera_follow_2d_fixed_update_system(world: &mut World) {
    if world.resource::<CameraFollowSession>().sim_tick_active {
        let dt = world.resource::<Time>().fixed_step_seconds().max(1e-4);
        advance(world, Some(dt), false);
    }
}

fn camera_follow_2d_post_update_snap_system(world: &mut World) {
    if world.resource::<CameraFollowSession>().sim_tick_active { advance(world, None, false); }
}

fn camera_follow_2d_publish_display_system(world: &mut World) {
    let session = world.resource::<CameraFollowSession>();
    let active = session.sim_tick_active;
    if !session.playing || (!active && !world.contains_resource::<RuntimeDisplayTransforms>()) { return; }
    // Drop the last 2D snapshot even on paused edits. Otherwise it masks fresh world transforms during extraction.
    let needs_display = has_live_component::<CameraFollow2D>(world) || has_live_component::<me_render::VirtualCameraRig2D>(world) || has_physics_2d(world);
    if !needs_display && world.remove_resource::<RuntimeDisplayTransforms>().is_some() {
        crate::virtual_camera_2d::clear(world);
    } else if !active {
        crate::virtual_camera_2d::clear_removed_rig(world);
    }
    if !active { return; }
    let time = *world.resource::<Time>();
    if needs_display {
        let alpha = if time.single_fixed_step { 1.0 } else { time.fixed_interpolation_alpha() };
        publish_display(world, alpha, time.single_fixed_step);
    } else {
        let viewport = *world.resource::<CameraFollowViewport2D>();
        crate::virtual_camera_2d::follow_viewport(world, viewport);
    }
    crate::virtual_camera_2d::publish(world, time.fixed_steps_this_frame);
}

// The same ordered pass handles starting, fixed integration and zero-dt pose/target changes.
fn advance(world: &mut World, fixed_dt: Option<f64>, starting: bool) {
    if !has_live_component::<CameraFollow2D>(world) && !has_live_component::<CameraFollowRuntimeState2D>(world) {
        return;
    }
    let removed: Vec<_> = world.query_filtered::<Entity, (With<CameraFollowRuntimeState2D>, Or<(Without<CameraFollow2D>, (Without<Camera3D>, Without<me_render::VirtualCamera2D>))>)>()
        .iter(world).collect();
    for entity in removed { world.entity_mut(entity).remove::<(CameraFollowRuntimeState2D, CameraCenterHistory)>(); }
    if !has_live_component::<CameraFollow2D>(world) { return; }
    let mut cameras: Vec<_> = world.query_filtered::<(Entity, Option<&HierarchyOrder>, &CameraFollow2D), Or<(With<Camera3D>, With<me_render::VirtualCamera2D>)>>()
        .iter(world).map(|(entity, order, follow)| (order.map_or(u32::MAX, |order| order.0), entity.to_bits(), entity, follow.bounds_enabled && follow.enabled)).collect();
    if cameras.is_empty() { return; }
    // A headless host may omit ScenePlugin, and authoring order is optional on non-drawable entities.
    if cameras.len() > 1 && cameras.iter().any(|entry| entry.0 == u32::MAX) {
        let order: std::collections::HashMap<_, _> = crate::hierarchy::scene_preorder(world).into_iter().zip(0u32..).collect();
        for entry in cameras.iter_mut().filter(|entry| entry.0 == u32::MAX) {
            if let Some(&position) = order.get(&entry.2) { entry.0 = position; }
        }
    }
    me_base::sort::sort_unstable_by_key(&mut cameras, |&(order, bits, ..)| (order, bits));
    let viewport = *world.resource::<CameraFollowViewport2D>();
    let virtual_viewport = crate::virtual_camera_2d::follow_viewport(world, viewport);
    let has_draws = cameras.iter().any(|entry| entry.3) && scene_has_3d_draws(world);
    let base = cameras.iter().any(|entry| world.get::<CameraFollow2D>(entry.2).is_some_and(CameraFollow2D::uses_polygon))
        .then(|| crate::virtual_camera_2d::main_base(world)).flatten();

    for (_, _, entity, _) in cameras {
        let real_camera = world.get::<Camera3D>(entity).copied();
        let virtual_camera = world.get::<me_render::VirtualCamera2D>(entity).copied()
            .filter(|camera| camera.supplies_follow(real_camera.is_some()));
        let camera = virtual_camera.map_or_else(|| real_camera.expect("queried camera"), |camera| camera.follow_camera());
        let mut follow = world.get::<CameraFollow2D>(entity).expect("queried follow").clone();
        if !follow.enabled || !camera.active || !hierarchy_active(world, entity) {
            if let Some(mut state) = world.get_mut::<CameraFollowRuntimeState2D>(entity) {
                state.warned_perspective = false;
                state.unsupported_polygon_view = false;
            }
            let mut owner = world.entity_mut(entity);
            owner.remove::<CameraCenterHistory>();
            if virtual_camera.is_some() { owner.remove::<CameraFollowRuntimeState2D>(); }
            continue;
        }
        let original_target = follow.target;
        let mut state = world.get::<CameraFollowRuntimeState2D>(entity).copied().unwrap_or_default();
        let center = update_camera(world, entity, camera, &mut follow, &mut state, if virtual_camera.is_some() { virtual_viewport } else { viewport },
            has_draws, fixed_dt, starting, base, virtual_camera.is_some());
        let mut owner = world.entity_mut(entity);
        if follow.target != original_target { owner.get_mut::<CameraFollow2D>().unwrap().target = follow.target; }
        owner.insert(state);
        if let Some(center) = center {
            let history = owner.get::<CameraCenterHistory>().copied();
            owner.insert(CameraCenterHistory::record(history, center, fixed_dt.is_some()));
        } else if !follow.uses_polygon() { owner.remove::<CameraCenterHistory>(); }
    }
}

fn scene_has_3d_draws(world: &mut World) -> bool {
    if !has_live_component::<MeshRenderer>(world) { return false; }
    let mut meshes = world.query_filtered::<(Entity, &MeshRenderer), With<WorldTransform>>();
    meshes.iter(world).any(|(entity, mesh)| mesh.enabled && mesh.mesh_id != u32::MAX && crate::hierarchy::is_hierarchy_active(world, entity))
}

pub fn camera_follow_polygon_screen_role(world: &World, entity: Entity) -> bool {
    own_polygon_screen_view(world, entity, crate::virtual_camera_2d::main_base(world))
}

fn own_polygon_screen_view(world: &World, entity: Entity, base: Option<Entity>) -> bool {
    if world.get::<me_render::VirtualCamera2D>(entity).is_some_and(|camera| camera.enabled) || world.get::<me_render::CameraTargetTexture>(entity).is_some()
        || world.get_resource::<me_render::ScreenCameraTargets2D>().is_some_and(|targets| targets.target(entity) != me_render::ScreenCameraTarget2D::Screen)
    { return false; }
    if world.get::<me_render::CameraStack2D>(entity).is_some() { return base == Some(entity); }
    let Some(mut stacks) = world.try_query::<(Entity, &me_render::CameraStack2D)>() else { return true; };
    !stacks.iter(world).filter(|(owner, _)| base.is_none_or(|base| *owner == base)).any(|(_, stack)| stack.overlays.iter()
        .any(|slot| matches!(slot.camera, RuntimeEntityBinding::Entity { entity: overlay, stable_id }
            if overlay == entity && crate::scene_record_id(world, entity) == Some(stable_id))))
}

#[allow(clippy::too_many_arguments)]
fn update_camera(
    world: &mut World, entity: Entity, camera: Camera3D, follow: &mut CameraFollow2D, state: &mut CameraFollowRuntimeState2D,
    viewport: CameraFollowViewport2D, has_draws: bool, fixed_dt: Option<f64>, starting: bool, base: Option<Entity>, virtual_role: bool,
) -> Option<CameraCenter> {
    let perspective = camera.projection != CameraProjection::Orthographic;
    warn_once(entity, &mut state.warned_perspective, perspective, "NonOrthographicCameraFollow");
    let polygon_role = follow.uses_polygon() && own_polygon_screen_view(world, entity, base);
    // The screen plan reports projection faults on its main member. Report other roles here.
    warn_once(entity, &mut state.unsupported_polygon_view, follow.uses_polygon() && !polygon_role, "UnsupportedPolygonView");
    if perspective { return None; }

    let local = world.get::<LocalTransform>(entity).copied()?;
    let parent = world.get::<ParentEntity>(entity).map_or(Some(Affine3A::IDENTITY), |parent| committed_pose(world, parent.0, 128).map(|pose| pose.affine));
    let parent_valid = parent.is_some_and(|pose| xy_determinant(pose).abs() >= 1e-8 && pose.is_finite());
    warn_once(entity, &mut state.warned_parent, !parent_valid, "DegenerateCameraParentTransform");
    let parent = parent.filter(|_| parent_valid)?;
    let pose = parent * local.to_affine();
    if !pose.is_finite() { return None; }
    let polygon_view = polygon_role && me_render::supports_polygon_view(&camera, pose);
    let polygon = if polygon_view {
        state.continuous_center_xy = state.last_written_center_xy.unwrap_or_else(|| xy(pose.translation.into()));
        let view = viewport.polygon_view(&camera, pose, base == Some(entity) && !has_draws)?;
        let polygon = ConvexPolygon2D::new(&follow.bounds_vertices).ok()?;
        Some((polygon, view))
    } else { None };
    if state.last_pose != Some((local, parent)) {
        state.continuous_center_xy = xy(pose.translation.into());
    }

    let params = SanitizedFollowParams2D::new(follow.offset, follow.dead_zone, follow.damping, follow.teleport_distance);
    let bounds = (follow.bounds_enabled && !follow.uses_polygon()).then(|| FollowBounds2D::from_authored(follow.bounds_min, follow.bounds_max));
    warn_once(entity, &mut state.warned_bounds, bounds.is_some_and(|(_, repaired)| repaired), "InvalidCameraFollowBounds");
    let view_bounds = bounds.and_then(|(bounds, _)| viewport.half_extents(&camera, pose, has_draws).map(|half| (bounds, half)));
    let can_write = bounds.is_none() || view_bounds.is_some();
    let sample = if virtual_role && crate::virtual_camera_2d::follow_dependency_invalid(world, entity, follow.target)
    { None } else { sample_target(world, entity, follow, state, virtual_role) };
    if state.warned_target_hierarchy {
        state.prev_target_world_xy = None;
        return None;
    }
    let mut center = state.continuous_center_xy;
    let mut snap = false;

    if let Some((id, target_pose)) = sample {
        let target = xy(target_pose.affine.translation.into());
        let changed = state.initial_start_done && state.last_target != Some(id);
        let recovering = state.last_target == Some(id) && state.prev_target_world_xy.is_none();
        let anchor = params.anchor(target);
        let teleported = if changed { false }
            else if let Some(previous) = state.prev_target_world_xy.or(state.last_active_target_xy) { params.teleported(previous, target) }
            else { recovering && params.teleported(center, anchor) };
        let transition_override = state.transition_override.take();
        let transition = transition_override.unwrap_or(follow.on_target_changed);
        snap = state.snap_requested || (!state.initial_start_done && follow.snap_on_start)
            || ((changed || recovering || transition_override.is_some()) && transition == FollowTransitionMode::Snap) || teleported;
        if snap { center = anchor; }
        else if !changed && let Some(dt) = fixed_dt { center = params.step(center, target, dt); }

        state.initial_start_done = true;
        state.last_target = Some(id);
        state.prev_target_world_xy = Some(target);
        state.last_active_target_xy = Some(target);
    } else {
        state.prev_target_world_xy = None;
        if follow.target == RuntimeEntityBinding::Unassigned {
            state.last_target = None;
            state.last_active_target_xy = None;
            state.snap_requested = false;
            state.transition_override = None;
        } else if !state.initial_start_done && follow.snap_on_start {
            state.snap_requested = true;
        }
    }

    if let Some((bounds, half)) = view_bounds { center = bounds.clamp_center(center, half); }
    if let Some((polygon, view)) = polygon {
        if !starting && fixed_dt.is_none() && !snap { return None; }
        center = polygon.solve(view, center).center;
    }
    let mut written = local;
    let solved = can_write && center.into_iter().all(f64::is_finite)
        && write_xy(world, entity, &mut written, parent, center);
    if solved {
        state.continuous_center_xy = center;
        state.last_written_center_xy = Some(center);
    }
    if snap { state.snap_requested = !solved; }
    state.last_pose = Some((written, parent));
    solved.then(|| CameraCenter { center, target: sample.map(|(_, pose)| (pose.entity, pose.boundary)), snap })
}

fn sample_target(world: &mut World, camera: Entity, follow: &mut CameraFollow2D, state: &mut CameraFollowRuntimeState2D, virtual_role: bool) -> Option<(u64, TargetPose)> {
    let binding = follow.target;
    let target = if virtual_role {
        crate::virtual_camera_2d::bound_candidate(world, binding)
    } else { match binding {
        RuntimeEntityBinding::Unassigned => {
            state.recover_missing = None;
            None
        }
        RuntimeEntityBinding::Entity { entity, stable_id } if world.get_entity(entity).is_ok() => {
            state.recover_missing = Some(stable_id);
            Some((entity, stable_id))
        }
        RuntimeEntityBinding::Entity { stable_id, .. } | RuntimeEntityBinding::Missing(stable_id) => {
            if matches!(binding, RuntimeEntityBinding::Entity { .. }) {
                state.recover_missing = Some(stable_id);
                follow.target = RuntimeEntityBinding::Missing(stable_id);
            }
            if state.recover_missing == Some(stable_id) {
                let mut query = world.query_filtered::<(Entity, &SceneRecordId), With<LocalTransform>>();
                let mut candidates = query.iter(world).filter(|&(_, id)| id.0 == stable_id);
                let candidate = candidates.next().filter(|_| candidates.next().is_none())
                    .filter(|&(entity, _)| is_camera_follow_target_allowed(world, camera, entity));
                candidate.map(|(entity, _)| {
                    follow.target = RuntimeEntityBinding::Entity { entity, stable_id };
                    (entity, stable_id)
                })
            } else { None }
        }
    }};
    let missing = match follow.target { RuntimeEntityBinding::Missing(id) => Some(id), _ => None };
    if let Some(stable_id) = missing && state.warned_missing != missing {
        tracing::warn!(?camera, stable_id, "CameraFollowTargetMissing");
    }
    state.warned_missing = missing;

    let invalid_hierarchy = target.is_some_and(|(entity, _)| !is_camera_follow_target_allowed(world, camera, entity));
    warn_once(camera, &mut state.warned_target_hierarchy, invalid_hierarchy, "InvalidCameraFollowTargetHierarchy");
    let (entity, id) = target.filter(|_| !invalid_hierarchy)?;
    if !hierarchy_active(world, entity) { return None; }
    let pose = committed_pose(world, entity, 128)?;
    pose.affine.is_finite().then_some((id, pose))
}

fn warn_once(entity: Entity, latch: &mut bool, condition: bool, message: &'static str) {
    if condition && !*latch { tracing::warn!(?entity, "{message}"); }
    *latch = condition;
}

pub(crate) fn hierarchy_active(world: &World, mut entity: Entity) -> bool {
    for _ in 0..=128 {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true; };
        entity = parent.0;
    }
    false
}

pub(crate) fn live_pose(world: &World, entity: Entity, remaining: usize) -> Option<Affine3A> {
    let local = world.get::<LocalTransform>(entity)?.to_affine();
    match world.get::<ParentEntity>(entity) {
        Some(parent) if remaining > 0 => Some(live_pose(world, parent.0, remaining - 1)? * local),
        Some(_) => None,
        None => Some(local),
    }
}

fn xy(position: Vec3) -> [f64; 2] { [f64::from(position.x), f64::from(position.y)] }

fn xy_determinant(parent: Affine3A) -> f64 {
    let [ux, uy] = xy(parent.matrix3.x_axis.into());
    let [vx, vy] = xy(parent.matrix3.y_axis.into());
    ux * vy - uy * vx
}

fn write_xy(world: &mut World, entity: Entity, local: &mut LocalTransform, parent: Affine3A, center: [f64; 2]) -> bool {
    let [ux, uy] = xy(parent.matrix3.x_axis.into());
    let [vx, vy] = xy(parent.matrix3.y_axis.into());
    let [wx, wy] = xy(parent.matrix3.z_axis.into());
    let [tx, ty] = xy(parent.translation.into());
    let z = f64::from(local.translation[2]);
    let [rx, ry] = [center[0] - (tx + z * wx), center[1] - (ty + z * wy)];
    let det = xy_determinant(parent);
    let next = [((vy * rx - vx * ry) / det) as f32, ((ux * ry - uy * rx) / det) as f32];
    if !next.into_iter().all(f32::is_finite) { return false; }
    let mut changed = false;
    for (coordinate, next) in local.translation[..2].iter_mut().zip(next) {
        if (*coordinate - next).abs() > 1e-7 {
            *coordinate = next;
            changed = true;
        }
    }
    if changed { world.get_mut::<LocalTransform>(entity).unwrap().translation = local.translation; }
    true
}

pub(crate) fn apply_script_command(world: &mut World, camera: Entity, command: me_script::ScriptCameraFollowCommand) {
    use me_script::ScriptCameraFollowCommand::*;
    let Some(mut follow) = world.get::<CameraFollow2D>(camera).cloned() else { return; };
    if world.get::<Camera3D>(camera).is_none() { return; }
    match command {
        Target { binding, mode } => {
            let target = match binding {
                None => RuntimeEntityBinding::Unassigned,
                Some((entity, stable_id)) => {
                    if !is_camera_follow_target_allowed(world, camera, entity) || crate::record_keys::record_id(world, entity) != stable_id { return; }
                    RuntimeEntityBinding::Entity { entity, stable_id }
                }
            };
            if follow.target == target { return; }
            follow.target = target;
            let mut owner = world.entity_mut(camera);
            let mut state = owner.entry::<CameraFollowRuntimeState2D>().or_default().into_mut();
            state.transition_override = mode;
            if target == RuntimeEntityBinding::Unassigned { state.snap_requested = false; }
        }
        Snap => {
            if follow.target != RuntimeEntityBinding::Unassigned {
                let mut owner = world.entity_mut(camera);
                owner.entry::<CameraFollowRuntimeState2D>().or_default().into_mut().snap_requested = true;
            }
        }
        Offset(offset) => follow.offset = offset,
        Bounds(bounds) => {
            follow.bounds_enabled = bounds.is_some();
            if let Some((min, max)) = bounds {
                (follow.bounds_min, follow.bounds_max) = (min, max);
                follow.bounds_shape = CameraFollowBoundsShape::Rectangle;
            }
        }
    }
    if world.get::<CameraFollow2D>(camera) != Some(&follow) { *world.get_mut::<CameraFollow2D>(camera).unwrap() = follow; }
}

#[cfg(test)]
#[path = "camera_follow_2d_tests.rs"]
mod tests;

#[cfg(test)]
mod display_tests;
