use super::*;
use me_physics::{CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, RuntimeBodyBinding};

pub(super) fn row(world: &World, ids: &HashMap<Entity, u64>, label: &str, variant: &str, sample: &PhysicsStepSample2D,
    rays: &[PhysicsRayProbe2D], points: &[(Vec2, QueryFilter2D)], bodies: &[Entity], groups: &[Entity],
) -> Value {
    let id = |entity| ids.get(&entity).copied();
    let filter = |filter: QueryFilter2D| json!({"layer_mask": filter.layer_mask, "include_sensors": filter.include_sensors, "include_solids": filter.include_solids,
        "exclude_entity": filter.exclude_entity.and_then(id)});
    let ray_samples: Vec<_> = rays.iter().zip(&sample.rays).map(|(ray, hits)| json!({
        "origin": ray.origin.to_array(), "direction": ray.direction.to_array(), "max_toi": ray.max_toi, "solid": ray.solid, "filter": filter(ray.filter),
        "hits": hits.iter().map(|hit| json!({"stable_id": id(hit.entity), "toi": hit.toi, "point": hit.point.to_array(),
            "normal": hit.normal.to_array(), "is_sensor": hit.is_sensor})).collect::<Vec<_>>()
    })).collect();
    let point_samples: Vec<_> = points.iter().zip(&sample.points).map(|(&(point, options), hits)| json!({
        "point": point.to_array(), "filter": filter(options), "hits": hits.iter().copied().map(id).collect::<Vec<_>>()
    })).collect();
    let body_samples: Vec<_> = bodies.iter().zip(&sample.bodies).map(|(&entity, body)| body.map_or_else(
        || json!({"stable_id": id(entity), "registered": false}),
        |body| json!({"stable_id": id(entity), "registered": true, "position": body.position.to_array(), "angle": body.angle,
            "linear_velocity": body.linear_velocity.to_array(), "angular_velocity": body.angular_velocity, "mass": body.mass})
    )).collect();
    let contacts: Vec<_> = sample.contacts.iter().map(|contact| json!({
        "a": id(contact.entity_a), "b": id(contact.entity_b), "point": contact.point.to_array(),
        "normal_a_to_b": contact.normal_a_to_b.to_array(), "separation": contact.separation
    })).collect();
    let collisions: Vec<_> = sample.events.collisions.iter().map(|event| json!({
        "kind": format!("{:?}", event.kind), "a": id(event.entity_a), "b": id(event.entity_b),
        "point": event.point.to_array(), "normal_a_to_b": event.normal_a_to_b.to_array()
    })).collect();
    let triggers: Vec<_> = sample.events.triggers.iter().map(|event| json!({
        "kind": format!("{:?}", event.kind), "sensor": id(event.sensor), "other": id(event.other)
    })).collect();
    let (groups, members) = publication(world, world.resource::<PhysicsWorld2D>(), ids, groups);
    json!({"label": label, "variant": variant, "fixed_step": sample.fixed_step, "fixed_dt": sample.fixed_dt,
        "rays": ray_samples, "points": point_samples, "bodies": body_samples, "contacts": contacts,
        "events": {"collisions": collisions, "triggers": triggers}, "groups": groups, "members": members, "observations": {}})
}

pub(crate) fn publication(world: &World, physics: &PhysicsWorld2D, ids: &HashMap<Entity, u64>, groups: &[Entity]) -> (Vec<Value>, Vec<Value>) {
    let id = |entity| ids.get(&entity).copied();
    let groups: Vec<_> = groups.iter().map(|&group| {
        let snapshot = physics.composite_snapshot(group);
        json!({"stable_id": id(group), "publication": physics.composite_publication(), "generation": snapshot.map(|state| state.generation),
            "area": snapshot.map(|state| state.area), "issue": physics.composite_group_issue(group).map(issue),
            "rings": snapshot.into_iter().flat_map(|state| &state.rings).map(|ring| json!({
                "island": ring.island, "is_hole": ring.is_hole, "vertices": ring.vertices
            })).collect::<Vec<_>>(),
            "handles": snapshot.into_iter().flat_map(|state| state.handles.iter().copied()).map(|handle| {
                let (index, generation) = handle.into_raw_parts();
                json!({"index": index, "generation": generation, "owner_stable_id": physics.collider_entity(handle).and_then(id)})
            }).collect::<Vec<_>>()})
    }).collect();
    let mut members: Vec<_> = physics.composite_members().collect();
    members.sort_by_key(|&(entity, _)| id(entity));
    let members: Vec<_> = members.into_iter().map(|(entity, status)| {
        let binding = world.get::<CompositeMember2D>(entity).map(|member| match member.group {
            RuntimeBodyBinding::Unassigned => json!({"kind": "Unassigned"}),
            RuntimeBodyBinding::Entity { stable_id, .. } => json!({"kind": "Entity", "stable_id": stable_id}),
            RuntimeBodyBinding::Missing(stable_id) => json!({"kind": "Missing", "stable_id": stable_id}),
        });
        let (state, group, reason) = match status {
            CompositeMemberStatus2D::Consumed { group } => ("Consumed", id(group), None),
            CompositeMemberStatus2D::Fallback { group, issue: reason } => ("Fallback", group.and_then(id), Some(issue(reason))),
        };
        json!({"stable_id": id(entity), "binding": binding, "status": state, "group_stable_id": group, "issue": reason,
            "independent_registered": physics.independent_collider_2d(entity).is_some()})
    }).collect();
    (groups, members)
}

fn issue(issue: CompositeIssue2D) -> Value {
    match issue {
        CompositeIssue2D::MissingGroup(id) => json!({"kind": "MissingGroup", "stable_id": id}),
        CompositeIssue2D::BuildFailed(error) => json!({"kind": "BuildFailed", "code": error.code(), "detail": error.to_string()}),
        issue => json!({"kind": format!("{issue:?}")}),
    }
}
