use me_base::Vec3;
use me_ecs::{Entity, World};
use me_physics::{Collider3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, QueryFilter3D};
use me_script::{ScriptPhysicsEvent3D as Event, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D as Kind, ScriptRayHit3D, ScriptRayQuery3D};
use std::collections::HashMap;

pub(super) fn raycast(world: &World, query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> {
    let physics = world.get_resource::<PhysicsWorld3D>()?;
    let filter = QueryFilter3D { layer_mask: query.layer_mask, include_sensors: query.include_sensors, include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let hit = physics.raycast_filtered(Vec3::from_array(query.origin), Vec3::from_array(query.direction), query.max_distance, query.solid, filter)?;
    let entity: Option<Entity> = hit.entity.into();
    Some(ScriptRayHit3D { entity: entity?, toi: hit.toi, point: hit.point.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

pub(super) fn mask(world: &World, entity: Entity) -> Option<u32> { world.get::<Collider3D>(entity).map(|collider| collider.collision_mask) }

pub(super) fn set_mask(world: &mut World, entity: Entity, mask: u32) {
    if let Some(mut collider) = world.get_mut::<Collider3D>(entity).filter(|collider| collider.collision_mask != mask) {
        collider.collision_mask = mask;
    }
}

pub(super) fn events(world: &World, cursor: &mut ScriptPhysicsEventCursor3D) -> Vec<Event> {
    let Some(source) = world.get_resource::<PhysicsEvents3D>() else { return Vec::new(); };
    let collisions = unread(&source.collisions, &mut cursor.collisions);
    let triggers = unread(&source.triggers, &mut cursor.triggers);
    let mut result = Vec::with_capacity(collisions.len() + triggers.len());
    if result.capacity() == 0 { return result; }

    // Preserve each queue's order except where a trigger becomes solid in the same step.
    // A matching TriggerExit must precede the replacement CollisionEnter.
    let mut trigger_exits: HashMap<_, _> = triggers.iter().enumerate().filter(|(_, event)| event.kind == PhysicsEventKind::Exit)
        .map(|(index, event)| (pair(event.sensor, event.other), index)).collect();
    let mut emitted = vec![false; triggers.len()];
    for event in collisions {
        if event.kind == PhysicsEventKind::Enter && let Some(index) = trigger_exits.remove(&pair(event.entity_a, event.entity_b)) {
            let previous = &triggers[index];
            result.push(Event::Trigger { kind: Kind::Exit, sensor: previous.sensor, other: previous.other });
            emitted[index] = true;
        }
        result.push(Event::Collision { kind: kind(event.kind), entity_a: event.entity_a, entity_b: event.entity_b, point: event.point.to_array(), normal_a_to_b: event.normal_a_to_b.to_array() });
    }
    result.extend(triggers.iter().zip(emitted).filter(|(_, emitted)| !emitted)
        .map(|(event, _)| Event::Trigger { kind: kind(event.kind), sensor: event.sensor, other: event.other }));
    result
}

fn unread<'a, T>(events: &'a [T], cursor: &mut usize) -> &'a [T] {
    let start = (*cursor).min(events.len());
    *cursor = events.len();
    &events[start..]
}

fn kind(kind: PhysicsEventKind) -> Kind {
    match kind { PhysicsEventKind::Enter => Kind::Enter, PhysicsEventKind::Exit => Kind::Exit }
}

fn pair(a: Entity, b: Entity) -> (u64, u64) {
    let (a, b) = (a.to_bits(), b.to_bits());
    (a.min(b), a.max(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_physics::{CollisionEvent3D, TriggerEvent3D};

    #[test]
    fn script_events_3d_consume_only_new_entries_and_keep_reclassification_order() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let trigger = |kind| TriggerEvent3D { kind, sensor: b, other: a };
        let collision = |kind| CollisionEvent3D { kind, entity_a: a, entity_b: b, point: Vec3::ZERO, normal_a_to_b: Vec3::ZERO };
        world.insert_resource(PhysicsEvents3D { collisions: Vec::new(), triggers: vec![trigger(PhysicsEventKind::Enter)], ..Default::default() });
        let mut cursor = ScriptPhysicsEventCursor3D::default();
        assert_eq!(events(&world, &mut cursor), vec![Event::Trigger { kind: Kind::Enter, sensor: b, other: a }]);
        assert!(events(&world, &mut cursor).is_empty());

        let mut source = world.resource_mut::<PhysicsEvents3D>();
        source.triggers.push(trigger(PhysicsEventKind::Exit));
        source.collisions.push(collision(PhysicsEventKind::Enter));
        assert_eq!(events(&world, &mut cursor), vec![
            Event::Trigger { kind: Kind::Exit, sensor: b, other: a },
            Event::Collision { kind: Kind::Enter, entity_a: a, entity_b: b, point: [0.0; 3], normal_a_to_b: [0.0; 3] },
        ]);
        let mut source = world.resource_mut::<PhysicsEvents3D>();
        source.triggers.push(trigger(PhysicsEventKind::Enter));
        source.collisions.push(collision(PhysicsEventKind::Exit));
        assert_eq!(events(&world, &mut cursor), vec![
            Event::Collision { kind: Kind::Exit, entity_a: a, entity_b: b, point: [0.0; 3], normal_a_to_b: [0.0; 3] },
            Event::Trigger { kind: Kind::Enter, sensor: b, other: a },
        ]);
        assert!(events(&world, &mut cursor).is_empty());
    }
}
