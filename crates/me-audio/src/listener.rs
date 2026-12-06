use crate::ListenerTelemetry;
use me_base::Vec3;
use me_ecs::{Entity, Resource, WorldTransform, bevy_ecs};

pub struct ListenerCandidate<'a> {
    pub entity: Entity,
    pub transform: &'a WorldTransform,
    pub camera_active: Option<bool>,
    pub hierarchy_order: Option<u32>,
    pub record_id: Option<u64>,
}

/// Scene hosts publish a fresh resolution before the audio tick.
#[derive(Default, Resource)]
pub struct ListenerFrame(pub ListenerTelemetry);

pub fn listener_pose(world: &WorldTransform) -> (Vec3, Vec3) {
    let position = world.translation();
    let right = Vec3::new(world.matrix[0], world.matrix[1], world.matrix[2]);
    let length_squared = right.length_squared();
    let right = if length_squared.is_finite() && length_squared > 1e-4 { right.normalize() } else { Vec3::X };
    (if position.is_finite() { position } else { Vec3::ZERO }, right)
}

pub fn resolve_active_listener<'a>(candidates: impl IntoIterator<Item = ListenerCandidate<'a>>) -> ListenerTelemetry {
    let mut candidates: Vec<_> = candidates.into_iter().map(|candidate| {
        let bits = candidate.entity.to_bits();
        let key = (u8::from(candidate.camera_active == Some(false)), candidate.hierarchy_order.unwrap_or(u32::MAX), candidate.record_id.unwrap_or(bits), bits);
        (key, candidate)
    }).collect();
    candidates.sort_unstable_by_key(|(key, _)| *key);
    let Some(&((tier, _, record_id, _), ref winner)) = candidates.first() else { return ListenerTelemetry::default(); };
    let (position, right) = listener_pose(winner.transform);
    let mut conflicts = Vec::new();
    let mut conflict_record_ids = Vec::new();
    for &((candidate_tier, _, id, _), ref candidate) in candidates.iter().skip(1) {
        if candidate_tier != tier { break; }
        conflicts.push(candidate.entity);
        conflict_record_ids.push(id);
    }
    if !conflicts.is_empty() { conflict_record_ids.insert(0, record_id); }
    ListenerTelemetry { active: Some(winner.entity), position, right, conflicts, active_record_id: Some(record_id), tier: Some(tier), conflict_record_ids }
}
