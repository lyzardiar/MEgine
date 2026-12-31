use super::{InverseOp, SceneOp, TransactionBatch, TxError, tilemap_transaction::entity_from_bits};
use crate::record_keys::{assign_document_ids_reserving, record_id};
use bevy_ecs::prelude::*;
use me_base::{Affine3A, Vec3};
use me_ecs::{LocalTransform, ParentEntity};
use me_render::{LodGroup, LodMemberRef, MeshRenderer};
use std::collections::HashSet;

impl TransactionBatch {
    pub fn remove_lod_group(owner: Entity) -> Self {
        Self { label: "Remove LOD Group".into(), ops: vec![SceneOp::RemoveLodGroup { entity_bits: owner.to_bits() }] }
    }

    pub fn set_lod_group(owner: Entity, group: LodGroup) -> Self {
        Self { label: "Edit LOD Group".into(), ops: vec![SceneOp::SetLodGroup { entity_bits: owner.to_bits(), group }] }
    }
}

pub fn valid_lod_thresholds(group: &LodGroup) -> bool {
    (1..=8).contains(&group.levels.len()) && group.levels.iter().all(|level| {
        let threshold = level.min_screen_height;
        threshold.is_finite() && threshold > 0.0 && threshold <= 1.0
    }) && group.levels.windows(2).all(|levels| levels[0].min_screen_height > levels[1].min_screen_height)
}

fn member_transform(world: &World, owner: Entity, member: Entity) -> Result<Affine3A, &'static str> {
    if member == owner { return Err("Requires a strict descendant"); }
    if world.get::<MeshRenderer>(member).is_none() { return Err("Missing Mesh Renderer"); }
    let mut relative = Affine3A::IDENTITY;
    let mut visited = HashSet::new();
    let mut current = member;
    while visited.insert(current) {
        if world.get::<LodGroup>(current).is_some() { return Err("Belongs to a nearer LOD Group"); }
        let Some(local) = world.get::<LocalTransform>(current) else { return Err("Missing local transform"); };
        relative = local.to_affine() * relative;
        let Some(parent) = world.get::<ParentEntity>(current) else { break; };
        current = parent.0;
        if current == owner { return Ok(relative); }
    }
    Err("Requires a strict descendant")
}

pub fn lod_member_binding(world: &World, owner: Entity, member: Entity) -> Result<LodMemberRef, &'static str> {
    member_transform(world, owner, member)?;
    Ok(LodMemberRef::Resolved { entity: member, stable_id: record_id(world, member) })
}

pub fn lod_member_issue(world: &World, owner: Entity, member: LodMemberRef) -> Option<&'static str> {
    let LodMemberRef::Resolved { entity, stable_id } = member else { return Some("Missing"); };
    if world.get_entity(entity).is_err() || record_id(world, entity) != stable_id { return Some("Missing"); }
    member_transform(world, owner, entity).err()
}

pub fn recalculate_lod_bounds(world: &World, owner: Entity, group: &LodGroup, mesh_bounds: impl Fn(u32) -> Option<([f32; 3], [f32; 3])>) -> Option<([f32; 3], f32)> {
    let mut min = me_base::Vec3::splat(f32::INFINITY);
    let mut max = me_base::Vec3::splat(f32::NEG_INFINITY);
    for &member in group.levels.iter().flat_map(|level| &level.members) {
        let LodMemberRef::Resolved { entity, stable_id } = member else { continue; };
        if record_id(world, entity) != stable_id { continue; }
        let Ok(transform) = member_transform(world, owner, entity) else { continue; };
        let Some((lo, hi)) = world.get::<MeshRenderer>(entity).and_then(|mesh| mesh_bounds(mesh.mesh_id)) else { continue; };
        if lo.into_iter().zip(hi).any(|(lo, hi)| !lo.is_finite() || !hi.is_finite() || lo > hi) { continue; }
        let corners = std::array::from_fn::<_, 8, _>(|corner| {
            let xyz = std::array::from_fn(|axis| if corner & (1 << axis) == 0 { lo[axis] } else { hi[axis] });
            transform.transform_point3(Vec3::from_array(xyz))
        });
        if corners.iter().any(|corner| !corner.is_finite()) { continue; }
        for corner in corners { min = min.min(corner); max = max.max(corner); }
    }
    if !min.is_finite() || !max.is_finite() { return None; }
    let center = ((min.as_dvec3() + max.as_dvec3()) * 0.5).as_vec3();
    let diameter = (max.as_dvec3() - min.as_dvec3()).length() as f32;
    (diameter.is_finite() && diameter > 0.0).then(|| (center.to_array(), diameter))
}

pub(super) fn validate<'a>(world: &'a World, bits: u64, next: &LodGroup) -> Result<(Entity, Option<&'a LodGroup>), TxError> {
    let owner = entity_from_bits(bits)?;
    if world.get::<LocalTransform>(owner).is_none() { return Err(TxError::UnknownEntity(bits)); }
    let before = world.get::<LodGroup>(owner);
    if before == Some(next) { return Ok((owner, before)); }
    if !valid_lod_thresholds(next) { return Err(TxError::InvalidLodGroup("Thresholds must be finite, strictly decreasing, and in (0, 100%].")); }
    if next.levels.iter().any(|level| !level.fade_transition_width.is_finite() || !(0.0..=1.0).contains(&level.fade_transition_width)) {
        return Err(TxError::InvalidLodGroup("Fade transition width must be finite and in [0, 100%]."));
    }
    if (!next.local_center.iter().all(|value| value.is_finite()) || !next.local_diameter.is_finite() || next.local_diameter <= 0.0)
        && before.is_none_or(|before| before.local_center != next.local_center || before.local_diameter != next.local_diameter)
    { return Err(TxError::InvalidLodGroup("Reference sphere requires a finite center and positive finite diameter.")); }
    let mut retained: Vec<_> = before.into_iter().flat_map(|group| &group.levels).flat_map(|level| level.members.iter().copied()).collect();
    for &member in next.levels.iter().flat_map(|level| &level.members) {
        if let Some(index) = retained.iter().position(|before| *before == member) { retained.swap_remove(index); continue; }
        if let Some(reason) = lod_member_issue(world, owner, member) { return Err(TxError::InvalidLodGroup(reason)); }
        if next.levels.iter().flat_map(|level| &level.members).filter(|other| other.stable_id() == member.stable_id()).count() > 1 {
            return Err(TxError::InvalidLodGroup("Member already belongs to this LOD Group."));
        }
    }
    Ok((owner, before))
}

pub(super) fn apply(world: &mut World, bits: u64, next: &LodGroup) -> Result<InverseOp, TxError> {
    let (owner, before) = validate(world, bits, next)?;
    if before == Some(next) { return Ok(InverseOp::Noop); }
    let previous = before.cloned();
    restore(world, owner, Some(next.clone()));
    Ok(InverseOp::RestoreLodGroup(owner, previous))
}

pub(super) fn removal_target(world: &World, bits: u64) -> Result<(Entity, Option<&LodGroup>), TxError> {
    let owner = entity_from_bits(bits)?;
    if world.get::<LocalTransform>(owner).is_none() { return Err(TxError::UnknownEntity(bits)); }
    Ok((owner, world.get::<LodGroup>(owner)))
}

pub(super) fn remove(world: &mut World, bits: u64) -> Result<InverseOp, TxError> {
    let (owner, before) = removal_target(world, bits)?;
    let Some(group) = before.cloned() else { return Ok(InverseOp::Noop); };
    restore(world, owner, None);
    Ok(InverseOp::RestoreLodGroup(owner, Some(group)))
}

pub(super) fn restore(world: &mut World, owner: Entity, group: Option<LodGroup>) {
    if let Ok(mut entity) = world.get_entity_mut(owner) {
        if let Some(group) = group { entity.insert(group); } else { entity.remove::<LodGroup>(); }
    }
}

pub(super) fn prepare_ids(world: &mut World, ops: &mut [SceneOp], inverses: &mut [InverseOp]) {
    if !ops.iter().any(|op| matches!(op, SceneOp::SetLodGroup { .. } | SceneOp::RemoveLodGroup { .. })) { return; }
    // A removed/reset group no longer participates in the live world's missing-ID scan.
    // Reserve the old unresolved slots before allocating IDs for newly authored children.
    let mut reserved = Vec::new();
    for inverse in inverses.iter() {
        if let InverseOp::RestoreLodGroup(_, Some(group)) = inverse {
            for &member in group.levels.iter().flat_map(|level| &level.members) {
                match member {
                    LodMemberRef::Missing(id) => reserved.push(id),
                    LodMemberRef::Resolved { entity, stable_id }
                        if world.get::<LocalTransform>(entity).is_none() || record_id(world, entity) != stable_id => reserved.push(stable_id),
                    _ => {}
                }
            }
        }
    }
    let ids = assign_document_ids_reserving(world, reserved.into_iter());
    let reassign = |group: &mut LodGroup| {
        for member in group.levels.iter_mut().flat_map(|level| &mut level.members) {
            if let LodMemberRef::Resolved { entity, stable_id } = member {
                if let Some(&(old, new)) = ids.get(entity) && *stable_id == old { *stable_id = new; }
                else if *stable_id == entity.to_bits() { *stable_id = record_id(world, *entity); }
            }
        }
    };
    for op in ops { if let SceneOp::SetLodGroup { group, .. } = op { reassign(group); } }
    for inverse in inverses { if let InverseOp::RestoreLodGroup(_, Some(group)) = inverse { reassign(group); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TransactionLog;
    use me_base::Quat;

    #[test]
    fn lod_component_remove_reserves_missing_ids_and_rebinds_undo_after_child_respawn() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let owner = world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
        let child = world.spawn((LocalTransform::IDENTITY, ParentEntity(owner), MeshRenderer::default())).id();
        let member = lod_member_binding(&world, owner, child).unwrap();
        let missing = LodMemberRef::Missing(child.to_bits());
        world.get_mut::<LodGroup>(owner).unwrap().levels[0].members = vec![member, missing];

        log.apply(&mut world, TransactionBatch::remove_lod_group(owner)).unwrap();
        let id = record_id(&world, child);
        assert_ne!(id, child.to_bits());
        assert!(world.get::<LodGroup>(owner).is_none());
        assert_eq!(world.get::<ParentEntity>(child).unwrap().0, owner);
        log.apply(&mut world, TransactionBatch {
            label: "Delete child".into(),
            ops: vec![SceneOp::Despawn { entity_bits: child.to_bits() }],
        }).unwrap();
        log.undo(&mut world).unwrap();
        log.undo(&mut world).unwrap();
        let members = &world.get::<LodGroup>(owner).unwrap().levels[0].members;
        let LodMemberRef::Resolved { entity, stable_id } = members[0] else { panic!("lost member"); };
        assert_ne!(entity, child);
        assert_eq!(stable_id, id);
        assert_eq!(members[1], missing);
        assert_eq!(lod_member_issue(&world, owner, members[0]), None);
        log.redo(&mut world).unwrap();
        assert!(world.get::<LodGroup>(owner).is_none());
        assert!(world.get::<MeshRenderer>(entity).is_some());
    }

    #[test]
    fn rejects_duplicate_members_and_recalculates_rotated_local_corners_in_one_edit() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let owner = world.spawn((LocalTransform { translation: [20.0; 3], ..LocalTransform::IDENTITY }, LodGroup::default())).id();
        let local = LocalTransform { translation: [3.0, -1.0, 0.0], rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
            scale: [2.0, 1.0, 1.0], ..LocalTransform::IDENTITY };
        let member = world.spawn((local, ParentEntity(owner), MeshRenderer::default())).id();
        let mut group = world.get::<LodGroup>(owner).unwrap().clone();
        let binding = lod_member_binding(&world, owner, member).unwrap();
        group.levels[0].members.push(binding);
        group.levels[1].members.push(binding);
        assert!(log.apply(&mut world, TransactionBatch::set_lod_group(owner, group.clone())).is_err());
        group.levels[1].members.clear();
        log.apply(&mut world, TransactionBatch::set_lod_group(owner, group)).unwrap();
        let mut group = world.get::<LodGroup>(owner).unwrap().clone();
        assert!(recalculate_lod_bounds(&world, owner, &group, |_| None).is_none());
        let (center, diameter) = recalculate_lod_bounds(&world, owner, &group, |_| Some(([0.0; 3], [2.0, 1.0, 1.0]))).unwrap();
        assert!(Vec3::from_array(center).abs_diff_eq(Vec3::new(2.5, 1.0, 0.5), 1e-5));
        assert!((diameter - 18.0_f32.sqrt()).abs() < 1e-5);
        group.local_center = center;
        group.local_diameter = diameter;
        log.apply(&mut world, TransactionBatch::set_lod_group(owner, group.clone())).unwrap();
        assert_eq!(log.apply(&mut world, TransactionBatch::set_lod_group(owner, group)).unwrap().0, super::super::NOOP_TRANSACTION_ID);
        log.undo(&mut world).unwrap();
        let group = world.get::<LodGroup>(owner).unwrap();
        assert_eq!((group.local_center, group.local_diameter), ([0.0; 3], 1.0));
        assert_eq!(group.levels[0].members.len(), 1);
        log.undo(&mut world).unwrap();
        assert!(world.get::<LodGroup>(owner).unwrap().levels[0].members.is_empty());
    }
}
