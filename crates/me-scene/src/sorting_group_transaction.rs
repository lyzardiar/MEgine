use super::{SceneOp, PatchEffects, entity_from_bits, InverseOp, TxError, rebind_entity, tilemap_transaction::{self, TileNode}};
type SceneNodes = (Or<(With<LocalTransform>, With<Tilemap>)>, Without<crate::TransientSceneEntity>);
use bevy_ecs::prelude::*;
use me_base::{Affine3A, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, WorldTransform, sibling_sort_key};
use me_ecs::tilemap::Tilemap;
use me_render::SortingGroup;
use std::collections::{HashMap, HashSet};

pub(super) fn changes_hierarchy(ops: &[SceneOp]) -> bool {
    ops.iter().any(|op| matches!(op, SceneOp::AddSortingGroup { .. } | SceneOp::RemoveSortingGroup { .. }
        | SceneOp::ReparentEntity { .. } | SceneOp::WrapWithSpawnedParent { .. } | SceneOp::ReorderSibling { .. }
        | SceneOp::ReparentToSpawned { .. } | SceneOp::ReorderSpawned { .. }))
}

pub(super) fn apply(world: &mut World, op: &SceneOp, spawned: &[Entity], effects: &mut PatchEffects) -> Result<InverseOp, TxError> {
    match op {
        SceneOp::AddSortingGroup { entity_bits, group } => apply_group(world, *entity_bits, Some(group), true),
        SceneOp::UpdateSortingGroup { entity_bits, group } => apply_group(world, *entity_bits, Some(group), false),
        SceneOp::RemoveSortingGroup { entity_bits } => apply_group(world, *entity_bits, None, false),
        SceneOp::ReparentEntity { entity_bits, new_sibling_index, new_local, .. }
        | SceneOp::ReparentToSpawned { entity_bits, new_sibling_index, new_local, .. } => {
            let parent = match op {
                SceneOp::ReparentToSpawned { parent_index, .. } => Some(super::CanvasEntityTarget::Spawned(*parent_index).resolve(world, spawned)?.to_bits()),
                SceneOp::ReparentEntity { new_parent_bits, .. } => *new_parent_bits,
                _ => unreachable!(),
            };
            let inverse = apply_placement(world, *entity_bits, *new_sibling_index, Some((parent, *new_local)), None)?;
            if !matches!(inverse, InverseOp::Noop) { effects.track_particle_hierarchy(world, entity_from_bits(*entity_bits)?); }
            Ok(inverse)
        }
        SceneOp::ReorderSibling { entity_bits, new_sibling_index } => apply_placement(world, *entity_bits, *new_sibling_index, None, None),
        SceneOp::ReorderSpawned { index, new_sibling_index } => {
            let entity = super::CanvasEntityTarget::Spawned(*index).resolve(world, spawned)?;
            if world.get::<crate::PrefabInstanceNode>(entity).is_some_and(|node| node.instance_root != entity) { return Err(TxError::PrefabTopologyLocked(entity.to_bits())); }
            apply_placement(world, entity.to_bits(), *new_sibling_index, None, None)
        }
        SceneOp::SetParent { entity_bits, parent_bits } => {
            let entity = live_entity(world, *entity_bits)?;
            let parent = parent_bits.map(|bits| live_entity(world, bits)).transpose()?;
            validate_reparent(world, entity, parent)?;
            let previous = world.get::<ParentEntity>(entity).map(|link| link.0);
            set_parent(&mut world.entity_mut(entity), parent);
            if previous != parent { effects.track_particle_hierarchy(world, entity); }
            Ok(InverseOp::RestoreParent(entity, previous))
        }
        _ => unreachable!("sorting group or hierarchy operation"),
    }
}

pub(super) fn wrap(world: &mut World, bits: u64, wrapper: Entity, local: LocalTransform, effects: &mut PatchEffects) -> Result<InverseOp, TxError> {
    let entity = live_entity(world, bits)?;
    if parent_of(world, wrapper) != parent_of(world, entity) || world.get::<LocalTransform>(wrapper).is_none() {
        return Err(TxError::InvalidParent(bits));
    }
    let inverse = apply_placement(world, bits, 0, Some((Some(wrapper.to_bits()), local)), Some(wrapper))?;
    effects.track_particle_hierarchy(world, entity);
    Ok(inverse)
}

fn live_entity(world: &World, bits: u64) -> Result<Entity, TxError> {
    Entity::try_from_bits(bits).filter(|&entity| world.get_entity(entity).is_ok()).ok_or(TxError::UnknownEntity(bits))
}

fn parent_of(world: &World, entity: Entity) -> Option<Entity> {
    world.get::<ParentEntity>(entity).map(|parent| parent.0)
}

/// Reject missing endpoints, self-parenting and cyclic parent chains before a drop.
pub fn validate_reparent(world: &World, entity: Entity, new_parent: Option<Entity>) -> Result<(), TxError> {
    live_entity(world, entity.to_bits())?;
    if let Some(parent) = new_parent { live_entity(world, parent.to_bits())?; }
    validate_parent_chain(entity, new_parent, |node| parent_of(world, node))
}

fn validate_parent_chain(entity: Entity, mut parent: Option<Entity>, get_parent: impl Fn(Entity) -> Option<Entity>) -> Result<(), TxError> {
    let mut seen = HashSet::new();
    while let Some(node) = parent {
        if node == entity || !seen.insert(node) { return Err(TxError::InvalidParent(entity.to_bits())); }
        parent = get_parent(node);
    }
    Ok(())
}

/// Compute the local TRS to supply to ReparentEntity from the latest authored transforms.
pub fn reparent_local_preserving_world(world: &World, entity: Entity, new_parent: Option<Entity>) -> Result<LocalTransform, TxError> {
    validate_reparent(world, entity, new_parent)?;
    let old_local = world.get::<LocalTransform>(entity).copied().unwrap_or_default();
    if parent_of(world, entity) == new_parent { return Ok(old_local); }
    let origin = if world.get::<LocalTransform>(entity).is_none() && world.get::<Tilemap>(entity).is_some() { parent_of(world, entity) } else { Some(entity) };
    let (world_pose, world_rotation) = authored_pose(world, origin)?;
    let (parent_pose, parent_rotation) = authored_pose(world, new_parent)?;
    let parent_scale = pose_scale(parent_pose, parent_rotation);
    let inverse_rotation = parent_rotation.inverse();
    let rotation = (inverse_rotation * world_rotation).normalize();
    if parent_scale.abs().min_element() >= 1e-6 && parent_pose.matrix3.determinant() != 0.0 {
        let local_pose = parent_pose.inverse() * world_pose;
        // Project the relative basis onto the local rotation when inherited shear cannot fit in TRS.
        return Ok(LocalTransform::from_trs(local_pose.translation.into(), rotation, pose_scale(local_pose, rotation)));
    }
    let world_scale = pose_scale(world_pose, world_rotation);
    let parent_space_delta = inverse_rotation * Vec3::from(world_pose.translation - parent_pose.translation);
    let mut translation = Vec3::ZERO;
    let mut scale = old_local.scale_vec();
    for axis in 0..3 {
        if parent_scale[axis].abs() >= 1e-6 {
            translation[axis] = parent_space_delta[axis] / parent_scale[axis];
            scale[axis] = world_scale[axis] / parent_scale[axis];
        }
    }
    Ok(LocalTransform::from_trs(translation, rotation, scale))
}

fn authored_pose(world: &World, mut current: Option<Entity>) -> Result<(Affine3A, Quat), TxError> {
    let origin = current;
    let mut seen = HashSet::new();
    let mut pose = Affine3A::IDENTITY;
    let mut rotation = Quat::IDENTITY;
    while let Some(entity) = current {
        if !seen.insert(entity) { return Err(TxError::InvalidParent(origin.unwrap_or(entity).to_bits())); }
        let Some(local) = world.get::<LocalTransform>(entity) else { break; };
        pose = local.to_affine() * pose;
        rotation = (local.rotation_quat() * rotation).normalize();
        current = parent_of(world, entity);
    }
    Ok((pose, rotation))
}

fn pose_scale(pose: Affine3A, rotation: Quat) -> Vec3 {
    Vec3::new(
        Vec3::from(pose.matrix3.x_axis).dot(rotation * Vec3::X),
        Vec3::from(pose.matrix3.y_axis).dot(rotation * Vec3::Y),
        Vec3::from(pose.matrix3.z_axis).dot(rotation * Vec3::Z),
    )
}

fn validate_group_edit(entity_bits: u64, group: Option<&SortingGroup>, adding: bool, present: bool) -> Result<(), TxError> {
    if adding && present { return Err(TxError::DuplicateSortingGroup { entity_bits }); }
    if !adding && !present { return Err(TxError::MissingSortingGroup { entity_bits }); }
    if group.is_some_and(|group| group.sorting_layer.trim().is_empty() || group.sorting_layer.len() > 64) {
        return Err(TxError::InvalidSortingGroupLayer { entity_bits });
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct SortingGroupDryRun {
    scene_nodes: HashSet<Entity>,
    groups: HashMap<Entity, bool>,
    parents: HashMap<Entity, Option<Entity>>,
    locals: HashMap<Entity, LocalTransform>,
    despawned: HashSet<Entity>,
}

impl SortingGroupDryRun {
    fn live(&self, world: &World, bits: u64) -> Result<Entity, TxError> {
        let entity = live_entity(world, bits)?;
        if self.despawned.contains(&entity) { return Err(TxError::UnknownEntity(bits)); }
        Ok(entity)
    }

    pub(super) fn despawn(&mut self, entity: Entity) { self.despawned.insert(entity); }

    pub(super) fn set_local(&mut self, bits: u64, local: LocalTransform) {
        if let Some(entity) = Entity::try_from_bits(bits) { self.locals.insert(entity, local); }
    }

    pub(super) fn group(&mut self, world: &World, bits: u64, group: Option<&SortingGroup>, adding: bool) -> Result<(), TxError> {
        let entity = self.live(world, bits)?;
        let present = self.groups.entry(entity).or_insert_with(|| world.get::<SortingGroup>(entity).is_some());
        validate_group_edit(bits, group, adding, *present)?;
        *present = group.is_some();
        if adding { self.scene_nodes.insert(entity); }
        Ok(())
    }

    pub(super) fn parent(&mut self, world: &World, bits: u64, parent: Option<u64>, local: Option<LocalTransform>) -> Result<(), TxError> {
        let entity = self.live(world, bits)?;
        let parent = parent.map(|bits| self.live(world, bits)).transpose()?;
        validate_parent_chain(entity, parent, |node| {
            if self.despawned.contains(&node) { return None; }
            self.parents.get(&node).copied().unwrap_or_else(|| parent_of(world, node))
        })?;
        if let Some(local) = local {
            self.reorder(world, bits)?;
            tilemap_transaction::validate_placement(entity, parent, local, |id| {
                if self.despawned.contains(&id) { return None; }
                let mut node = TileNode::get(world, id)?;
                if let Some(parent) = self.parents.get(&id) { node.parent = *parent; }
                if let Some(local) = self.locals.get(&id) { node.local = Some(*local); }
                Some(node)
            })?;
            self.locals.insert(entity, local);
        }
        self.parents.insert(entity, parent);
        Ok(())
    }

    pub(super) fn reorder(&self, world: &World, bits: u64) -> Result<(), TxError> {
        let entity = self.live(world, bits)?;
        if !self.scene_nodes.contains(&entity) && !self.locals.contains_key(&entity) && world.get::<LocalTransform>(entity).is_none() && world.get::<Tilemap>(entity).is_none() {
            return Err(TxError::UnknownEntity(bits));
        }
        Ok(())
    }
}

fn apply_group(world: &mut World, bits: u64, group: Option<&SortingGroup>, adding: bool) -> Result<InverseOp, TxError> {
    let entity = live_entity(world, bits)?;
    let before = world.get::<SortingGroup>(entity).cloned();
    validate_group_edit(bits, group, adding, before.is_some())?;
    if before.as_ref() == group { return Ok(InverseOp::Noop); }
    let added_local = adding && world.get::<LocalTransform>(entity).is_none();
    let old_world = world.get::<WorldTransform>(entity).copied();
    restore_group(world, entity, group.cloned());
    if added_local || adding && old_world.is_none() {
        return Ok(InverseOp::RemoveSortingGroupWithTransforms(entity, added_local, old_world));
    }
    Ok(InverseOp::RestoreSortingGroup(entity, before))
}

pub(super) fn restore_group(world: &mut World, entity: Entity, previous: Option<SortingGroup>) {
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        if let Some(group) = previous { entity.insert(group); } else { entity.remove::<SortingGroup>(); }
    }
}

type Sibling = ((u32, usize, u32), Entity, Option<SiblingIndex>);

fn set_sibling_indices(world: &mut World, siblings: Vec<Sibling>, previous: &mut Vec<(Entity, Option<SiblingIndex>)>) {
    for (index, (_, entity, sibling)) in siblings.into_iter().enumerate() {
        let next = SiblingIndex(index as u32);
        if sibling != Some(next) {
            previous.push((entity, sibling));
            world.entity_mut(entity).insert(next);
        }
    }
}

fn apply_placement(world: &mut World, bits: u64, index: u32, reparent: Option<(Option<u64>, LocalTransform)>, wrapper: Option<Entity>) -> Result<InverseOp, TxError> {
    let entity = live_entity(world, bits)?;
    let old_parent = parent_of(world, entity);
    let old_local = world.get::<LocalTransform>(entity).copied();
    let (new_parent, new_local) = match reparent {
        Some((parent, local)) => {
            let parent = parent.map(|parent| live_entity(world, parent)).transpose()?;
            validate_reparent(world, entity, parent)?;
            tilemap_transaction::validate_placement(entity, parent, local, |id| TileNode::get(world, id))?;
            (parent, Some(local))
        }
        None => (old_parent, None),
    };

    let mut old_siblings = Vec::new();
    let mut siblings = Vec::new();
    let mut query = world.query_filtered::<(Entity, Option<&ParentEntity>, Option<&SiblingIndex>, Option<&SiblingOrdinal>), SceneNodes>();
    for (peer, parent, sibling, ordinal) in query.iter(world) {
        let parent = parent.map(|parent| parent.0);
        let row = (sibling_sort_key(peer, sibling, ordinal), peer, sibling.copied());
        if parent == new_parent || peer == entity { siblings.push(row); }
        else if parent == old_parent { old_siblings.push(row); }
    }
    me_base::sort::sort_unstable_by_key(&mut siblings, |row| row.0);
    let position = siblings.iter().position(|row| row.1 == entity).ok_or(TxError::UnknownEntity(bits))?;
    let row = siblings.remove(position);
    if let Some(wrapper) = wrapper {
        // Use the original full sort key, including tie breakers for equal sibling indices.
        let wrapper_row = old_siblings.iter_mut().find(|peer| peer.1 == wrapper).ok_or(TxError::InvalidParent(bits))?;
        wrapper_row.0 = row.0;
    }
    let index = (index as usize).min(siblings.len());
    let parent_changed = new_parent != old_parent;
    let local_changed = old_local.is_some() && new_local.is_some() && new_local != old_local;
    if !parent_changed && !local_changed && index == position { return Ok(InverseOp::Noop); }
    siblings.insert(index, row);
    let mut peer_siblings = Vec::new();
    if parent_changed {
        set_parent(&mut world.entity_mut(entity), new_parent);
        me_base::sort::sort_unstable_by_key(&mut old_siblings, |row| row.0);
        set_sibling_indices(world, old_siblings, &mut peer_siblings);
    }
    if local_changed { world.entity_mut(entity).insert(new_local.expect("validated reparent transform")); }
    set_sibling_indices(world, siblings, &mut peer_siblings);
    Ok(InverseOp::RestoreHierarchyPlacement { entity, old_parent, old_local, peer_siblings, parent_changed, local_changed })
}

pub(super) fn set_parent(entity: &mut EntityWorldMut<'_>, parent: Option<Entity>) {
    if let Some(parent) = parent { entity.insert(ParentEntity(parent)); } else { entity.remove::<ParentEntity>(); }
}

pub(super) fn restore_peers(world: &mut World, peers: Vec<(Entity, Option<SiblingIndex>)>) {
    for (peer, index) in peers {
        if let Ok(mut peer) = world.get_entity_mut(peer) {
            if let Some(index) = index { peer.insert(index); } else { peer.remove::<SiblingIndex>(); }
        }
    }
}

pub(super) fn rebind_placement(entities: &HashMap<u64, Entity>, entity: &mut Entity, parent: &mut Option<Entity>, peers: &mut [(Entity, Option<SiblingIndex>)]) {
    rebind_entity(entities, entity);
    if let Some(parent) = parent { rebind_entity(entities, parent); }
    for (peer, _) in peers { rebind_entity(entities, peer); }
}
