//! Prefab transaction planning, live projection and ordinary edit tracking.

use super::{CanvasComponentEdit, InverseOp, RemovedEntity, SceneOp, TxError, entity_from_bits};
use crate::format::{EntityRecord, SCENE_SCHEMA_VERSION, apply_record_patch, capture_document_record, prepare_map_patch, spawn_records};
use crate::prefab_diff::{PrefabFieldId, PrefabFieldValue, PrefabReconcileReport, canon_eq, copy_prefab_field, read_prefab_field, reconcile_scene_prefabs, reconcile_selected_prefabs, revert_prefab_records, track_prefab_edits, validate_prefab_fields};
use crate::record_keys::{assign_document_ids, record_id};
use crate::{PrefabAsset, PrefabInstanceNode, PrefabSourceRegistry, PrefabSourceState, SceneAsset, capture_scene_document};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, tilemap::Tilemap};
use std::collections::{BTreeSet, HashMap, HashSet};

#[path = "prefab_transaction/apply.rs"]
pub(crate) mod apply;

#[derive(Clone, Debug)]
pub(super) struct PrefabNodeSnapshot {
    pub entity: Entity,
    before: EntityRecord,
    after: EntityRecord,
}

#[derive(Clone, Debug)]
pub(super) struct PrefabInstanceBefore {
    pub operations: Vec<InverseOp>,
    replay: Option<Box<PrefabInstancePlan>>,
}

#[derive(Clone, Debug)]
pub(super) enum PrefabReplay {
    Skip,
    Overrides(Vec<(Entity, BTreeSet<String>)>),
    Node(Box<PrefabNodeSnapshot>),
    Instance(Box<PrefabInstancePlan>),
}

impl PrefabReplay {
    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        match self {
            Self::Overrides(updates) => for (entity, _) in updates { super::rebind_entity(entities, entity); },
            Self::Node(snapshot) => super::rebind_entity(entities, &mut snapshot.entity),
            Self::Skip | Self::Instance(_) => {}
        }
    }
}

pub(super) fn live_ids(world: &mut World) -> HashMap<u64, Entity> {
    let mut entities = world.query_filtered::<Entity, (With<LocalTransform>, Without<crate::TransientSceneEntity>)>();
    entities.iter(world).map(|entity| (record_id(world, entity), entity)).collect()
}

fn members(world: &World, root: Entity) -> Vec<(Entity, &PrefabInstanceNode)> {
    let Some(mut query) = world.try_query_filtered::<(Entity, &PrefabInstanceNode), Without<crate::TransientSceneEntity>>() else { return Vec::new(); };
    query.iter(world).filter(|(_, node)| node.instance_root == root).collect()
}

fn node(world: &World, bits: u64) -> Result<(Entity, &PrefabInstanceNode), TxError> {
    let entity = entity_from_bits(bits)?;
    let node = world.get::<PrefabInstanceNode>(entity).ok_or(TxError::InvalidPrefabRoot(bits))?;
    if world.get::<PrefabInstanceNode>(node.instance_root).is_none_or(|root| root.instance_root != node.instance_root || root.instance_root_id != node.instance_root_id) {
        return Err(TxError::InvalidPrefabRoot(bits));
    }
    Ok((entity, node))
}

fn root(world: &World, bits: u64) -> Result<(Entity, &PrefabInstanceNode), TxError> {
    let (entity, node) = node(world, bits)?;
    if node.instance_root != entity { return Err(TxError::InvalidPrefabRoot(bits)); }
    Ok((entity, node))
}

fn source<'a>(world: &'a World, node: &PrefabInstanceNode) -> Option<&'a PrefabAsset> {
    if !matches!(node.source_state, PrefabSourceState::Resolved { .. }) { return None; }
    let asset = world.get_resource::<PrefabSourceRegistry>()?.get(&node.source)?;
    matches!(asset.state, PrefabSourceState::Resolved { .. }).then_some(asset.template.as_ref()).flatten()
}

fn source_ids(world: &World, root: Entity) -> HashMap<u64, u64> {
    members(world, root).into_iter().map(|(entity, node)| (node.source_entity_id, record_id(world, entity))).collect()
}

pub(super) fn validate_topology(world: &World, op: &SceneOp, unpacked: &HashSet<Entity>) -> Result<(), TxError> {
    let placement = match op {
        SceneOp::WrapWithSpawnedParent { entity_bits, .. } => {
            let entity = entity_from_bits(*entity_bits)?;
            if let Some(node) = world.get::<PrefabInstanceNode>(entity)
                && node.instance_root != entity && !unpacked.contains(&node.instance_root)
            {
                return Err(TxError::PrefabTopologyLocked(*entity_bits));
            }
            Some(*entity_bits)
        }
        SceneOp::SetTransform { entity_bits, translation, .. } => {
            let entity = entity_from_bits(*entity_bits)?;
            world.get::<LocalTransform>(entity).is_some_and(|before| before.translation != *translation).then_some(*entity_bits)
        },
        SceneOp::SetPrefabField { entity_bits, field_key, .. } if matches!(field_key.as_str(), "transform.translation" | "rect_transform.anchored_position") => Some(*entity_bits),
        SceneOp::SetCanvasComponent { entity_bits, component } if matches!(component.as_ref(), CanvasComponentEdit::Rect(_)) => {
            let entity = entity_from_bits(*entity_bits)?;
            let CanvasComponentEdit::Rect(after) = component.as_ref() else { unreachable!() };
            let before = world.get::<crate::RectTransform>(entity).map(|rect| rect.anchored_position);
            (before != after.as_ref().map(|rect| rect.anchored_position)).then_some(*entity_bits)
        }
        _ => None,
    };
    if let Some(bits) = placement {
        let entity = entity_from_bits(bits)?;
        if let Some(node) = world.get::<PrefabInstanceNode>(entity)
            && !unpacked.contains(&node.instance_root)
            && crate::prefab_instance::nested::scene_position(world, entity).is_some_and(|position| position.scene_root == entity)
        {
            return Err(TxError::PrefabTopologyLocked(bits));
        }
    }
    let (bits, deleting, sibling, parent) = match op {
        SceneOp::SetNavMeshSurface3D { entity_bits, surface } => {
            let entity = entity_from_bits(*entity_bits)?;
            let changes_presence = world.get::<crate::NavMeshSurface3D>(entity).is_some() != surface.is_some();
            if changes_presence && let Some(node) = world.get::<PrefabInstanceNode>(entity)
                && node.instance_root != entity && !unpacked.contains(&node.instance_root) {
                return Err(TxError::PrefabTopologyLocked(*entity_bits));
            }
            return Ok(());
        }
        SceneOp::SetPrefabField { entity_bits, field_key, .. } if matches!(field_key.as_str(), "parent_id" | "sibling_index") => {
            let (entity, node) = node(world, *entity_bits)?;
            return if node.instance_root == entity || unpacked.contains(&node.instance_root) { Ok(()) } else { Err(TxError::PrefabTopologyLocked(*entity_bits)) };
        }
        SceneOp::Despawn { entity_bits } => (*entity_bits, true, None, None),
        SceneOp::ReorderSibling { entity_bits, new_sibling_index } => (*entity_bits, false, Some(Some(*new_sibling_index)), None),
        SceneOp::ReparentToSpawned { entity_bits, .. } => (*entity_bits, false, None, None),
        SceneOp::ReparentEntity { entity_bits, new_parent_bits, new_sibling_index, .. } => (*entity_bits, false, Some(Some(*new_sibling_index)), Some(*new_parent_bits)),
        SceneOp::SetParent { entity_bits, parent_bits } => (*entity_bits, false, None, Some(*parent_bits)),
        SceneOp::SetCanvasComponent { entity_bits, component } => match component.as_ref() {
            CanvasComponentEdit::Sibling(index) => (*entity_bits, false, Some(*index), None),
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    let entity = entity_from_bits(bits)?;
    let Some(node) = world.get::<PrefabInstanceNode>(entity) else { return Ok(()); };
    if node.instance_root == entity || unpacked.contains(&node.instance_root) { return Ok(()); }
    if deleting { return Err(TxError::CannotDeletePrefabChildMember(bits)); }
    let sibling_changed = sibling.is_some_and(|index| world.get::<SiblingIndex>(entity).map_or(0, |index| index.0) != index.unwrap_or(0));
    let parent_changed = parent.is_some_and(|parent| world.get::<ParentEntity>(entity).map(|parent| parent.0.to_bits()) != parent);
    if sibling_changed || parent_changed || matches!(op, SceneOp::ReparentToSpawned { .. }) { return Err(TxError::PrefabTopologyLocked(bits)); }
    Ok(())
}

pub(super) fn validate_command(world: &World, op: &SceneOp) -> Result<(), TxError> {
    match op {
        SceneOp::SetPrefabField { entity_bits, field_key, .. } => { node(world, *entity_bits)?; field_key.parse::<PrefabFieldId>()?; }
        SceneOp::RevertPrefabField { entity_bits, field_key } | SceneOp::RevertPrefabComponent { entity_bits, component_key: field_key } => {
            let (_, node) = node(world, *entity_bits)?;
            let key = field_key.parse::<PrefabFieldId>()?;
            if matches!(op, SceneOp::RevertPrefabComponent { .. }) && key.component_key() != Some(key.as_str()) {
                return Err(TxError::InvalidPrefabComponent(field_key.clone()));
            }
            if key.is_root_placement(true)
                && crate::prefab_instance::nested::scene_position(world, entity_from_bits(*entity_bits)?)
                    .is_some_and(|position| position.scene_root.to_bits() == *entity_bits)
            {
                return Err(TxError::PrefabTopologyLocked(*entity_bits));
            }
            let template = source(world, node).ok_or(TxError::PrefabSourceUnavailable(*entity_bits))?;
            if !template.entities.iter().any(|record| record.stable_id == node.source_entity_id) { return Err(TxError::PrefabSourceUnavailable(*entity_bits)); }
        }
        SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits } => {
            let (_, node) = root(world, *instance_root_bits)?;
            source(world, node).ok_or(TxError::PrefabSourceUnavailable(*instance_root_bits))?;
        }
        SceneOp::UnpackPrefabInstance { instance_root_bits } => { root(world, *instance_root_bits)?; }
        _ => {}
    }
    Ok(())
}

pub(super) fn apply_command(world: &mut World, op: &SceneOp, spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    match op {
        SceneOp::SetPrefabLinks(links) => {
            crate::prefab_instance::validate_live_links(world, links)?;
            let previous = links.iter().map(|(entity, node)| {
                let previous = world.get::<PrefabInstanceNode>(*entity).cloned();
                world.entity_mut(*entity).insert(node.clone());
                (*entity, previous)
            }).collect();
            Ok(InverseOp::RestorePrefabLinks(previous))
        }
        SceneOp::SetPrefabField { entity_bits, field_key, value } => set_field(world, *entity_bits, field_key, value.as_ref()),
        SceneOp::RevertPrefabField { entity_bits, field_key } | SceneOp::RevertPrefabComponent { entity_bits, component_key: field_key } => {
            validate_command(world, op)?;
            revert_node(world, *entity_bits, field_key, matches!(op, SceneOp::RevertPrefabComponent { .. }))
        }
        SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits } => {
            validate_command(world, op)?;
            revert_instance(world, *instance_root_bits, matches!(op, SceneOp::RevertPrefabInstanceWithOrigin { .. }), spawned)
        }
        SceneOp::UnpackPrefabInstance { instance_root_bits } => unpack(world, *instance_root_bits),
        _ => unreachable!("non-Prefab command"),
    }
}

pub(super) fn restore_links(world: &mut World, links: Vec<(Entity, Option<PrefabInstanceNode>)>) {
    for (entity, previous) in links.into_iter().rev() {
        if let Ok(mut owner) = world.get_entity_mut(entity) {
            if let Some(previous) = previous { owner.insert(previous); } else { owner.remove::<PrefabInstanceNode>(); }
        }
    }
}

fn unpack(world: &mut World, bits: u64) -> Result<InverseOp, TxError> {
    let (root, _) = root(world, bits)?;
    let previous: Vec<_> = members(world, root).into_iter().map(|(entity, node)| (entity, Some(node.clone()))).collect();
    for &(entity, _) in &previous { world.entity_mut(entity).remove::<PrefabInstanceNode>(); }
    Ok(InverseOp::RestorePrefabLinks(previous))
}

pub(super) fn clear_keys(record: &mut EntityRecord, key: &str, component: bool) {
    if let Some(link) = &mut record.prefab_link {
        link.overridden_fields.retain(|field| field != key && !(component && crate::prefab_diff::in_component_scope(field, key)));
    }
}

fn revert_node(world: &mut World, bits: u64, key: &str, component: bool) -> Result<InverseOp, TxError> {
    assign_document_ids(world);
    let (entity, _) = node(world, bits)?;
    let key = key.parse::<PrefabFieldId>()?;
    let before = capture_document_record(world, entity).ok_or(TxError::UnknownEntity(bits))?;
    let after = staged_revert_node(world, bits, &key, component, &before)?;
    change_record(world, entity, before, after)
}

pub(super) fn staged_revert_node(world: &World, bits: u64, key: &PrefabFieldId, component: bool, before: &EntityRecord) -> Result<EntityRecord, TxError> {
    let (_, node) = node(world, bits)?;
    let template = source(world, node).ok_or(TxError::PrefabSourceUnavailable(bits))?;
    let upstream = template.entities.iter().find(|record| record.stable_id == node.source_entity_id).ok_or(TxError::PrefabSourceUnavailable(bits))?;
    let map = source_ids(world, node.instance_root);
    let mut after = before.clone();
    if component && matches!(key.as_str(), "ui_canvas" | "canvas_scaler") && let (Some(local), Some(source)) = (before.ui_canvas, upstream.ui_canvas) {
        let scaler = if key.as_str() == "ui_canvas" {
            copy_prefab_field(&mut after, upstream, &map, key)?;
            local
        } else { source };
        let canvas = after.ui_canvas.as_mut().ok_or(crate::prefab_diff::PrefabDiffError::ComponentMissing)?;
        canvas.scale_mode = scaler.scale_mode;
        canvas.reference_resolution = scaler.reference_resolution;
        canvas.match_width_or_height = scaler.match_width_or_height;
        canvas.scale_factor = scaler.scale_factor;
        canvas.fallback_screen_dpi = scaler.fallback_screen_dpi;
        canvas.default_sprite_dpi = scaler.default_sprite_dpi;
        canvas.reference_pixels_per_unit = scaler.reference_pixels_per_unit;
    } else {
        copy_prefab_field(&mut after, upstream, &map, key)?;
    }
    if component && key.as_str() == "collider_3d" {
        after.collider_material_3d.clone_from(&upstream.collider_material_3d);
        after.physics_combine_3d = upstream.physics_combine_3d;
    }
    clear_keys(&mut after, key.as_str(), component);
    Ok(after)
}

fn set_field(world: &mut World, bits: u64, key: &str, value: Option<&PrefabFieldValue>) -> Result<InverseOp, TxError> {
    let (entity, node) = node(world, bits)?;
    let key = key.parse::<PrefabFieldId>()?;
    if node.instance_root != entity && matches!(key.as_str(), "parent_id" | "sibling_index") { return Err(TxError::PrefabTopologyLocked(bits)); }
    let before = capture_document_record(world, entity).ok_or(TxError::UnknownEntity(bits))?;
    let after = crate::prefab_diff::staged_field(&before, &key, value, true)?;
    crate::rig_3d::validate_rig_changes(world, entity, before.rig_3d.as_ref(), after.rig_3d.as_ref(), world.get::<me_render::SkinnedMesh3D>(entity))?;
    if let Some(settings) = &after.particle_system_2d {
        crate::particle_references::validate_edit(world, entity, before.particle_system_2d.as_ref(), settings, |target| world.get::<me_vfx::ParticleSystem2D>(target))?;
    }
    change_record(world, entity, before, after)
}

fn change_record(world: &mut World, entity: Entity, before: EntityRecord, mut after: EntityRecord) -> Result<InverseOp, TxError> {
    // Keep the original representation when an explicit revert only removes metadata.
    let effective = track_prefab_edits(&before, &after, None, &HashMap::new())?.has_effective_change
        || crate::prefab_diff::asset_paths_changed(&before, &after)
        || crate::PhysicsMaterial2DPaths::from_record(&before) != crate::PhysicsMaterial2DPaths::from_record(&after);
    if !effective {
        if before.prefab_link == after.prefab_link { return Ok(InverseOp::Noop); }
        let link = after.prefab_link.take();
        after = before.clone();
        after.prefab_link = link;
    }
    let ids = live_ids(world);
    validate_after(world, entity, &before, &after, &ids)?;
    let tilemap = prepare_map_patch(world, entity, &before, &after)?;
    apply_record_patch(world, entity, &before, &after, &ids, tilemap);
    let after = capture_document_record(world, entity).expect("edited Prefab member");
    Ok(InverseOp::RestorePrefabNode(Box::new(PrefabNodeSnapshot { entity, before, after })))
}

fn validate_after(world: &World, entity: Entity, before: &EntityRecord, after: &EntityRecord, ids: &HashMap<u64, Entity>) -> Result<(), TxError> {
    validate_prefab_fields(after)?;
    super::validate_prefab_physics(before, after)?;
    if before.particle_system_2d != after.particle_system_2d && let Some(particle) = &after.particle_system_2d {
        particle.validate().map_err(|source| TxError::InvalidParticleSettings { entity: entity.to_bits(), source })?;
    }
    if before.particle_system_3d != after.particle_system_3d && let Some(particle) = &after.particle_system_3d {
        particle.validate().map_err(|source| TxError::InvalidParticle3DSettings { entity: entity.to_bits(), source })?;
    }
    if before.particle_modules_3d != after.particle_modules_3d {
        super::particle_3d::validate_modules(entity.to_bits(), after.particle_modules_3d.as_ref(), after.particle_system_3d.is_some())?;
    }
    if before.grid_2d != after.grid_2d && let Some(grid) = after.grid_2d {
        me_ecs::tilemap::Grid2D::from(grid).validate().map_err(|error| super::tilemap_transaction::invalid(entity, error))?;
    }
    if before.translation != after.translation || before.rotation != after.rotation || before.scale != after.scale {
        super::tilemap_transaction::validate_transform_edit(world, entity, LocalTransform {
            translation: after.translation, rotation: after.rotation, scale: after.scale, ..LocalTransform::IDENTITY
        })?;
    }
    if before.parent_id != after.parent_id && let Some(mut parent) = after.parent_id.and_then(|id| ids.get(&id).copied()) {
        let mut visited = HashSet::new();
        loop {
            if parent == entity || !visited.insert(parent) { return Err(TxError::InvalidParent(entity.to_bits())); }
            let Some(next) = world.get::<ParentEntity>(parent) else { break; };
            parent = next.0;
        }
    }
    Ok(())
}

impl PrefabNodeSnapshot {
    pub(super) fn particle_changes(&self, undo: bool) -> (Entity, bool, bool) {
        let (before, after) = if undo { (&self.after, &self.before) } else { (&self.before, &self.after) };
        (self.entity, before.particle_system_2d.is_some() && before.particle_system_2d != after.particle_system_2d,
            before.active != after.active || before.parent_id != after.parent_id)
    }

    pub(super) fn restore(self, world: &mut World) {
        let ids = live_ids(world);
        let Some(entity) = ids.get(&self.before.stable_id).copied() else {
            tracing::warn!(id = self.before.stable_id, "Prefab history target no longer exists");
            return;
        };
        match prepare_map_patch(world, entity, &self.after, &self.before) {
            Ok(tilemap) => apply_record_patch(world, entity, &self.after, &self.before, &ids, tilemap),
            Err(error) => tracing::error!(%error, "Prefab history tilemap restore failed"),
        }
    }
}

fn ordered_members(world: &World, set: &HashSet<Entity>) -> Vec<Entity> {
    let mut result: Vec<_> = set.iter().copied().collect();
    me_base::sort::sort_unstable_by_key(&mut result, |entity| {
        let mut current = *entity;
        let mut depth = 0;
        while let Some(parent) = world.get::<ParentEntity>(current).filter(|parent| set.contains(&parent.0)) {
            depth += 1;
            if depth >= set.len() { break; }
            current = parent.0;
        }
        (std::cmp::Reverse(depth), record_id(world, *entity))
    });
    result
}

pub(super) fn despawn(world: &mut World, entity: Entity) -> Result<InverseOp, TxError> {
    let Some(node) = world.get::<PrefabInstanceNode>(entity) else {
        return Ok(InverseOp::RespawnRemoved(Box::new(RemovedEntity::remove(world, entity)?)));
    };
    if node.instance_root != entity { return Err(TxError::CannotDeletePrefabChildMember(entity.to_bits())); }
    let members = members(world, entity).into_iter().map(|(member, _)| member).collect();
    let ordered = ordered_members(world, &members);
    if let Some(missing) = ordered.iter().find(|&&member| world.get::<LocalTransform>(member).is_none()) { return Err(TxError::UnknownEntity(missing.to_bits())); }
    let external: Vec<_> = world.query::<(Entity, &ParentEntity)>().iter(world)
        .filter_map(|(child, parent)| (members.contains(&parent.0) && !members.contains(&child)).then_some(child)).collect();
    let inverses = ordered.into_iter().map(|member| {
        let removed = RemovedEntity::remove(world, member).expect("validated live member");
        InverseOp::RespawnRemoved(Box::new(removed))
    }).collect();
    for child in external { world.entity_mut(child).remove::<ParentEntity>(); }
    Ok(InverseOp::RestorePrefabInstance(Box::new(PrefabInstanceBefore { operations: inverses, replay: None })))
}

#[derive(Clone, Debug)]
pub(super) struct PrefabInstancePlan {
    added: Vec<EntityRecord>,
    removed: Vec<u64>,
    changes: Vec<(EntityRecord, EntityRecord)>,
}

fn revert_instance(world: &mut World, bits: u64, reset_origin: bool, spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    let (_, node) = root(world, bits)?;
    let root_id = node.instance_root_id;
    let before = capture_scene_document(world, "");
    let mut after = before.clone();
    world.resource_scope(|_, mut registry: Mut<PrefabSourceRegistry>| revert_prefab_records(&mut after, &mut registry, root_id, reset_origin))?;
    if before == after { return Ok(InverseOp::Noop); }
    let plan = Box::new(PrefabInstancePlan::between(before, after));
    let mut inverse = apply_instance(world, &plan, spawned)?;
    inverse.replay = Some(plan);
    Ok(InverseOp::RestorePrefabInstance(Box::new(inverse)))
}

impl PrefabInstancePlan {
    fn between(before: SceneAsset, after: SceneAsset) -> Self {
        let mut previous: HashMap<_, _> = before.entities.into_iter().map(|record| (record.stable_id, record)).collect();
        let mut added = Vec::new();
        let mut changes = Vec::new();
        for record in after.entities {
            if let Some(before) = previous.remove(&record.stable_id) {
                if before != record { changes.push((before, record)); }
            } else {
                added.push(record);
            }
        }
        Self { added, removed: previous.into_keys().collect(), changes }
    }
}

/// Apply source changes to the existing world while retaining surviving entity handles.
pub fn reconcile_live_prefabs(world: &mut World) -> Result<PrefabReconcileReport, TxError> {
    reconcile_live_prefabs_with(world, |_, _| false)
}

/// Reconcile a source whose write succeeded before the Editor could publish the scene patch.
pub fn reconcile_live_prefabs_after_apply(world: &mut World, confirmed: &apply::PrefabApplyPreview) -> Result<PrefabReconcileReport, TxError> {
    if let Some(report) = apply::recover_prefab_source_edit(world, confirmed)? { return Ok(report); }
    reconcile_live_prefabs_with(world, |scene, registry| apply::consume_published_script_slots(scene, registry, confirmed))
}

fn reconcile_live_prefabs_with(world: &mut World, prepare: impl FnOnce(&mut SceneAsset, &PrefabSourceRegistry) -> bool) -> Result<PrefabReconcileReport, TxError> {
    if !world.contains_resource::<PrefabSourceRegistry>() { return Ok(PrefabReconcileReport::default()); }
    let pending = apply::pending_source_refs(world);
    let before = capture_scene_document(world, "");
    let mut after = before.clone();
    let report = world.resource_scope(|_, mut registry: Mut<PrefabSourceRegistry>| {
        let link_changed = prepare(&mut after, &registry);
        let mut report = if pending.is_empty() {
            reconcile_scene_prefabs(&mut after, &mut registry)?
        } else {
            let roots = after.entities.iter().filter_map(|record| {
                let link = record.prefab_link.as_ref()?;
                (record.stable_id == link.instance_root_id && !pending.contains(&link.source)).then_some(link.instance_root_id)
            }).collect();
            reconcile_selected_prefabs(&mut after, &mut registry, &roots)?
        };
        report.has_link_change |= link_changed;
        Ok::<_, crate::prefab_diff::PrefabDiffError>(report)
    })?;
    if report.has_effective_change || report.has_link_change || report.migrated_links != 0 {
        apply_instance(world, &PrefabInstancePlan::between(before, after), &mut Vec::new())?;
    }
    if report.has_effective_change { crate::hierarchy::update_hierarchy_order(world); }
    world.resource_scope(|world, mut registry: Mut<PrefabSourceRegistry>| {
        if pending.is_empty() { registry.refresh_live_nodes(world); }
        else {
            for mut node in world.query_filtered::<&mut PrefabInstanceNode, Without<crate::TransientSceneEntity>>().iter_mut(world) {
                if pending.contains(&node.source) { continue; }
                let state = &registry.register(&node.source).state;
                if node.source_state != *state { node.source_state.clone_from(state); }
            }
        }
    });
    Ok(report)
}

fn apply_instance(world: &mut World, plan: &PrefabInstancePlan, spawned: &mut Vec<Entity>) -> Result<PrefabInstanceBefore, TxError> {
    let mut ids = live_ids(world);
    let resolved = |id: &u64| ids.get(id).copied().ok_or(TxError::UnknownEntity(*id));
    let removed_set = plan.removed.iter().map(resolved).collect::<Result<HashSet<_>, _>>()?;
    let removed = ordered_members(world, &removed_set);
    let mut changes = Vec::with_capacity(plan.changes.len());
    for (before, after) in &plan.changes {
        let entity = resolved(&before.stable_id)?;
        validate_prefab_fields(after)?;
        let map = prepare_map_patch(world, entity, before, after)?;
        changes.push((PrefabNodeSnapshot { entity, before: before.clone(), after: after.clone() }, map));
    }
    for record in &plan.added {
        let link = record.prefab_link.as_ref().ok_or(TxError::InvalidPrefabRoot(record.stable_id))?;
        if ids.contains_key(&record.stable_id) || !ids.contains_key(&link.instance_root_id) {
            return Err(TxError::InvalidPrefabRoot(link.instance_root_id));
        }
    }
    let added = &plan.added;
    let mut inverse = Vec::new();
    if !added.is_empty() {
        let document_ids = added.iter().map(|record| (record.stable_id, record.stable_id)).collect();
        let allocated = spawn_records(world, added, SCENE_SCHEMA_VERSION, None, Some(&ids), Some(&HashMap::new()), Some(&document_ids))?;
        let mut created = Vec::with_capacity(added.len());
        for record in added {
            let entity = allocated[&record.stable_id];
            let link = record.prefab_link.as_ref().expect("new instance member");
            let state = world.get_resource::<PrefabSourceRegistry>().and_then(|registry| registry.get(&link.source))
                .map_or(PrefabSourceState::MissingAsset, |asset| asset.state.clone());
            world.entity_mut(entity).insert(PrefabInstanceNode::from_link(link, ids[&link.instance_root_id], state, record.prefab_audio_tracked));
            created.push(entity);
        }
        spawned.extend(&created);
        ids.extend(allocated);
        inverse.push(InverseOp::DespawnCanvas(created));
    }
    let removed: Vec<_> = removed.into_iter().map(|entity| {
        ids.remove(&record_id(world, entity));
        InverseOp::RespawnRemoved(Box::new(RemovedEntity::remove(world, entity).expect("planned live Prefab member")))
    }).collect();
    for (mut change, map) in changes {
        apply_record_patch(world, change.entity, &change.before, &change.after, &ids, map);
        change.after = capture_document_record(world, change.entity).expect("edited Prefab member");
        inverse.push(InverseOp::RestorePrefabNode(Box::new(change)));
    }
    // The inverse must recreate old members before reconnecting existing records to them.
    inverse.extend(removed);
    Ok(PrefabInstanceBefore { operations: inverse, replay: None })
}

pub(super) struct PrefabEdit {
    entity: Entity,
    before: EntityRecord,
}

pub(super) fn capture_edit(world: &mut World, op: &SceneOp, spawned: &[Entity]) -> Result<Option<PrefabEdit>, TxError> {
    if let SceneOp::UpdateSpriteShape2D { entity_bits, shape } = op
        && entity_from_bits(*entity_bits).ok().and_then(|entity| world.get::<me_render::SpriteShape2D>(entity)) == Some(shape.as_ref())
    { return Ok(None); }
    let bits = match op {
        SceneOp::CreateSpriteIkTarget2D { host_bits, .. } => *host_bits,
        SceneOp::SetRig3D { entity_bits, .. } | SceneOp::SetSpriteIk2D { entity_bits, .. } | SceneOp::SetSpriteSkin2D { entity_bits, .. } | SceneOp::SetSharedSpriteSkeleton2D { entity_bits, .. } => *entity_bits,
        SceneOp::SetPrefabField { entity_bits, .. } | SceneOp::SetName { entity_bits, .. } | SceneOp::SetTransform { entity_bits, .. }
        | SceneOp::AddSortingGroup { entity_bits, .. } | SceneOp::UpdateSortingGroup { entity_bits, .. }
        | SceneOp::RemoveSortingGroup { entity_bits } | SceneOp::ReorderSibling { entity_bits, .. }
        | SceneOp::WrapWithSpawnedParent { entity_bits, .. } | SceneOp::ReparentToSpawned { entity_bits, .. }
        | SceneOp::ReparentEntity { entity_bits, .. } | SceneOp::SetParent { entity_bits, .. } | SceneOp::SetMeshMaterial { entity_bits, .. } | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::EditParticle2D { entity_bits, .. }
        | SceneOp::EditTrail2D { entity_bits, .. } | SceneOp::SetParticle3D { entity_bits, .. } | SceneOp::SetParticleModules3D { entity_bits, .. } | SceneOp::SetNavMeshLink3D { entity_bits, .. } | SceneOp::SetNavMeshObstacle3D { entity_bits, .. } | SceneOp::SetNavMeshSurface3D { entity_bits, .. }
        | SceneOp::SetNavAgent3D { entity_bits, .. } | SceneOp::SetRagdoll3D { entity_bits, .. } | SceneOp::SetDecalProjector { entity_bits, .. } | SceneOp::SetReflectionProbe { entity_bits, .. } | SceneOp::SetWaterSurface3D { entity_bits, .. } | SceneOp::SetFoliageSway3D { entity_bits, .. } | SceneOp::SetInstancedFoliage3D { entity_bits, .. } | SceneOp::SetAdvancedPbr3D { entity_bits, .. } | SceneOp::SetMorphTargets3D { entity_bits, .. } | SceneOp::SetHumanoidAvatar3D { entity_bits, .. } | SceneOp::SetTimelineDirector { entity_bits, .. } | SceneOp::SetTerrain3D { entity_bits, .. } | SceneOp::SetBakedLightmap3D { entity_bits, .. } | SceneOp::SetPostProcessVolume3D { entity_bits, .. }
        | SceneOp::SetBehaviorTreeAgent3D { entity_bits, .. } | SceneOp::SetAiPerception3D { entity_bits, .. } | SceneOp::SetAiStimulusSource3D { entity_bits, .. } | SceneOp::SetVehicle3D { entity_bits, .. } | SceneOp::SetCloth3D { entity_bits, .. } | SceneOp::SetSoftBody3D { entity_bits, .. } | SceneOp::SetNetworkObject3D { entity_bits, .. } | SceneOp::SetNetworkTransform3D { entity_bits, .. } | SceneOp::SetTimelinePlayer { entity_bits, .. } | SceneOp::SetAnimatorController { entity_bits, .. }
        | SceneOp::SetAnimatorMotion3D { entity_bits, .. } | SceneOp::SetLineRenderer2D { entity_bits, .. }
        | SceneOp::SetAudioSource { entity_bits, .. } | SceneOp::SetAudioListener { entity_bits, .. }
        | SceneOp::SetAudioListenerState { entity_bits, .. }
        | SceneOp::AddSpriteShape2D { entity_bits } | SceneOp::UpdateSpriteShape2D { entity_bits, .. } | SceneOp::RemoveSpriteShape2D { entity_bits }
        | SceneOp::SetScripts { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } | SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetTilemapStyle { entity_bits, .. }
        | SceneOp::PatchTileCells { entity_bits, .. } | SceneOp::AddLight2D { entity_bits, .. } | SceneOp::UpdateLight2D { entity_bits, .. }
        | SceneOp::RemoveLight2D { entity_bits, .. } | SceneOp::AddShadowCaster2D { entity_bits, .. } | SceneOp::UpdateShadowCaster2D { entity_bits, .. }
        | SceneOp::RemoveShadowCaster2D { entity_bits, .. } | SceneOp::SetSpriteLightMode { entity_bits, .. }
        | SceneOp::AddCameraFollow2D { entity_bits, .. } | SceneOp::UpdateCameraFollow2D { entity_bits, .. }
        | SceneOp::RemoveCameraFollow2D { entity_bits, .. } | SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits, .. }
        | SceneOp::SetLight3D { entity_bits, .. }
        | SceneOp::SetPhysicsMaterial2D { entity_bits, .. }
        | SceneOp::EditJoint3D { entity_bits, .. } | SceneOp::SetRigidBody3D { entity_bits, .. } | SceneOp::SetCollider3D { entity_bits, .. }
        | SceneOp::SetColliderGeometry3D { entity_bits, .. } | SceneOp::SetCharacterController3D { entity_bits, .. }
        | SceneOp::SetColliderMaterial3D { entity_bits, .. } | SceneOp::SetPhysicsCombine3D { entity_bits, .. } | SceneOp::SetSceneLayer { entity_bits, .. }
        | SceneOp::SetSpotLight { entity_bits, .. } | SceneOp::SetVirtualCamera2D { entity_bits, .. } | SceneOp::RemoveCamera3D { entity_bits, .. } | SceneOp::SetCameraStack2D { entity_bits, .. } | SceneOp::SetCameraActive { entity_bits, .. }
        | SceneOp::SetLodGroup { entity_bits, .. } | SceneOp::RemoveLodGroup { entity_bits } | SceneOp::SetCompositeCollider2D { entity_bits, .. } => *entity_bits,
        SceneOp::SetCanvasComponent { entity_bits, component } => {
            if matches!(component.as_ref(), CanvasComponentEdit::LightMode2D(_))
                && Entity::try_from_bits(*entity_bits).is_none_or(|entity| world.get::<Tilemap>(entity).is_none()) { return Ok(None); }
            *entity_bits
        }
        SceneOp::BindCanvasControl { owner, .. } => owner.resolve(world, spawned)?.to_bits(),
        _ => return Ok(None),
    };
    let entity = entity_from_bits(bits)?;
    if world.get::<PrefabInstanceNode>(entity).is_none() { return Ok(None); }
    if let SceneOp::SetColliderMaterial3D { material: Some((path, _)), .. } = op
        && world.get::<me_physics::ColliderMaterial3D>(entity).is_some_and(|binding| binding.path == *path)
    {
        // Refresh cached coefficients without marking the same asset as an override.
        return Ok(None);
    }
    if let SceneOp::SetPhysicsMaterial2D { tilemap, material, .. } = op
        && super::physics_material_2d::read(world, entity, *tilemap)
            .is_some_and(|before| me_base::normalize_material_guid(before.material) == me_base::normalize_material_guid(*material))
    {
        // A path-only repair is undoable without creating or clearing an override key.
        return Ok(None);
    }
    if !matches!(op, SceneOp::SetVirtualCamera2D { .. } | SceneOp::SetCameraStack2D { .. } | SceneOp::SetLodGroup { .. } | SceneOp::RemoveLodGroup { .. } | SceneOp::SetCompositeCollider2D { .. } | SceneOp::SetNavMeshLink3D { .. } | SceneOp::SetNavMeshObstacle3D { .. } | SceneOp::SetNavMeshSurface3D { .. } | SceneOp::SetNavAgent3D { .. } | SceneOp::SetRagdoll3D { .. } | SceneOp::SetDecalProjector { .. } | SceneOp::SetReflectionProbe { .. } | SceneOp::SetWaterSurface3D { .. } | SceneOp::SetFoliageSway3D { .. } | SceneOp::SetInstancedFoliage3D { .. } | SceneOp::SetAdvancedPbr3D { .. } | SceneOp::SetMorphTargets3D { .. } | SceneOp::SetHumanoidAvatar3D { .. } | SceneOp::SetTimelineDirector { .. } | SceneOp::SetTerrain3D { .. } | SceneOp::SetBakedLightmap3D { .. } | SceneOp::SetPostProcessVolume3D { .. }
        | SceneOp::SetBehaviorTreeAgent3D { .. } | SceneOp::SetAiPerception3D { .. } | SceneOp::SetAiStimulusSource3D { .. } | SceneOp::SetVehicle3D { .. } | SceneOp::SetCloth3D { .. } | SceneOp::SetSoftBody3D { .. } | SceneOp::SetNetworkObject3D { .. } | SceneOp::SetNetworkTransform3D { .. }
        | SceneOp::SetPhysicsMaterial2D { .. } | SceneOp::SetRigidBody3D { .. } | SceneOp::SetCollider3D { .. } | SceneOp::SetColliderMaterial3D { .. } | SceneOp::SetPhysicsCombine3D { .. }
        | SceneOp::SetColliderGeometry3D { .. } | SceneOp::SetCharacterController3D { .. } | SceneOp::SetSceneLayer { .. }) { assign_document_ids(world); }
    validate_edit_input(op)?;
    let mut before = capture_document_record(world, entity).ok_or(TxError::UnknownEntity(bits))?;
    if matches!(op, SceneOp::SetGridCellSize { .. })
        && let Some(grid) = &mut before.grid_2d
        && grid.cell_size.iter().any(|size| !size.is_finite())
    {
        // Prefab field comparison requires finite values. The grid inverse still captures the original bits.
        grid.cell_size = [0.0; 2];
    }
    Ok(Some(PrefabEdit { entity, before }))
}

fn validate_edit_input(op: &SceneOp) -> Result<(), TxError> {
    fn finite(value: &impl serde::Serialize) -> Result<(), TxError> { canon_eq(value, value)?; Ok(()) }
    match op {
        SceneOp::SetTransform { translation, rotation, scale, .. } => finite(&(*translation, *rotation, *scale)),
        SceneOp::WrapWithSpawnedParent { new_local, .. } => finite(&(new_local.translation, new_local.rotation, new_local.scale)),
        SceneOp::SetMeshColor { base_color, metallic, roughness, .. } => finite(&(*base_color, *metallic, *roughness)),
        SceneOp::SetAudioSource { value, .. } => finite(value),
        SceneOp::SetTimelinePlayer { player, .. } => finite(player),
        SceneOp::SetAnimatorController { controller, .. } => finite(controller),
        SceneOp::SetCanvasComponent { component, .. } => match component.canonical_author_value().as_ref() {
            CanvasComponentEdit::Image(Some(image)) if !image.pixels_per_unit_multiplier.is_finite() => {
                // Let the Canvas transaction compare the multiplier to its historical value.
                let checked = crate::UiImage { pixels_per_unit_multiplier: 1.0, ..image.clone() };
                finite(&checked)
            }
            CanvasComponentEdit::Image(value) => finite(value),
            CanvasComponentEdit::Rect(value) => finite(value),
            CanvasComponentEdit::Slider(value) => finite(&value.clone().map(|value| value.map_bindings(|_| crate::CanvasEntityBinding::Unassigned))),
            CanvasComponentEdit::Scrollbar(value) => finite(&value.map(|value| value.map_bindings(|_| crate::CanvasEntityBinding::Unassigned))),
            CanvasComponentEdit::Dropdown(value) => finite(&value.clone().map(|value| value.map_bindings(|_| crate::CanvasEntityBinding::Unassigned))),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

impl PrefabEdit {
    pub(super) fn finish(self, world: &mut World) -> Result<Option<(Entity, BTreeSet<String>)>, TxError> {
        let after = capture_document_record(world, self.entity).ok_or(TxError::UnknownEntity(self.entity.to_bits()))?;
        super::validate_prefab_physics(&self.before, &after)?;
        let node = world.get::<PrefabInstanceNode>(self.entity).ok_or(TxError::InvalidPrefabRoot(self.entity.to_bits()))?;
        let template = source(world, node).and_then(|source| source.entities.iter().find(|record| record.stable_id == node.source_entity_id));
        let ids = if template.is_some() { source_ids(world, node.instance_root) } else { HashMap::new() };
        let edit = track_prefab_edits(&self.before, &after, template, &ids)?;
        let changed = edit.has_effective_change || crate::prefab_diff::asset_paths_changed(&self.before, &after);
        Ok(changed.then_some((self.entity, edit.overridden_fields)))
    }
}

#[cfg(test)]
#[path = "prefab_transaction_tests.rs"]
mod tests;

pub(super) fn despawn_count(world: &World, bits: u64, unpacked: &HashSet<Entity>) -> usize {
    let Ok(entity) = entity_from_bits(bits) else { return 1; };
    if unpacked.contains(&entity) || world.get::<PrefabInstanceNode>(entity).is_none_or(|node| node.instance_root != entity) { return 1; }
    members(world, entity).len()
}

pub(super) fn preflight_topology(world: &World, ops: &[SceneOp]) -> Result<(), TxError> {
    let mut unpacked = HashSet::new();
    for op in ops {
        validate_topology(world, op, &unpacked)?;
        if let SceneOp::UnpackPrefabInstance { instance_root_bits } = op { unpacked.insert(entity_from_bits(*instance_root_bits)?); }
    }
    Ok(())
}

fn apply_native(
    world: &mut World, op: &SceneOp, spawned: &mut Vec<Entity>, effects: &mut super::PatchEffects,
) -> Result<InverseOp, TxError> {
    if let SceneOp::PatchTileCells { entity_bits, edits } = op
        && Entity::try_from_bits(*entity_bits).is_some_and(|entity| world.get::<PrefabInstanceNode>(entity).is_some())
    {
        let edits: Vec<_> = edits.iter().filter(|edit| edit.before.as_ref().map(|tile| tile.tile_guid) != edit.after.as_ref().map(|tile| tile.tile_guid)).cloned().collect();
        return effects.apply(world, entity_from_bits(*entity_bits)?, &edits);
    }
    super::apply_single_op(world, op, spawned, effects)
}

fn set_overrides(world: &mut World, entity: Entity, fields: BTreeSet<String>) -> Result<InverseOp, TxError> {
    let mut node = world.get_mut::<PrefabInstanceNode>(entity).ok_or(TxError::InvalidPrefabRoot(entity.to_bits()))?;
    Ok(InverseOp::RestorePrefabOverrides(entity, std::mem::replace(&mut node.overridden_fields, fields)))
}

fn preserve_agent_runtime(world: &World, op: &SceneOp, effects: &mut super::PatchEffects) {
    let (bits, subtree) = match op {
        SceneOp::SetNavAgent3D { entity_bits, agent: None } => (*entity_bits, false),
        SceneOp::SetPrefabField { entity_bits, field_key, value: None } | SceneOp::RevertPrefabField { entity_bits, field_key }
        | SceneOp::RevertPrefabComponent { entity_bits, component_key: field_key } if field_key == "nav_agent_3d" => (*entity_bits, false),
        SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits }
        | SceneOp::Despawn { entity_bits: instance_root_bits } => (*instance_root_bits, true),
        _ => return,
    };
    let Some(entity) = Entity::try_from_bits(bits) else { return; };
    if subtree && world.get::<PrefabInstanceNode>(entity).is_some_and(|node| node.instance_root == entity) {
        for (member, _) in members(world, entity) { effects.preserve_agent(world, member); }
    } else { effects.preserve_agent(world, entity); }
}

fn apply_multi_edit(
    world: &mut World, op: &SceneOp, spawned: &mut Vec<Entity>, effects: &mut super::PatchEffects, inverse: &mut Vec<InverseOp>, targets: impl Iterator<Item = u64>,
) -> Result<Option<PrefabReplay>, TxError> {
    let mut seen = HashSet::new();
    let mut edits = Vec::new();
    for entity in targets.filter_map(Entity::try_from_bits) {
        if seen.insert(entity) && world.get::<PrefabInstanceNode>(entity).is_some()
            && let Some(before) = capture_document_record(world, entity)
        {
            edits.push(PrefabEdit { entity, before });
        }
    }
    let applied = apply_native(world, op, spawned, effects)?;
    let noop = matches!(applied, InverseOp::Noop);
    inverse.push(applied);
    if noop { return Ok(Some(PrefabReplay::Skip)); }
    let mut updates = Vec::new();
    for edit in edits {
        if let Some((entity, fields)) = edit.finish(world)? {
            inverse.push(set_overrides(world, entity, fields.clone())?);
            updates.push((entity, fields));
        }
    }
    Ok((!updates.is_empty()).then_some(PrefabReplay::Overrides(updates)))
}

pub(super) fn apply_tracked(
    world: &mut World, op: &SceneOp, spawned: &mut Vec<Entity>, effects: &mut super::PatchEffects, inverse: &mut Vec<InverseOp>,
) -> Result<Option<PrefabReplay>, TxError> {
    preserve_agent_runtime(world, op, effects);
    match op {
        SceneOp::SetCompositeMembers2D { members, .. } => return apply_multi_edit(world, op, spawned, effects, inverse, members.iter().copied()),
        SceneOp::SetCollisionMasks3D { updates } => return apply_multi_edit(world, op, spawned, effects, inverse, updates.iter().map(|&(bits, _)| bits)),
        _ => {}
    }
    let edit = capture_edit(world, op, spawned)?;
    let mut applied = apply_native(world, op, spawned, effects)?;
    track_particle_changes(world, effects, &applied);
    let replay = match &mut applied {
        InverseOp::RestorePrefabNode(node) if edit.is_none() => Some(PrefabReplay::Node(node.clone())),
        InverseOp::RestorePrefabInstance(instance) => instance.replay.take().map(PrefabReplay::Instance),
        InverseOp::Noop => Some(PrefabReplay::Skip),
        _ => None,
    };
    inverse.push(applied);
    if let Some(edit) = edit {
        if let Some((entity, fields)) = edit.finish(world)? {
            inverse.push(set_overrides(world, entity, fields.clone())?);
            return Ok(Some(PrefabReplay::Overrides(vec![(entity, fields)])));
        }
        super::apply_inverse_op(world, inverse.pop().expect("ordinary edit inverse"), true);
        inverse.push(InverseOp::Noop);
        return Ok(Some(PrefabReplay::Skip));
    }
    Ok(replay)
}

fn track_particle_changes(world: &mut World, effects: &mut super::PatchEffects, applied: &InverseOp) {
    match applied {
        InverseOp::RestorePrefabNode(node) => effects.track_prefab_particle_changes(world, node.particle_changes(false)),
        InverseOp::RestorePrefabInstance(instance) => for op in &instance.operations { track_particle_changes(world, effects, op); },
        _ => {}
    }
}

pub(super) fn replay(
    world: &mut World, op: &SceneOp, replay: Option<&PrefabReplay>, spawned: &mut Vec<Entity>,
    effects: &mut super::PatchEffects, inverse: &mut Vec<InverseOp>, spawned_record_ids: &[Option<me_ecs::SceneRecordId>],
) -> Result<(), TxError> {
    preserve_agent_runtime(world, op, effects);
    let replay_native = |world: &mut World, spawned: &mut Vec<Entity>, effects: &mut super::PatchEffects| match op {
        SceneOp::CreateSpriteIkTarget2D { host_bits, solver_id, name, local } => super::sprite_ik_transaction::create_target(world, *host_bits, *solver_id, name, *local, spawned_record_ids.get(spawned.len()).copied().flatten(), spawned),
        SceneOp::SetRig3D { entity_bits, value } => super::set_rig_3d(world, *entity_bits, value.as_deref(), super::RigWrite::History),
        _ => apply_native(world, op, spawned, effects),
    };
    match replay {
        Some(PrefabReplay::Skip) => {}
        Some(PrefabReplay::Node(node)) => {
            let ids = live_ids(world);
            if ids.get(&node.before.stable_id) != Some(&node.entity) { return Err(TxError::UnknownEntity(node.entity.to_bits())); }
            let tilemap = prepare_map_patch(world, node.entity, &node.before, &node.after)?;
            apply_record_patch(world, node.entity, &node.before, &node.after, &ids, tilemap);
            effects.track_prefab_particle_changes(world, node.particle_changes(false));
            inverse.push(InverseOp::RestorePrefabNode(node.clone()));
        }
        Some(PrefabReplay::Instance(plan)) => {
            let applied = InverseOp::RestorePrefabInstance(Box::new(apply_instance(world, plan, spawned)?));
            track_particle_changes(world, effects, &applied);
            inverse.push(applied);
        }
        Some(PrefabReplay::Overrides(updates)) => {
            if let Some((entity, _)) = updates.iter().find(|(entity, _)| world.get::<PrefabInstanceNode>(*entity).is_none()) {
                return Err(TxError::InvalidPrefabRoot(entity.to_bits()));
            }
            inverse.push(replay_native(world, spawned, effects)?);
            for (entity, fields) in updates { inverse.push(set_overrides(world, *entity, fields.clone())?); }
        }
        None => inverse.push(replay_native(world, spawned, effects)?),
    }
    Ok(())
}

/// Read the authored value used as a native Inspector gesture baseline.
pub fn read_live_prefab_field(world: &mut World, entity: Entity, key: &PrefabFieldId) -> Result<Option<PrefabFieldValue>, TxError> {
    node(world, entity.to_bits())?;
    let record = capture_document_record(world, entity).ok_or(TxError::UnknownEntity(entity.to_bits()))?;
    Ok(read_prefab_field(&record, key)?)
}

/// Apply a temporary value while leaving the override set and transaction history intact.
pub fn preview_live_prefab_field(world: &mut World, entity: Entity, key: &PrefabFieldId, value: Option<&PrefabFieldValue>) -> Result<(), TxError> {
    set_field(world, entity.to_bits(), key.as_str(), value)?;
    Ok(())
}
