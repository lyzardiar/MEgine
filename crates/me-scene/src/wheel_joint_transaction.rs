use crate::{CanvasComponentEdit, SceneActive, SceneOp, TransientSceneEntity, TxError, record_keys::record_id, scene_switch::SceneInstance};
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_physics::{BodyKind, PhysicsWorld2D, RelativeJointSceneFilter2D, RigidBody2D, RuntimeBodyBinding, WheelJoint2D,
    WheelJointFrame2D, capture_wheel_joint_anchor_2d, wheel_joint_frame_2d};
use std::collections::{HashMap, HashSet};

pub(super) fn numbers_finite(joint: WheelJoint2D) -> bool {
    joint.local_anchor_a.into_iter().chain(joint.local_anchor_b).chain([joint.suspension_axis_deg, joint.frequency_hz,
        joint.damping_ratio, joint.target_speed_deg_per_sec, joint.max_motor_torque]).all(f32::is_finite)
}

fn active(world: &World, mut entity: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if world.get::<SceneActive>(entity).is_some_and(|value| !value.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true; };
        entity = parent.0;
    }
    false
}

fn connection(world: &World, owner: Entity, binding: RuntimeBodyBinding) -> Result<Entity, &'static str> {
    let RuntimeBodyBinding::Entity { entity, stable_id } = binding else { return Err("No connected body"); };
    if entity == owner { return Err("Cannot connect to this object"); }
    if world.get_entity(entity).is_err() || record_id(world, entity) != stable_id { return Err("Connected body was removed or changed"); }
    let generation = |entity| world.get::<SceneInstance>(entity).map(|instance| instance.generation);
    if world.get::<LocalTransform>(entity).is_none() || world.get::<TransientSceneEntity>(entity).is_some() || generation(owner) != generation(entity)
        || world.get_resource::<RelativeJointSceneFilter2D>().is_some_and(|filter| !(filter.0)(world, owner, entity)) {
        return Err("Connected body belongs to another scene");
    }
    let body = world.get::<RigidBody2D>(entity).ok_or("Target has no Rigidbody 2D")?;
    if !body.enabled { return Err("Target Rigidbody 2D disabled"); }
    if !active(world, entity) { return Err("Target inactive"); }
    if world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.body_is_frozen(entity)) { return Err("Target frozen"); }
    if wheel_joint_frame_2d(world, entity).is_none() { return Err("Target pose unavailable"); }
    Ok(entity)
}

pub(super) fn validate_binding_edit(world: &World, owner: Entity, joint: WheelJoint2D) -> Result<(), TxError> {
    if matches!(joint.connected_body, RuntimeBodyBinding::Entity { .. })
        && world.get::<WheelJoint2D>(owner).is_none_or(|previous| previous.connected_body != joint.connected_body) {
        connection(world, owner, joint.connected_body).map_err(TxError::InvalidWheelJoint2D)?;
    }
    Ok(())
}

fn frames(world: &World, owner: Entity, joint: WheelJoint2D) -> Option<(WheelJointFrame2D, WheelJointFrame2D)> {
    let RuntimeBodyBinding::Entity { entity, .. } = joint.connected_body else { return None; };
    Some((wheel_joint_frame_2d(world, owner)?, wheel_joint_frame_2d(world, entity)?))
}

#[derive(Default)]
pub(super) struct Snapshot {
    explicit: HashSet<Entity>,
    transforms: bool,
    before: HashMap<Entity, (WheelJoint2D, Option<(WheelJointFrame2D, WheelJointFrame2D)>)>,
}

pub(super) fn snapshot(world: &mut World, ops: &[SceneOp]) -> Snapshot {
    let mut result = Snapshot::default();
    for op in ops {
        match op {
            SceneOp::SetCanvasComponent { entity_bits, component } if matches!(component.as_ref(), CanvasComponentEdit::WheelJoint2D(Some(_))) => {
                if let Some(owner) = Entity::try_from_bits(*entity_bits) { result.explicit.insert(owner); }
            }
            SceneOp::SetTransform { .. } | SceneOp::SetParent { .. } | SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. }
            | SceneOp::RevertPrefabComponent { .. } | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } => result.transforms = true,
            _ => {}
        }
    }
    if !result.transforms && result.explicit.is_empty() { return result; }
    let mut query = world.query::<(Entity, &WheelJoint2D)>();
    result.before = query.iter(world).filter(|(entity, joint)| result.explicit.contains(entity) || result.transforms && joint.auto_configure_connected_anchor)
        .map(|(entity, &joint)| (entity, (joint, frames(world, entity, joint)))).collect();
    result
}

pub(super) fn captures(world: &World, snapshot: Snapshot) -> Vec<SceneOp> {
    let mut owners: Vec<_> = snapshot.before.keys().chain(snapshot.explicit.iter()).copied().collect();
    owners.sort_unstable_by_key(|entity| entity.to_bits());
    owners.dedup();
    owners.into_iter().filter_map(|owner| {
        let joint = *world.get::<WheelJoint2D>(owner)?;
        if !joint.auto_configure_connected_anchor { return None; }
        let old = snapshot.before.get(&owner);
        let requested = snapshot.explicit.contains(&owner) && old.is_none_or(|(old, _)| {
            !old.auto_configure_connected_anchor || old.connected_body != joint.connected_body || old.local_anchor_a != joint.local_anchor_a
        });
        let current = frames(world, owner, joint)?;
        let moved = snapshot.transforms && old.is_some_and(|(old, poses)| old.connected_body == joint.connected_body && *poses != Some(current));
        if !requested && !moved { return None; }
        connection(world, owner, joint.connected_body).ok()?;
        let body = world.get::<RigidBody2D>(owner)?;
        if !body.enabled || body.kind != BodyKind::Dynamic || !active(world, owner)
            || world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.body_is_frozen(owner)) { return None; }
        let local_anchor_b = capture_wheel_joint_anchor_2d(current.0, current.1, joint.local_anchor_a)?;
        (local_anchor_b != joint.local_anchor_b).then(|| SceneOp::SetCanvasComponent { entity_bits: owner.to_bits(),
            component: Box::new(CanvasComponentEdit::WheelJoint2D(Some(WheelJoint2D { local_anchor_b, ..joint }))) })
    }).collect()
}
