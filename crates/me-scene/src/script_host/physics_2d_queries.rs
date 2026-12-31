//! 2D physics spatial queries and one-way support checks exposed to script sessions.

use me_ecs::{Entity, World};
use me_physics::{CapsuleAxis2D, Collider2D, ColliderSlot, ContactQuery2D, OneWayPlatform2D, PhysicsCapsuleCastHit2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, QueryFilter2D, TilemapCollider2D};
use me_script::{ScriptBoxCastHit2D, ScriptBoxCastQuery2D, ScriptCapsuleAxis2D, ScriptCapsuleCastHit2D, ScriptCapsuleCastQuery2D, ScriptCapsuleOverlapHit2D, ScriptCapsuleOverlapQuery2D, ScriptColliderDistance2D, ScriptColliderDistanceRef2D, ScriptColliderSlot2D, ScriptContactPoint2D, ScriptContactQuery2D, ScriptOneWaySupport2D, ScriptOverlapPointQuery2D};

pub(super) fn raycast(world: &World, query: me_script::ScriptRayQuery2D) -> Option<me_script::ScriptRayHit2D> {
    let me_script::ScriptQueryFilter2D { layer_mask, include_sensors, include_solids, exclude_entity } = query.filter;
    let filter = QueryFilter2D { layer_mask, include_sensors, include_solids, exclude_entity };
    let hit = world.get_resource::<PhysicsWorld2D>()?.raycast_filtered(query.origin.into(), query.direction.into(), query.max_distance, query.solid, filter, |entity| world.get_entity(entity).is_ok())?;
    Some(me_script::ScriptRayHit2D { entity: hit.entity, toi: hit.toi, point: hit.point.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

pub(super) fn box_cast(world: &World, query: ScriptBoxCastQuery2D) -> Option<ScriptBoxCastHit2D> {
    let filter = QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
        include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let hit = world.get_resource::<PhysicsWorld2D>()?.box_cast(query.origin.into(), query.size.into(), query.angle_degrees,
        query.direction.into(), query.max_distance, filter)?;
    Some(ScriptBoxCastHit2D { entity: hit.entity, distance: hit.distance, center: hit.center.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

pub(super) fn contacts(world: &World, entity: Entity, query: ScriptContactQuery2D) -> Vec<ScriptContactPoint2D> {
    let Some(physics) = world.get_resource::<PhysicsWorld2D>() else { return Vec::new(); };
    let self_slot = query.self_slot.map(|slot| match slot {
        ScriptColliderSlot2D::Single => ColliderSlot::Single,
        ScriptColliderSlot2D::Chunk(chunk) => ColliderSlot::Chunk(chunk),
    });
    let script_slot = |slot| match slot {
        ColliderSlot::Single => ScriptColliderSlot2D::Single,
        ColliderSlot::Chunk(chunk) => ScriptColliderSlot2D::Chunk(chunk),
    };
    physics.get_contacts(world, entity, ContactQuery2D { self_slot, other_entity: query.other_entity, layer_mask: query.layer_mask })
        .into_iter().map(|hit| ScriptContactPoint2D { self_entity: hit.self_entity, self_slot: script_slot(hit.self_slot),
            other_entity: hit.other_entity, other_slot: script_slot(hit.other_slot), point: hit.point.to_array(),
            normal: hit.normal.to_array(), separation: hit.separation }).collect()
}

pub(super) fn overlap_capsule(world: &World, query: ScriptCapsuleOverlapQuery2D) -> Vec<ScriptCapsuleOverlapHit2D> {
    let Some(physics) = world.get_resource::<PhysicsWorld2D>() else { return Vec::new(); };
    let axis = capsule_axis(query.axis);
    let filter = QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
        include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    physics.overlap_capsule(query.center.into(), query.size.into(), axis, query.angle_degrees, filter).into_iter().map(|hit| {
        let slot = match hit.slot {
            ColliderSlot::Single => ScriptColliderSlot2D::Single,
            ColliderSlot::Chunk(chunk) => ScriptColliderSlot2D::Chunk(chunk),
        };
        ScriptCapsuleOverlapHit2D { entity: hit.entity, slot, is_sensor: hit.is_sensor }
    }).collect()
}

pub(super) fn capsule_cast(world: &World, query: ScriptCapsuleCastQuery2D) -> Option<ScriptCapsuleCastHit2D> {
    let axis = capsule_axis(query.axis);
    let query = query.sweep;
    let filter = QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
        include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let hit: PhysicsCapsuleCastHit2D = world.get_resource::<PhysicsWorld2D>()?.capsule_cast(query.origin.into(), query.size.into(), axis, query.angle_degrees,
        query.direction.into(), query.max_distance, filter)?;
    Some(ScriptCapsuleCastHit2D { entity: hit.entity, distance: hit.distance, center: hit.center.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

pub(super) fn collider_distance_ref(world: &World, entity: Entity) -> Option<ScriptColliderDistanceRef2D> {
    let reference = world.get_resource::<PhysicsWorld2D>()?.collider_distance_ref(entity)?;
    Some(ScriptColliderDistanceRef2D::new(reference))
}

pub(super) fn collider_distance(world: &World, a: &ScriptColliderDistanceRef2D, b: &ScriptColliderDistanceRef2D) -> ScriptColliderDistance2D {
    let (Some(physics), Some(&a), Some(&b)) = (world.get_resource::<PhysicsWorld2D>(), a.downcast_ref(), b.downcast_ref()) else { return Default::default(); };
    let result = physics.collider_distance(a, b);
    ScriptColliderDistance2D { is_valid: result.is_valid, is_overlapped: result.is_overlapped, point_a: result.point_a.to_array(),
        point_b: result.point_b.to_array(), normal: result.normal.to_array(), distance: result.distance }
}

pub(super) fn overlap_point(world: &World, query: ScriptOverlapPointQuery2D) -> Vec<Entity> {
    let filter = QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
        include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let Some(physics) = world.get_resource::<PhysicsWorld2D>() else { return Vec::new(); };
    let mut hits = physics.intersect_point(query.point.into(), filter);
    hits.retain(|&entity| world.get_entity(entity).is_ok());
    hits
}

pub(super) fn one_way_support(world: &World, entity: Entity) -> ScriptOneWaySupport2D {
    let collider = world.get::<Collider2D>(entity);
    let tilemap = world.get::<TilemapCollider2D>(entity);
    if (collider.is_none() && tilemap.is_none()) || !world.contains_resource::<PhysicsWorld2D>() || !PhysicsWorld2D::can_allow_one_way_pass_through(world, entity, None, 0.0) {
        return ScriptOneWaySupport2D::Unsupported;
    }
    if world.get::<OneWayPlatform2D>(entity).is_some_and(|platform| platform.enabled) && !collider.is_some_and(|value| value.is_sensor) && !tilemap.is_some_and(|value| value.is_sensor) {
        ScriptOneWaySupport2D::Platform
    } else {
        ScriptOneWaySupport2D::Actor
    }
}

pub(super) fn events(world: &World, cursor: &mut me_script::ScriptPhysicsEventCursor2D) -> Vec<me_script::ScriptPhysicsEvent2D> {
    use me_physics::PhysicsEvent2D;
    use me_script::ScriptPhysicsEvent2D;
    let Some(events) = world.get_resource::<PhysicsEvents2D>() else { return Vec::new(); };
    let unread = events.ordered_since(cursor.collisions, cursor.triggers);
    cursor.collisions = events.collisions.len();
    cursor.triggers = events.triggers.len();
    unread.map(|event| match event {
        PhysicsEvent2D::Trigger(event) => ScriptPhysicsEvent2D::Trigger {
            entered: event.kind == PhysicsEventKind::Enter, sensor: event.sensor, other: event.other,
        },
        PhysicsEvent2D::Collision(event) => ScriptPhysicsEvent2D::Collision {
            entered: event.kind == PhysicsEventKind::Enter, entity_a: event.entity_a, entity_b: event.entity_b,
            point: event.point.to_array(), normal_a_to_b: event.normal_a_to_b.to_array(),
        },
    }).collect()
}

fn capsule_axis(axis: ScriptCapsuleAxis2D) -> CapsuleAxis2D {
    match axis {
        ScriptCapsuleAxis2D::Horizontal => CapsuleAxis2D::Horizontal,
        ScriptCapsuleAxis2D::Vertical => CapsuleAxis2D::Vertical,
    }
}
