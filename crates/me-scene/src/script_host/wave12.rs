//! Wave 12 `SceneScriptHost` methods for AI, Vehicle, Cloth, and SoftBody components.

use crate::{
    AiNoiseQueue3D, AiPerceptionRuntime3D, BehaviorTreeAgent3D, BehaviorTreeRuntime3D,
};
use me_ai::{BlackboardValue, NoiseEvent};
use me_ecs::{Entity, World};
use me_physics::{Cloth3D, SoftBody3D, SoftBodyRuntime3D, Vehicle3D, VehicleRuntime3D};
use me_script::{
    ScriptBehaviorAction, ScriptBlackboardValue, ScriptPerceivedTarget, ScriptVehicleInput,
    ScriptVehicleTelemetry,
};

const MAX_BLACKBOARD_KEY_BYTES: usize = 128;

fn script_to_bb(value: ScriptBlackboardValue) -> Result<BlackboardValue, String> {
    match value {
        ScriptBlackboardValue::Bool(b) => Ok(BlackboardValue::Bool(b)),
        ScriptBlackboardValue::Number(n) => {
            if !n.is_finite() {
                return Err("InvalidBlackboardValue".into());
            }
            if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
                Ok(BlackboardValue::Int(n as i64))
            } else {
                let f = n as f32;
                if !f.is_finite() {
                    return Err("InvalidBlackboardValue".into());
                }
                Ok(BlackboardValue::Float(f))
            }
        }
        ScriptBlackboardValue::String(s) => Ok(BlackboardValue::String(s)),
        ScriptBlackboardValue::Vec3(v) => {
            if !v.iter().all(|c| c.is_finite()) {
                return Err("InvalidBlackboardValue".into());
            }
            Ok(BlackboardValue::Vec3(v))
        }
    }
}

fn bb_to_script(value: &BlackboardValue) -> Option<ScriptBlackboardValue> {
    match value {
        BlackboardValue::Bool(b) => Some(ScriptBlackboardValue::Bool(*b)),
        BlackboardValue::Int(i) => Some(ScriptBlackboardValue::Number(*i as f64)),
        BlackboardValue::Float(f) => f.is_finite().then_some(ScriptBlackboardValue::Number(f64::from(*f))),
        BlackboardValue::Vec3(v) => v.iter().all(|c| c.is_finite()).then_some(ScriptBlackboardValue::Vec3(*v)),
        BlackboardValue::String(s) => Some(ScriptBlackboardValue::String(s.clone())),
        BlackboardValue::EntityId(id) => Some(ScriptBlackboardValue::Number(*id as f64)),
    }
}

pub(super) fn set_blackboard_value(
    world: &mut World,
    entity: Entity,
    key: &str,
    value: Option<ScriptBlackboardValue>,
) -> Result<bool, String> {
    if key.is_empty() || key.len() > MAX_BLACKBOARD_KEY_BYTES || key.contains('\0') {
        return Err("InvalidBlackboardKey".into());
    }
    let Some(agent) = world.get::<BehaviorTreeAgent3D>(entity) else {
        return Ok(false);
    };
    let seed_entries = if world
        .get::<BehaviorTreeRuntime3D>(entity)
        .is_none_or(|rt| !rt.initialized)
    {
        let mut entries = agent
            .inline_tree
            .as_ref()
            .map(|tree| tree.default_blackboard.clone())
            .unwrap_or_default();
        entries.extend(agent.blackboard_overrides.iter().cloned());
        Some(entries)
    } else {
        None
    };
    let converted = value.map(script_to_bb).transpose()?;
    if world.get::<BehaviorTreeRuntime3D>(entity).is_none() {
        world.entity_mut(entity).insert(BehaviorTreeRuntime3D::default());
    }
    let Some(mut rt) = world.get_mut::<BehaviorTreeRuntime3D>(entity) else {
        return Ok(false);
    };
    if let Some(entries) = seed_entries {
        let prior = rt.blackboard.snapshot_entries();
        rt.blackboard.clear();
        rt.blackboard.apply_entries(&entries);
        rt.blackboard.apply_entries(&prior);
        rt.initialized = true;
    }
    match converted {
        Some(v) => {
            rt.blackboard.set(key.to_owned(), v);
        }
        None => {
            rt.blackboard.remove(key);
        }
    }
    Ok(true)
}

pub(super) fn get_blackboard_value(
    world: &World,
    entity: Entity,
    key: &str,
) -> Option<ScriptBlackboardValue> {
    if let Some(rt) = world.get::<BehaviorTreeRuntime3D>(entity) {
        if rt.initialized {
            return rt.blackboard.get(key).and_then(bb_to_script);
        }
        if let Some(val) = rt.blackboard.get(key) {
            return bb_to_script(val);
        }
    }
    let agent = world.get::<BehaviorTreeAgent3D>(entity)?;
    let entry = agent.blackboard_overrides.iter().rev().find(|e| e.key == key)?;
    bb_to_script(&entry.value)
}

pub(super) fn get_perceived_target(world: &World, entity: Entity) -> Option<ScriptPerceivedTarget> {
    let rt = world.get::<AiPerceptionRuntime3D>(entity)?;
    let primary = rt.state.primary_target.as_ref()?;
    let target = Entity::try_from_bits(primary.target_id)
        .filter(|&e| world.get_entity(e).is_ok());
    Some(ScriptPerceivedTarget {
        target,
        last_known_pos: primary.last_known_pos,
        awareness: primary.awareness,
        visible: primary.currently_visible,
        heard: primary.currently_heard,
    })
}

pub(super) fn emit_ai_noise(
    world: &mut World,
    source: Option<Entity>,
    position: [f32; 3],
    radius: f32,
    loudness: f32,
    team_id: u32,
) -> Result<bool, String> {
    if !position.iter().all(|v| v.is_finite())
        || !radius.is_finite()
        || radius < 0.0
        || !loudness.is_finite()
        || loudness < 0.0
    {
        return Err("InvalidNoiseEvent".into());
    }
    if !world.contains_resource::<AiNoiseQueue3D>() {
        world.insert_resource(AiNoiseQueue3D::default());
    }
    if let Some(mut queue) = world.get_resource_mut::<AiNoiseQueue3D>() {
        queue.push(NoiseEvent {
            source_entity_id: source.map_or(0, Entity::to_bits),
            position,
            radius,
            loudness,
            team_id,
        });
    }
    Ok(true)
}

pub(super) fn peek_behavior_actions(
    world: &World,
    entity: Entity,
) -> Vec<ScriptBehaviorAction> {
    let Some(rt) = world.get::<BehaviorTreeRuntime3D>(entity) else {
        return Vec::new();
    };
    rt.pending_actions
        .iter()
        .map(|a| ScriptBehaviorAction {
            name: a.name.clone(),
            payload: a.payload.clone(),
        })
        .collect()
}

pub(super) fn clear_behavior_actions(world: &mut World, entity: Entity) -> Result<(), String> {
    if let Some(mut rt) = world.get_mut::<BehaviorTreeRuntime3D>(entity) {
        rt.pending_actions.clear();
    }
    Ok(())
}

pub(super) fn set_vehicle_input(
    world: &mut World,
    entity: Entity,
    input: ScriptVehicleInput,
) -> Result<bool, String> {
    let Some(mut vehicle) = world.get_mut::<Vehicle3D>(entity) else {
        return Ok(false);
    };
    if let Some(t) = input.throttle {
        if !t.is_finite() {
            return Err("InvalidVehicleInput".into());
        }
        vehicle.throttle = t.clamp(-1.0, 1.0);
    }
    if let Some(b) = input.brake {
        if !b.is_finite() {
            return Err("InvalidVehicleInput".into());
        }
        vehicle.brake = b.clamp(0.0, 1.0);
    }
    if let Some(s) = input.steer {
        if !s.is_finite() {
            return Err("InvalidVehicleInput".into());
        }
        vehicle.steer = s.clamp(-1.0, 1.0);
    }
    if let Some(h) = input.handbrake {
        vehicle.handbrake = h;
    }
    Ok(true)
}

pub(super) fn get_vehicle_telemetry(world: &World, entity: Entity) -> Option<ScriptVehicleTelemetry> {
    let vehicle = world.get::<Vehicle3D>(entity)?;
    let wheel_count = vehicle.wheels.len() as u32;
    let (speed_mps, grounded_wheels) = world
        .get::<VehicleRuntime3D>(entity)
        .map_or((0.0, 0), |rt| (rt.speed_mps, rt.grounded_wheels));
    Some(ScriptVehicleTelemetry {
        speed_mps,
        grounded_wheels,
        wheel_count,
    })
}

pub(super) fn set_cloth_wind(
    world: &mut World,
    entity: Entity,
    wind: [f32; 3],
    turbulence: Option<f32>,
) -> Result<bool, String> {
    if !wind.iter().all(|v| v.is_finite())
        || turbulence.is_some_and(|t| !t.is_finite() || t < 0.0)
    {
        return Err("InvalidClothWind".into());
    }
    let Some(mut cloth) = world.get_mut::<Cloth3D>(entity) else {
        return Ok(false);
    };
    cloth.wind_velocity = wind;
    if let Some(t) = turbulence {
        cloth.wind_turbulence = t;
    }
    Ok(true)
}

pub(super) fn add_soft_body_impulse(
    world: &mut World,
    entity: Entity,
    impulse: [f32; 3],
) -> Result<bool, String> {
    if !impulse.iter().all(|v| v.is_finite()) {
        return Err("InvalidSoftBodyImpulse".into());
    }
    if world.get::<SoftBody3D>(entity).is_none() {
        return Ok(false);
    }
    if world.get::<SoftBodyRuntime3D>(entity).is_none() {
        world.entity_mut(entity).insert(SoftBodyRuntime3D::default());
    }
    if let Some(mut rt) = world.get_mut::<SoftBodyRuntime3D>(entity) {
        rt.pending_impulse += me_base::Vec3::from_array(impulse);
    }
    Ok(true)
}
