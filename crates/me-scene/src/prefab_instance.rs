//! Stable Prefab source identities, linked instances, and subtree authoring.

mod references;
mod registry;
#[cfg(all(test, feature = "ron-format"))]
mod variant_tests;
#[cfg(feature = "ron-format")]
use registry::Header;
pub mod nested;
pub use references::remap_prefab_record_references;
pub use registry::{PrefabSourceRegistry, PrefabVariantSourceFailure, PrefabVariantSourceIssue, RegisteredPrefabSource, RegisteredPrefabVariant};
pub(crate) use references::{map_references, reserve_missing_record_ids};

use crate::format::{EntityRecord, PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, scene_for_save, spawn_records};
use crate::{capture_scene_document, capture_scene_subtree, record_keys::{assign_document_ids, occupied_document_ids}, scene_record_id};
use bevy_ecs::prelude::*;
#[cfg(feature = "ron-format")]
use me_asset::create_prefab_asset;
use me_asset::{PrefabAssetLocation, PrefabIndexError};
use me_base::{AssetGuid, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeSet, HashMap, HashSet}, path::Path};

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct PrefabSourceRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    #[serde(default)]
    pub path: String,
}

impl From<&PrefabAssetLocation> for PrefabSourceRef {
    fn from(location: &PrefabAssetLocation) -> Self { Self { guid: location.guid, path: location.relative.clone() } }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedPrefabLink {
    pub source: PrefabSourceRef,
    pub instance_root_id: u64,
    pub source_entity_id: u64,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub overridden_fields: BTreeSet<String>,
}

#[derive(Component, Clone, Debug, Eq, PartialEq)]
pub struct PrefabInstanceNode {
    pub source: PrefabSourceRef,
    pub instance_root_id: u64,
    pub instance_root: Entity,
    pub source_entity_id: u64,
    pub overridden_fields: BTreeSet<String>,
    pub source_state: PrefabSourceState,
    /// The instance records authoring differences for both audio components.
    pub audio_tracked: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum PrefabSourceState {
    Resolved { resolved_guid: Option<AssetGuid>, resolved_path: String, source_schema_version: u32 },
    MissingAsset,
    InvalidAsset { reason: String },
    UnsupportedVersion { found_version: u32, max_supported: u32 },
}

impl PrefabSourceState {
    pub fn resolved_source(&self) -> Option<PrefabSourceRef> {
        let Self::Resolved { resolved_guid, resolved_path, .. } = self else { return None; };
        Some(PrefabSourceRef { guid: *resolved_guid, path: resolved_path.clone() })
    }
}

impl PrefabInstanceNode {
    pub fn serialized_link(&self) -> SerializedPrefabLink {
        SerializedPrefabLink { source: self.source.clone(), instance_root_id: self.instance_root_id,
            source_entity_id: self.source_entity_id, overridden_fields: self.overridden_fields.clone() }
    }

    pub(crate) fn from_link(link: &SerializedPrefabLink, instance_root: Entity, source_state: PrefabSourceState, audio_tracked: bool) -> Self {
        Self { source: link.source.clone(), instance_root_id: link.instance_root_id, instance_root,
            source_entity_id: link.source_entity_id, overridden_fields: link.overridden_fields.clone(), source_state, audio_tracked }
    }
}

pub struct PrefabSubtree {
    pub prefab: PrefabAsset,
    owners: Vec<Entity>,
    external_overrides: Vec<BTreeSet<String>>,
}

pub struct SavedPrefabSubtree {
    pub asset: PrefabAssetLocation,
    pub links: Vec<(Entity, PrefabInstanceNode)>,
}

/// Capture the template and the external bindings that will become instance overrides.
pub fn capture_prefab_subtree(world: &mut World, root: Entity) -> Result<PrefabSubtree, SceneFormatError> {
    capture_subtree(world, root, false)
}

/// Capture a parent asset with intact nested instance identities.
pub fn capture_nested_prefab_subtree(world: &mut World, root: Entity) -> Result<PrefabSubtree, SceneFormatError> {
    capture_subtree(world, root, true)
}

fn capture_subtree(world: &mut World, root: Entity, preserve_links: bool) -> Result<PrefabSubtree, SceneFormatError> {
    if world.get::<crate::TransientSceneEntity>(root).is_some() { return Err(invalid("transient subtree root")); }
    let subtree = capture_scene_subtree(world, root).ok_or_else(|| invalid("missing subtree root"))?;
    let owners: Vec<_> = subtree.source_entities().collect();
    let ids: HashSet<_> = owners.iter().filter_map(|&entity| scene_record_id(world, entity)).collect();
    let scene = capture_scene_document(world, "");
    let nested_parent = preserve_links && owners.iter().any(|owner| world.get::<PrefabInstanceNode>(*owner).is_some());
    if preserve_links && let Some(node) = world.get::<PrefabInstanceNode>(root) {
        return Err(invalid(format!("selected parent root is linked to instance {}", node.instance_root_id)));
    }
    let mut records: HashMap<_, _> = scene.entities.into_iter().map(|record| (record.stable_id, record)).collect();
    let mut entities = Vec::with_capacity(owners.len());
    let mut external_overrides = Vec::with_capacity(owners.len());
    for &owner in &owners {
        let id = scene_record_id(world, owner).ok_or_else(|| invalid("subtree owner has no stable ID"))?;
        let mut record = records.remove(&id).ok_or_else(|| invalid("subtree has duplicate or missing scene ID"))?;
        if !preserve_links { record.prefab_link = None; record.prefab_audio_tracked = false; }
        let mut overrides = BTreeSet::new();
        let mut outside_reference = None;
        map_references(&mut record, |key, id, missing| {
            if nested_parent || crate::particle_references::is_slot(key) || key == "sprite_skin_2d.binding" {
                if nested_parent && missing || !ids.contains(&id) { outside_reference = Some((key.to_owned(), id)); }
                return Some((id, missing));
            }
            if !missing && ids.contains(&id) { return Some((id, false)); }
            if matches!(key, "ui_scrollbar.handle_rect" | "ui_scrollbar.scroll_rect" | "ui_virtual_list.scroll_rect" | "ui_virtual_list.row_template" | "sprite_ik_2d.solvers" | crate::format::lod_group::LEVELS | crate::format::composite_2d::GROUP_FIELD) {
                if !missing { overrides.insert(key.to_owned()); }
                return Some((id, true));
            }
            overrides.insert(key.to_owned());
            None
        });
        if let Some((key, target)) = outside_reference { return Err(invalid(format!("entity {id}: {key} targets record {target} outside the template"))); }
        external_overrides.push(overrides);
        entities.push(record);
    }
    if preserve_links { nested::validate_capture(&entities).map_err(invalid)?; }
    let root = &mut entities[0];
    root.parent_id = None;
    root.sibling_index = 0;
    root.translation = [0.0; 3];
    if let Some(rect) = &mut root.rect_transform { rect.anchored_position = [0.0; 2]; }
    let prefab = upgrade_prefab(PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: root.name.clone(), entities })?;
    Ok(PrefabSubtree { prefab, owners, external_overrides })
}

/// Publish the source pair first. Apply the returned links together in one authoring transaction.
#[cfg(feature = "ron-format")]
pub fn save_prefab_subtree(world: &mut World, root: Entity, project: &Path, relative: &str) -> Result<SavedPrefabSubtree, SceneFormatError> {
    let PrefabSubtree { mut prefab, owners, external_overrides } = capture_nested_prefab_subtree(world, root)?;
    let nested = if nested::has_links(&prefab) {
        let index = me_asset::PrefabAssetIndex::scan(project).map_err(index_error)?;
        let (info, effective) = nested::materialize(&index, &PrefabSourceRef { guid: None, path: relative.into() }, prefab, None)
            .map_err(|issue| invalid(issue.to_string()))?;
        prefab = effective;
        for record in &mut prefab.entities {
            if let Some(link) = &mut record.prefab_link {
                link.source = info.positions[&link.instance_root_id].child.clone();
            }
        }
        Some(info)
    } else { None };
    let _ = crate::sprite_shape_references::normalize_sprite_shape_references_for_save(project, &mut prefab.entities);
    let text = ron::ser::to_string_pretty(&prefab, ron::ser::PrettyConfig::default())?;
    let asset = create_prefab_asset(project, relative, text.as_bytes()).map_err(index_error)?;
    let source = PrefabSourceRef::from(&asset);
    let state = resolved_state(&source, prefab.schema_version);
    let instance_root_id = prefab.entities[0].stable_id;
    let links = owners.into_iter().zip(external_overrides).zip(&prefab.entities).map(|((owner, overridden_fields), record)| {
        (owner, PrefabInstanceNode { source: source.clone(), instance_root_id, instance_root: root,
            source_entity_id: record.stable_id, overridden_fields, source_state: state.clone(), audio_tracked: true })
    }).collect();
    let mut registry = world.get_resource_or_insert_with(PrefabSourceRegistry::default);
    if let Some(mut nested) = nested {
        nested.parent = source.clone();
        nested.authored = prefab.clone();
        registry.remember_entry(source, RegisteredPrefabSource { state, template: Some(prefab), variant: None, variant_issue: None, nested: Some(nested), nested_issue: None });
    } else {
        registry.remember(source, state, prefab);
    }
    Ok(SavedPrefabSubtree { asset, links })
}

#[cfg(not(feature = "ron-format"))]
pub fn save_prefab_subtree(_world: &mut World, _root: Entity, _project: &Path, _relative: &str) -> Result<SavedPrefabSubtree, SceneFormatError> {
    Err(invalid("RON format disabled in this build"))
}

/// Validate and normalize an authoring template in memory with the scene migration rules.
pub fn upgrade_prefab(mut prefab: PrefabAsset) -> Result<PrefabAsset, SceneFormatError> {
    if prefab.schema_version < 2 { return Err(invalid(format!("schema version {} is below 2", prefab.schema_version))); }
    if prefab.schema_version > SCENE_SCHEMA_VERSION { return Err(SceneFormatError::UnsupportedVersion(prefab.schema_version)); }
    for record in &prefab.entities {
        crate::prefab_diff::validate_prefab_fields(record).map_err(|error| invalid(format!("entity {}: {error}", record.stable_id)))?;
    }
    let mut roots = prefab.entities.iter().filter(|record| record.parent_id.is_none());
    let root = roots.next().ok_or_else(|| invalid("expected one root"))?.stable_id;
    if roots.next().is_some() { return Err(invalid("expected one root")); }
    let ids: HashSet<_> = prefab.entities.iter().map(|record| record.stable_id).collect();
    if ids.len() != prefab.entities.len() { return Err(invalid("duplicate source entity ID")); }
    crate::particle_references::validate_prefab_closure(&prefab.entities)?;
    crate::prefab_diff::legacy::repair_nested_skins(&mut prefab.entities, prefab.schema_version);
    let groups = crate::sprite_parts_2d::references::prefab_roots(&prefab.entities)?;
    let order = crate::transaction::prefab_subtree_order(&prefab.entities, root);
    if order.len() != ids.len() { return Err(invalid("cyclic or disconnected source hierarchy")); }
    let schema = prefab.schema_version;
    let mut siblings: HashMap<Option<u64>, u32> = HashMap::new();
    for record in &mut prefab.entities {
        if schema == 2 {
            let next = siblings.entry(record.parent_id).or_default();
            record.sibling_index = *next;
            *next = next.saturating_add(1);
        }
        if schema < 13 && let Some(button) = &mut record.ui_button {
            crate::format::upgrade_legacy_button(button);
        }
        if let Some(link) = &mut record.prefab_link {
            crate::prefab_diff::legacy::mark(link, schema);
        }
        let transitional_inline_text = schema == 33
            && record.ui_text.as_ref().is_some_and(crate::UiText::has_inline_sprite_data);
        if schema < 34 && !transitional_inline_text {
            if let Some(text) = &mut record.ui_text { text.rich_text = false; }
            record.ui_text_links = None;
        }
        if schema < 70 {
            record.constant_force_2d = None;
        }
    }
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: prefab.name, physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: prefab.entities };
    let mut scene = scene_for_save(&scene)?.into_owned();
    // Retain authored sibling order, including migrated v2 ordering.
    me_base::sort::sort_by_key(&mut scene.entities, |record| record.sibling_index);
    let order = crate::transaction::prefab_subtree_order(&scene.entities, root);
    let mut by_id: HashMap<_, _> = scene.entities.into_iter().map(|record| (record.stable_id, record)).collect();
    let entities = order.into_iter().map(|id| {
        let mut record = by_id.remove(&id).expect("validated source node");
        record.snapshot_record_id = None;
        if let Some(member) = record.sprite_skin_2d.as_mut().and_then(|skin| skin.shared_member.as_mut()) { member.group_root_id = groups[&member.group_root_id]; }
        map_references(&mut record, |_, id, missing| Some((id, missing || !ids.contains(&id))));
        record
    }).collect();
    Ok(PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name, entities })
}

/// Instantiate one independently addressable tree. The result is in source preorder.
pub fn instantiate_linked_prefab(world: &mut World, prefab: &PrefabAsset, source: PrefabSourceRef, root_offset: Vec3) -> Result<Vec<Entity>, SceneFormatError> {
    let registered = world.get_resource::<PrefabSourceRegistry>().and_then(|registry| registry.get(&source));
    if let Some(issue) = registered.and_then(|entry| entry.variant_issue.as_ref()) { return Err(invalid(issue.to_string())); }
    if let Some(issue) = registered.and_then(|entry| entry.nested_issue.as_ref()) { return Err(invalid(issue.to_string())); }
    let materialized = registered.filter(|entry| entry.variant.is_some() || entry.nested.is_some());
    if nested::has_links(prefab) && materialized.is_none() { return Err(invalid("register the nested Prefab source before instantiating")); }
    // The registered state retains the source version after the editor has upgraded the template.
    let state = registered.filter(|entry| entry.template.is_some())
        .map_or_else(|| resolved_state(&source, prefab.schema_version), |entry| entry.state.clone());
    let prefab = match materialized.and_then(|entry| entry.template.as_ref()) {
        Some(template) => template.clone(),
        None => upgrade_prefab(prefab.clone())?,
    };
    let entities = spawn_linked_prefab(world, &prefab, &source, &state, root_offset)?;
    let mut registry = world.get_resource_or_insert_with(PrefabSourceRegistry::default);
    if registry.get(&source).is_none() { registry.remember(source, state, prefab); }
    Ok(entities)
}

pub(crate) fn spawn_linked_prefab(world: &mut World, prefab: &PrefabAsset, source: &PrefabSourceRef, state: &PrefabSourceState, root_offset: Vec3) -> Result<Vec<Entity>, SceneFormatError> {
    let ids = allocate_instance_ids(world, &prefab.entities);
    let instance_root_id = ids[&prefab.entities[0].stable_id];
    let mut records = prefab.entities.clone();
    for record in &mut records {
        let source_entity_id = record.stable_id;
        record.stable_id = ids[&source_entity_id];
        remap_prefab_record_references(record, &ids);
        record.prefab_audio_tracked = true;
        record.prefab_link = Some(SerializedPrefabLink { source: source.clone(), instance_root_id, source_entity_id, overridden_fields: BTreeSet::new() });
    }
    records[0].translation = (Vec3::from_array(records[0].translation) + root_offset).to_array();
    let entities = spawn_records(world, &records, SCENE_SCHEMA_VERSION, None, None, None, None)?;
    let root = entities[&instance_root_id];
    Ok(records.iter().map(|record| {
        let entity = entities[&record.stable_id];
        let link = record.prefab_link.as_ref().expect("linked instance record");
        world.entity_mut(entity).insert(PrefabInstanceNode::from_link(link, root, state.clone(), record.prefab_audio_tracked));
        entity
    }).collect())
}

pub(crate) fn allocate_instance_ids(world: &mut World, template: &[EntityRecord]) -> HashMap<u64, u64> {
    assign_document_ids(world);
    let mut occupied = occupied_document_ids(world);
    // Clipboard records can still point outside their subtree. Reserve explicit missing IDs here.
    reserve_missing_record_ids(template.to_vec(), &mut occupied);
    // Start a fresh instance at the next available hundred boundary so its
    // document IDs form an identifiable, contiguous range.
    let first = occupied.iter().copied().max().unwrap_or(0).checked_add(1)
        .and_then(|id| id.checked_next_multiple_of(100))
        .filter(|id| id.checked_add(template.len().saturating_sub(1) as u64).is_some());
    let mut next = first.unwrap_or(1);
    template.iter().map(|record| {
        while !occupied.insert(next) { next += 1; }
        (record.stable_id, next)
    }).collect()
}

pub(crate) fn restore_prefab_links(world: &mut World, records: &[EntityRecord], entities: &HashMap<u64, Entity>) {
    if !records.iter().any(|record| record.prefab_link.is_some()) { return; }
    let roots: HashMap<_, _> = records.iter().filter_map(|record| {
        let stable_id = record.snapshot_record_id.unwrap_or(record.stable_id);
        let link = record.prefab_link.as_ref()?;
        (stable_id == link.instance_root_id).then(|| (stable_id, entities[&record.stable_id]))
    }).collect();
    for record in records {
        let Some(link) = &record.prefab_link else { continue; };
        let state = world.get_resource::<PrefabSourceRegistry>().and_then(|registry| registry.get(&link.source))
            .map_or(PrefabSourceState::MissingAsset, |source| source.state.clone());
        // Preserve an orphan's serialized link so a later source reconciliation can repair it.
        let root = roots.get(&link.instance_root_id).copied().unwrap_or(Entity::PLACEHOLDER);
        world.entity_mut(entities[&record.stable_id]).insert(PrefabInstanceNode::from_link(link, root, state, record.prefab_audio_tracked));
    }
}

pub(crate) fn copy_prefab_links(world: &mut World, records: &[EntityRecord], entities: &HashMap<u64, Entity>) {
    let roots: HashMap<_, _> = records.iter().filter_map(|record| {
        let id = record.snapshot_record_id.unwrap_or(record.stable_id);
        let link = record.prefab_link.as_ref()?;
        (id == link.instance_root_id).then(|| (id, entities[&record.stable_id]))
    }).collect();
    for record in records {
        let Some(link) = &record.prefab_link else { continue; };
        let Some(&root) = roots.get(&link.instance_root_id) else { continue; };
        let mut link = link.clone();
        link.instance_root_id = scene_record_id(world, root).expect("copied root stable ID");
        let state = world.get_resource::<PrefabSourceRegistry>().and_then(|registry| registry.get(&link.source))
            .map_or(PrefabSourceState::MissingAsset, |source| source.state.clone());
        world.entity_mut(entities[&record.stable_id]).insert(PrefabInstanceNode::from_link(&link, root, state, record.prefab_audio_tracked));
    }
}

pub(crate) fn is_linked_root(record: &EntityRecord) -> bool {
    record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == record.snapshot_record_id.unwrap_or(record.stable_id))
}

pub(crate) fn validate_live_links(world: &World, links: &[(Entity, PrefabInstanceNode)]) -> Result<(), crate::TxError> {
    for (entity, node) in links {
        if scene_record_id(world, *entity).is_none() { return Err(crate::TxError::UnknownEntity(entity.to_bits())); }
        if scene_record_id(world, node.instance_root) != Some(node.instance_root_id) {
            return Err(crate::TxError::InvalidPrefabRoot(entity.to_bits()));
        }
    }
    Ok(())
}

fn invalid(reason: impl Into<String>) -> SceneFormatError { SceneFormatError::InvalidPrefab(reason.into()) }
fn index_error(error: PrefabIndexError) -> SceneFormatError { invalid(error.to_string()) }
fn resolved_state(source: &PrefabSourceRef, source_schema_version: u32) -> PrefabSourceState {
    PrefabSourceState::Resolved { resolved_guid: source.guid, resolved_path: source.path.clone(), source_schema_version }
}
