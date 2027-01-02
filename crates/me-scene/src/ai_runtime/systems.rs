//! Fixed-step ECS systems for AI perception and Behavior Tree execution.

use super::{
    AiNoiseQueue3D, AiPerception3D, AiPerceptionRuntime3D, AiStimulusSource3D,
    BehaviorTreeAgent3D, BehaviorTreeRegistry3D, BehaviorTreeRuntime3D, EmittedBtAction,
    MAX_PENDING_BT_ACTIONS, asset_cache_key,
};
use me_ai::{
    AiPerceptionState, BehaviorTreeAsset, Blackboard, BlackboardValue, BtCommand, BtRunner,
    BtTickInput, StimulusCandidate, step_perception,
};
use me_app::Time;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World, WorldTransform};
use std::sync::Arc;

/// Write only changed perception keys to `bb` to avoid redundant writes and allocations.
fn sync_changed_perception_to_blackboard(state: &AiPerceptionState, bb: &mut Blackboard) {
    use me_ai::perception::{
        BB_AWARENESS, BB_HAS_TARGET, BB_LAST_NOISE_POS, BB_TARGET_ENTITY, BB_TARGET_POS,
        BB_TARGET_VISIBLE,
    };
    let set_bool = |bb: &mut Blackboard, key: &str, v: bool| {
        if bb.get(key) != Some(&BlackboardValue::Bool(v)) {
            bb.set(key, BlackboardValue::Bool(v));
        }
    };
    let set_float = |bb: &mut Blackboard, key: &str, v: f32| {
        if bb.get(key) != Some(&BlackboardValue::Float(v)) {
            bb.set(key, BlackboardValue::Float(v));
        }
    };
    let set_vec3 = |bb: &mut Blackboard, key: &str, v: [f32; 3]| {
        if bb.get(key) != Some(&BlackboardValue::Vec3(v)) {
            bb.set(key, BlackboardValue::Vec3(v));
        }
    };
    let set_entity = |bb: &mut Blackboard, key: &str, v: u64| {
        if bb.get(key) != Some(&BlackboardValue::EntityId(v)) {
            bb.set(key, BlackboardValue::EntityId(v));
        }
    };
    let remove_if_present = |bb: &mut Blackboard, key: &str| {
        if bb.get(key).is_some() {
            bb.remove(key);
        }
    };

    if let Some(target) = &state.primary_target {
        set_bool(bb, BB_HAS_TARGET, true);
        set_entity(bb, BB_TARGET_ENTITY, target.target_id);
        set_vec3(bb, BB_TARGET_POS, target.last_known_pos);
        set_float(bb, BB_AWARENESS, target.awareness);
        set_bool(bb, BB_TARGET_VISIBLE, target.currently_visible);
    } else {
        set_bool(bb, BB_HAS_TARGET, false);
        remove_if_present(bb, BB_TARGET_ENTITY);
        remove_if_present(bb, BB_TARGET_POS);
        set_float(bb, BB_AWARENESS, 0.0);
        set_bool(bb, BB_TARGET_VISIBLE, false);
    }

    if let Some(noise_pos) = state.last_noise_pos {
        set_vec3(bb, BB_LAST_NOISE_POS, noise_pos);
    } else {
        remove_if_present(bb, BB_LAST_NOISE_POS);
    }
}

fn safe_rotation_from_mat4(mat: me_base::Mat4, fallback: Quat) -> Quat {
    if mat.is_finite() && mat.determinant().abs() > 1e-8 {
        let (_, rot, _) = mat.to_scale_rotation_translation();
        if rot.is_finite() && rot.length_squared() > 1e-6 {
            return rot.normalize();
        }
    }
    fallback
}

fn entity_world_pos_rot_forward(
    wt: Option<&WorldTransform>,
    local: Option<&LocalTransform>,
) -> (Vec3, Quat, Vec3) {
    if let Some(wt) = wt {
        let mat = wt.to_mat4();
        let pos = wt.translation();
        let rot = safe_rotation_from_mat4(mat, local.map_or(Quat::IDENTITY, LocalTransform::rotation_quat));
        // MEgine right-handed forward convention is -Z.
        let fwd = mat.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        let forward = if fwd == Vec3::ZERO { Vec3::NEG_Z } else { fwd };
        return (pos, rot, forward);
    }
    if let Some(local) = local {
        let pos = local.translation_vec();
        let rot = local.rotation_quat();
        let fwd = (rot * Vec3::NEG_Z).normalize_or_zero();
        let forward = if fwd == Vec3::ZERO { Vec3::NEG_Z } else { fwd };
        return (pos, rot, forward);
    }
    (Vec3::ZERO, Quat::IDENTITY, Vec3::NEG_Z)
}

fn is_same_or_descendant(world: &World, mut entity: Entity, target: Entity) -> bool {
    let mut guard = 0usize;
    while guard < 128 {
        if entity == target {
            return true;
        }
        let Some(parent) = world.get::<ParentEntity>(entity) else {
            return false;
        };
        entity = parent.0;
        guard += 1;
    }
    false
}

fn fixed_dt(world: &World) -> f32 {
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |t| t.fixed_dt);
    if dt.is_finite() && dt > 0.0 { dt } else { 1.0 / 60.0 }
}

/// Step all active [`AiPerception3D`] sensors using world-space stimulus sources and queued noise.
pub fn step_ai_perception_3d_system(world: &mut World) {
    let dt = fixed_dt(world);
    let noises = world
        .get_resource_mut::<AiNoiseQueue3D>()
        .map(|mut q| q.drain_all())
        .unwrap_or_default();

    let observers: Vec<(Entity, AiPerception3D, Vec3, Quat, Vec3)> = {
        let mut query = world.query::<(Entity, &AiPerception3D, Option<&WorldTransform>, Option<&LocalTransform>)>();
        let mut out = Vec::new();
        for (entity, perception, wt, local) in query.iter(world) {
            if !perception.enabled || !crate::hierarchy::is_hierarchy_active(world, entity) {
                continue;
            }
            let (pos, rot, forward) = entity_world_pos_rot_forward(wt, local);
            out.push((entity, perception.clone(), pos, rot, forward));
        }
        out.sort_by_key(|(e, _, _, _, _)| e.to_bits());
        out
    };
    if observers.is_empty() {
        return;
    }

    let candidates: Vec<StimulusCandidate> = {
        let mut query = world.query::<(Entity, &AiStimulusSource3D, Option<&WorldTransform>, Option<&LocalTransform>)>();
        let mut out = Vec::new();
        for (entity, src, wt, local) in query.iter(world) {
            if !src.enabled || !crate::hierarchy::is_hierarchy_active(world, entity) {
                continue;
            }
            let (base_pos, src_rot, _) = entity_world_pos_rot_forward(wt, local);
            let pos = base_pos + (src_rot * Vec3::from_array(src.target_offset));
            out.push(StimulusCandidate {
                entity_id: entity.to_bits(),
                position: pos.to_array(),
                team_id: src.team_id,
                visible: src.visible,
                visibility_multiplier: src.visibility_multiplier,
                ambient_noise_radius: src.noise_radius,
                ambient_noise_loudness: src.noise_loudness,
            });
        }
        out.sort_by_key(|c| c.entity_id);
        out
    };
    let no_inputs = candidates.is_empty() && noises.is_empty();

    for (observer_entity, perception, obs_pos, obs_rot, obs_fwd) in observers {
        let (has_runtime, idle) = match world.get::<AiPerceptionRuntime3D>(observer_entity) {
            Some(rt) => (
                true,
                no_inputs
                    && rt.state.records.is_empty()
                    && rt.state.primary_target.is_none()
                    && rt.state.last_noise_pos.is_none(),
            ),
            None => (false, no_inputs),
        };
        if idle {
            // Avoid dirtying Changed<AiPerceptionRuntime3D> while completely idle.
            if !has_runtime
                && let Ok(mut em) = world.get_entity_mut(observer_entity)
            {
                em.insert(AiPerceptionRuntime3D::default());
            }
            continue;
        }
        let mut runtime = if has_runtime {
            world
                .get_mut::<AiPerceptionRuntime3D>(observer_entity)
                .map(|mut rt_mut| std::mem::take(&mut *rt_mut))
                .unwrap_or_default()
        } else {
            AiPerceptionRuntime3D::default()
        };
        runtime.elapsed += dt;
        let elapsed = runtime.elapsed;
        let mut sense_cfg = perception.config.clone();
        sense_cfg.eye_offset = (obs_rot * Vec3::from_array(sense_cfg.eye_offset)).to_array();

        #[cfg(feature = "physics-3d")]
        {
            let physics = world.get_resource::<me_physics::PhysicsWorld3D>();
            let los_mask = perception.los_layer_mask;
            step_perception(
                obs_pos.to_array(),
                obs_fwd.to_array(),
                observer_entity.to_bits(),
                &sense_cfg,
                &candidates,
                &noises,
                |eye, target, target_id| {
                    let Some(physics) = physics else {
                        return true;
                    };
                    let eye_v = Vec3::from_array(eye);
                    let target_v = Vec3::from_array(target);
                    let delta = target_v - eye_v;
                    let dist = delta.length();
                    if !dist.is_finite() || dist <= 1e-5 {
                        return true;
                    }
                    let dir = delta / dist;
                    let filter = me_physics::QueryFilter3D {
                        layer_mask: los_mask,
                        include_sensors: false,
                        include_solids: true,
                        exclude_entity: Some(observer_entity),
                    };
                    let hit = physics.raycast_filtered(eye_v, dir, dist, true, filter);
                    match hit {
                        None => true,
                        Some(h) => {
                            let target_entity = Entity::from_bits(target_id);
                            h.entity
                                .is_some_and(|hit_entity| is_same_or_descendant(world, hit_entity, target_entity))
                        }
                    }
                },
                dt,
                elapsed,
                &mut runtime.state,
            );
        }

        #[cfg(not(feature = "physics-3d"))]
        {
            step_perception(
                obs_pos.to_array(),
                obs_fwd.to_array(),
                observer_entity.to_bits(),
                &sense_cfg,
                &candidates,
                &noises,
                |_eye, _target, _target_id| true,
                dt,
                elapsed,
                &mut runtime.state,
            );
        }

        if let Some(mut bt_rt) = world.get_mut::<BehaviorTreeRuntime3D>(observer_entity) {
            sync_changed_perception_to_blackboard(&runtime.state, &mut bt_rt.blackboard);
        }
        if has_runtime {
            if let Some(mut rt_mut) = world.get_mut::<AiPerceptionRuntime3D>(observer_entity) {
                *rt_mut = runtime;
            }
        } else if let Ok(mut em) = world.get_entity_mut(observer_entity) {
            em.insert(runtime);
        }
    }
}

/// Step all active [`BehaviorTreeAgent3D`] agents and execute emitted commands.
pub fn step_behavior_trees_3d_system(world: &mut World) {
    let dt = fixed_dt(world);

    let agents: Vec<(Entity, Vec3, Vec3, bool, f32)> = {
        let mut query = world.query::<(Entity, &BehaviorTreeAgent3D, Option<&WorldTransform>, Option<&LocalTransform>)>();
        let mut out = Vec::new();
        for (entity, agent, wt, local) in query.iter(world) {
            let active = agent.enabled && crate::hierarchy::is_hierarchy_active(world, entity);
            let (pos, _, fwd) = entity_world_pos_rot_forward(wt, local);
            out.push((entity, pos, fwd, active, agent.tick_interval_secs));
        }
        out.sort_by_key(|(e, _, _, _, _)| e.to_bits());
        out
    };

    for (entity, agent_pos, agent_fwd, active, tick_interval_secs) in agents {
        if !active {
            reset_bt_runtime(world, entity);
            continue;
        }
        let (desired_key, resolved_asset, is_inline, registry_rev) = resolve_agent_asset(world, entity);
        let Some(asset) = resolved_asset else {
            reset_bt_runtime(world, entity);
            continue;
        };

        let has_rt = world.get::<BehaviorTreeRuntime3D>(entity).is_some();
        let (needs_init, asset_changed, was_loaded, initialized) = match world.get::<BehaviorTreeRuntime3D>(entity) {
            Some(rt) => {
                let changed = match (rt.loaded_asset.as_ref(), is_inline) {
                    (None, _) => true,
                    (Some(loaded), true) => !Arc::ptr_eq(loaded, &asset) && loaded.as_ref() != asset.as_ref(),
                    (Some(loaded), false) => !Arc::ptr_eq(loaded, &asset),
                };
                (!rt.initialized || rt.loaded_key != desired_key || changed, changed, rt.loaded_asset.is_some(), rt.initialized)
            }
            None => (true, true, false, false),
        };
        let _ = asset_changed;

        let interval = if tick_interval_secs.is_finite() {
            tick_interval_secs.max(0.0)
        } else {
            0.0
        };

        // Fast path: skip cloning/inserting BehaviorTreeRuntime3D when tick interval has not elapsed.
        if has_rt && !needs_init && interval > 0.0 {
            let should_tick = if let Some(mut rt_mut) = world.get_mut::<BehaviorTreeRuntime3D>(entity) {
                rt_mut.elapsed += dt;
                rt_mut.tick_accumulator += dt;
                rt_mut.tick_accumulator + 1e-6 >= interval
            } else {
                false
            };
            if !should_tick {
                continue;
            }
        }

        let mut rt = if has_rt {
            world
                .get_mut::<BehaviorTreeRuntime3D>(entity)
                .map(|mut rt_mut| std::mem::take(&mut *rt_mut))
                .unwrap_or_default()
        } else {
            BehaviorTreeRuntime3D::default()
        };

        if needs_init {
            let overrides = world
                .get::<BehaviorTreeAgent3D>(entity)
                .map(|a| a.blackboard_overrides.clone())
                .unwrap_or_default();
            if !initialized {
                let prior_script_entries = rt.blackboard.snapshot_entries();
                rt.blackboard.clear();
                rt.blackboard.apply_entries(&asset.default_blackboard);
                rt.blackboard.apply_entries(&overrides);
                rt.blackboard.apply_entries(&prior_script_entries);
            } else if was_loaded {
                rt.blackboard.clear();
                rt.blackboard.apply_entries(&asset.default_blackboard);
                rt.blackboard.apply_entries(&overrides);
            }
            rt.runner.reset();
            rt.loaded_asset = Some(Arc::clone(&asset));
            rt.loaded_key = desired_key;
            rt.loaded_registry_rev = registry_rev;
            rt.initialized = true;
            rt.tick_accumulator = 0.0;
            rt.elapsed = 0.0;
        } else if !is_inline {
            rt.loaded_registry_rev = registry_rev;
        }

        let perceived_target = if let Some(perception_rt) = world.get::<AiPerceptionRuntime3D>(entity) {
            sync_changed_perception_to_blackboard(&perception_rt.state, &mut rt.blackboard);
            perception_rt.state.primary_target.clone()
        } else {
            None
        };

        if needs_init || interval <= 0.0 {
            rt.elapsed += dt;
            rt.tick_accumulator += dt;
        }
        let should_tick = interval <= 0.0 || rt.tick_accumulator + 1e-6 >= interval;
        if !should_tick {
            if has_rt {
                if let Some(mut rt_mut) = world.get_mut::<BehaviorTreeRuntime3D>(entity) {
                    *rt_mut = rt;
                }
            } else if let Ok(mut em) = world.get_entity_mut(entity) {
                em.insert(rt);
            }
            continue;
        }
        let step_dt = if interval <= 0.0 {
            dt
        } else {
            let s = rt.tick_accumulator;
            rt.tick_accumulator = 0.0;
            s
        };
        let input = BtTickInput {
            dt: step_dt,
            elapsed_time: rt.elapsed,
            agent_position: agent_pos.to_array(),
            agent_forward: agent_fwd.to_array(),
            perceived_target,
        };
        let output = BtRunner::tick(&asset, &mut rt.runner, &mut rt.blackboard, &input);
        rt.last_status = output.status;
        let commands = output.commands;

        for cmd in commands {
            execute_bt_command(world, entity, cmd, step_dt, &mut rt.pending_actions);
        }

        if has_rt {
            if let Some(mut rt_mut) = world.get_mut::<BehaviorTreeRuntime3D>(entity) {
                *rt_mut = rt;
            }
        } else if let Ok(mut em) = world.get_entity_mut(entity) {
            em.insert(rt);
        }
    }
}

fn reset_bt_runtime(world: &mut World, entity: Entity) {
    if let Some(mut rt) = world.get_mut::<BehaviorTreeRuntime3D>(entity)
        && (rt.initialized || rt.loaded_asset.is_some() || !rt.pending_actions.is_empty())
    {
        rt.loaded_asset = None;
        rt.loaded_key.clear();
        rt.loaded_registry_rev = 0;
        rt.pending_actions.clear();
        rt.runner.reset();
        rt.initialized = false;
        rt.tick_accumulator = 0.0;
        rt.elapsed = 0.0;
    }
}

fn resolve_agent_asset(
    world: &mut World,
    entity: Entity,
) -> (String, Option<Arc<BehaviorTreeAsset>>, bool, u64) {
    let registry_rev = world
        .get_resource::<BehaviorTreeRegistry3D>()
        .map_or(0, BehaviorTreeRegistry3D::revision);
    let existing = world
        .get::<BehaviorTreeRuntime3D>(entity)
        .and_then(|rt| {
            rt.loaded_asset
                .as_ref()
                .map(|a| (rt.loaded_key.as_str(), rt.loaded_registry_rev, a))
        });
    let Some(agent) = world.get::<BehaviorTreeAgent3D>(entity) else {
        return (String::new(), None, false, registry_rev);
    };
    if let Some(inline) = &agent.inline_tree {
        let key = format!("inline:{}", inline.name);
        if let Some((existing_key, _, existing_asset)) = existing
            && existing_key == key
            && existing_asset.as_ref() == inline
        {
            return (key, Some(Arc::clone(existing_asset)), true, registry_rev);
        }
        if inline.validate().is_err() {
            return (key, None, true, registry_rev);
        }
        return (key, Some(Arc::new(inline.clone())), true, registry_rev);
    }
    let key = asset_cache_key(agent.asset_guid, &agent.asset_path);
    if key.is_empty() {
        return (key, None, false, registry_rev);
    }
    if let Some((existing_key, existing_rev, existing_asset)) = existing
        && existing_key == key
        && existing_rev == registry_rev
    {
        return (key, Some(Arc::clone(existing_asset)), false, registry_rev);
    }
    let (guid, path) = (agent.asset_guid, agent.asset_path.clone());
    let asset = world
        .get_resource_mut::<BehaviorTreeRegistry3D>()
        .and_then(|mut reg| reg.resolve_asset(guid, &path));
    (key, asset, false, registry_rev)
}

fn execute_bt_command(
    world: &mut World,
    entity: Entity,
    cmd: BtCommand,
    step_dt: f32,
    pending_actions: &mut Vec<EmittedBtAction>,
) {
    match cmd {
        BtCommand::MoveTo {
            target,
            stop_distance,
            speed,
        } => {
            #[cfg(feature = "navigation")]
            {
                let nav_handled = if let Some(mut nav_agent) = world.get_mut::<crate::NavAgent3D>(entity) {
                    if stop_distance.is_finite() && stop_distance >= 0.0 {
                        nav_agent.stopping_distance = stop_distance;
                    }
                    if speed.is_finite() && speed >= 0.0 {
                        nav_agent.speed = speed;
                    }
                    let agent_type_id = nav_agent.agent_type_id;
                    let has_navmesh = crate::navigation::is_navigation_play(world)
                        && crate::navigation::registry::published_navigation(world)
                            .for_agent_type(agent_type_id)
                            .and_then(|slot| slot.mesh.as_ref())
                            .is_some();
                    if has_navmesh {
                        let target_vec = Vec3::from_array(target);
                        let already_targeted = world.get::<crate::NavAgentRuntime3D>(entity).is_some_and(|rt| {
                            rt.state == crate::navigation::AgentState::Moving
                                && rt.destination.is_some_and(|dest| dest.distance_squared(target_vec) < 1e-4)
                        });
                        if !already_targeted {
                            crate::navigation::set_agent_destination_3d(
                                world,
                                entity,
                                target_vec,
                                crate::navigation::NavQueryOptions3D::default(),
                            );
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if nav_handled {
                    return;
                }
            }
            move_entity_direct_xz(world, entity, target, stop_distance, speed, step_dt);
        }
        BtCommand::StopMove => {
            crate::navigation::stop_nav_agent_3d(world, entity);
        }
        BtCommand::FaceDirection {
            direction,
            turn_speed_deg,
        } => {
            face_direction_yaw(world, entity, direction, turn_speed_deg, step_dt);
        }
        BtCommand::EmitAction { name, payload } => {
            if pending_actions.len() >= MAX_PENDING_BT_ACTIONS {
                pending_actions.remove(0);
            }
            pending_actions.push(EmittedBtAction { name, payload });
        }
    }
}

fn parent_world_mat(world: &World, entity: Entity) -> Option<me_base::Mat4> {
    world
        .get::<ParentEntity>(entity)
        .and_then(|p| world.get::<WorldTransform>(p.0))
        .map(WorldTransform::to_mat4)
        .filter(|m| m.is_finite() && m.determinant().abs() > 1e-8)
}

fn move_entity_direct_xz(
    world: &mut World,
    entity: Entity,
    target: [f32; 3],
    stop_distance: f32,
    speed: f32,
    step_dt: f32,
) {
    if !speed.is_finite() || speed <= 0.0 || !step_dt.is_finite() || step_dt <= 0.0 {
        return;
    }
    let parent_mat = parent_world_mat(world, entity);
    let Some(mut local) = world.get_mut::<LocalTransform>(entity) else {
        return;
    };
    let cur_world = parent_mat.map_or_else(
        || local.translation_vec(),
        |pm| pm.transform_point3(local.translation_vec()),
    );
    let dx = target[0] - cur_world.x;
    let dz = target[2] - cur_world.z;
    let dist = (dx * dx + dz * dz).sqrt();
    if !dist.is_finite() || dist <= stop_distance.max(0.0) || dist <= 1e-5 {
        return;
    }
    let rem = (dist - stop_distance.max(0.0)).max(0.0);
    let step = (speed * step_dt).min(rem);
    let inv = dist.recip();
    let nx = dx * inv;
    let nz = dz * inv;
    let next_world = Vec3::new(cur_world.x + nx * step, cur_world.y, cur_world.z + nz * step);
    // MEgine forward is -Z: yaw around +Y aligning -Z with (nx, nz).
    let world_rot = Quat::from_rotation_y((-nx).atan2(-nz));
    if let Some(pm) = parent_mat {
        local.translation = pm.inverse().transform_point3(next_world).to_array();
        let parent_rot = safe_rotation_from_mat4(pm, Quat::IDENTITY);
        local.rotation = (parent_rot.inverse() * world_rot).normalize().to_array();
    } else {
        local.translation = next_world.to_array();
        local.rotation = world_rot.to_array();
    }
}

fn face_direction_yaw(
    world: &mut World,
    entity: Entity,
    direction: [f32; 3],
    turn_speed_deg: f32,
    step_dt: f32,
) {
    let dx = direction[0];
    let dz = direction[2];
    let len_sq = dx * dx + dz * dz;
    if !len_sq.is_finite() || len_sq <= 1e-6 {
        return;
    }
    let parent_mat = parent_world_mat(world, entity);
    let parent_rot = parent_mat.map_or(Quat::IDENTITY, |pm| safe_rotation_from_mat4(pm, Quat::IDENTITY));
    let Some(mut local) = world.get_mut::<LocalTransform>(entity) else {
        return;
    };
    let target_yaw = (-dx).atan2(-dz);
    let current_world = parent_rot * local.rotation_quat();
    let cur_fwd = current_world * Vec3::NEG_Z;
    let cur_yaw = (-cur_fwd.x).atan2(-cur_fwd.z);
    let mut delta = target_yaw - cur_yaw;
    while delta > std::f32::consts::PI {
        delta -= std::f32::consts::TAU;
    }
    while delta < -std::f32::consts::PI {
        delta += std::f32::consts::TAU;
    }
    let next_yaw = if turn_speed_deg.is_finite() && turn_speed_deg > 0.0 && step_dt > 0.0 {
        let max_step = turn_speed_deg.to_radians() * step_dt;
        cur_yaw + delta.clamp(-max_step, max_step)
    } else {
        target_yaw
    };
    let world_rot = Quat::from_rotation_y(next_yaw);
    local.rotation = if parent_mat.is_some() {
        (parent_rot.inverse() * world_rot).normalize().to_array()
    } else {
        world_rot.to_array()
    };
}
