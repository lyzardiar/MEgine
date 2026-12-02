//! Preview and conditionally publish one Prefab source update with its live instance patches.

use super::{EntityRecord, SCENE_SCHEMA_VERSION, apply_record_patch, live_ids, node, prepare_map_patch, record_id};
use crate::format::{SceneFormatError, capture_scene};
use crate::prefab_diff::{PrefabDiffError, PrefabDifferenceKind, PrefabFieldId, PrefabFieldValue, diff_prefab_instance, read_prefab_field, reconcile_selected_prefabs, write_raw};
use crate::prefab_instance::map_references;
use crate::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SceneAsset, upgrade_prefab};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabAssetLocation, PrefabIndexError};
use std::{collections::{HashMap, HashSet}, io, path::{Path, PathBuf}};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrefabApplyScope {
    Field(PrefabFieldId),
    Component(PrefabFieldId),
    Instance,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrefabApplyItem {
    pub source_entity_id: u64,
    pub member_name: String,
    pub field: PrefabFieldId,
    pub kind: PrefabDifferenceKind,
    pub before: Option<PrefabFieldValue>,
    pub after: Option<PrefabFieldValue>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PrefabApplyImpact {
    pub updated_siblings: usize,
    pub siblings_with_retained_overrides: usize,
    /// (Instance member ID, covered field) discarded by a source component removal.
    pub removed_sibling_overrides: Vec<(u64, String)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrefabApplyPreview {
    entity: Entity,
    instance_root_id: u64,
    scope: PrefabApplyScope,
    source: PrefabSourceRef,
    source_file: PathBuf,
    source_version: u32,
    instance_name: String,
    items: Vec<PrefabApplyItem>,
    kept: Vec<String>,
    impact: PrefabApplyImpact,
    revision: (Vec<u8>, Vec<u8>),
    replacement: Vec<u8>,
}

impl PrefabApplyPreview {
    pub fn scope(&self) -> &PrefabApplyScope { &self.scope }
    pub fn source(&self) -> &PrefabSourceRef { &self.source }
    pub fn source_version(&self) -> u32 { self.source_version }
    pub fn instance_name(&self) -> &str { &self.instance_name }
    pub fn items(&self) -> &[PrefabApplyItem] { &self.items }
    pub fn kept(&self) -> &[String] { &self.kept }
    pub fn impact(&self) -> &PrefabApplyImpact { &self.impact }
}

#[derive(Debug, thiserror::Error)]
pub enum PrefabApplyError {
    #[error("Prefab source is unresolved for {0}")]
    Unresolved(String),
    #[error("no writable overrides in the selected scope")]
    NoOverrides,
    #[error("Prefab or overrides changed; review the current changes")]
    Changed,
    #[error("{0}")]
    Unsupported(String),
    #[error("{path}: {source}")]
    File { path: String, #[source] source: io::Error },
    #[error(transparent)]
    Index(#[from] PrefabIndexError),
    #[error(transparent)]
    Field(#[from] PrefabDiffError),
    #[error(transparent)]
    Format(#[from] SceneFormatError),
}

struct ApplyPlan {
    preview: PrefabApplyPreview,
    target: PrefabAssetLocation,
    template: PrefabAsset,
    before: SceneAsset,
    after: SceneAsset,
    sources: HashSet<PrefabSourceRef>,
}

/// Read disk and prepare the exact change for the confirmation UI. The caller gates Play Mode.
pub fn preview_prefab_apply(world: &mut World, project: &Path, entity: Entity, scope: PrefabApplyScope) -> Result<PrefabApplyPreview, PrefabApplyError> {
    Ok(plan(world, project, entity, scope)?.preview)
}

/// Publish the confirmed source and update existing instance handles. Marks neither editor history
/// nor the scene file; the Editor marks its document dirty and refreshes the view on success.
pub fn commit_prefab_apply(world: &mut World, project: &Path, confirmed: &PrefabApplyPreview) -> Result<usize, PrefabApplyError> {
    commit_prefab_apply_with_refresh(world, project, confirmed, || Ok(())).map(|result| result.applied_overrides)
}

pub struct PrefabApplyCommit {
    pub applied_overrides: usize,
    pub refresh_error: Option<String>,
}

/// The refresh hook runs after the atomic source replacement and before publishing the live patches.
pub fn commit_prefab_apply_with_refresh(
    world: &mut World, project: &Path, confirmed: &PrefabApplyPreview, before_refresh: impl FnOnce() -> Result<(), String>,
) -> Result<PrefabApplyCommit, PrefabApplyError> {
    let plan = match plan(world, project, confirmed.entity, confirmed.scope.clone()) {
        Err(PrefabApplyError::NoOverrides) => return Err(PrefabApplyError::Changed),
        result => result?,
    };
    if plan.preview != *confirmed { return Err(PrefabApplyError::Changed); }

    let ids = live_ids(world);
    let mut patches = Vec::new();
    for (before, after) in plan.before.entities.iter().zip(&plan.after.entities) {
        if before == after { continue; }
        let entity = *ids.get(&before.stable_id).ok_or(PrefabApplyError::Changed)?;
        patches.push((entity, before, after, prepare_map_patch(world, entity, before, after)?));
    }
    plan.target.replace_for_apply(&confirmed.revision, &confirmed.replacement).map_err(|source| {
        if source.kind() == io::ErrorKind::AlreadyExists { PrefabApplyError::Changed }
        else { file_error(&plan.target, source) }
    })?;

    let result = PrefabApplyCommit { applied_overrides: confirmed.items.len(), refresh_error: before_refresh().err() };
    if result.refresh_error.is_some() { return Ok(result); }
    // All fallible scene preparation is complete. These patches preserve entity handles.
    let state = source_state(&plan.target, SCENE_SCHEMA_VERSION);
    {
        let registry = world.get_resource_or_insert_with(PrefabSourceRegistry::default);
        let registry = registry.into_inner();
        for source in &plan.sources { registry.remember(source.clone(), state.clone(), plan.template.clone()); }
    }
    for (entity, before, after, tilemap) in patches { apply_record_patch(world, entity, before, after, &ids, tilemap); }
    for mut node in world.query::<&mut PrefabInstanceNode>().iter_mut(world) {
        if plan.sources.contains(&node.source) && node.source_state != state { node.source_state.clone_from(&state); }
    }
    Ok(result)
}

// A normal source rescan relocates a locally added script slot which collides with a source slot.
// After a successful write, the original instance already owns the exact slot we just published.
pub(super) fn consume_published_script_slots(scene: &mut SceneAsset, registry: &PrefabSourceRegistry, confirmed: &PrefabApplyPreview) -> bool {
    let slots: Vec<_> = confirmed.items.iter().filter(|item| item.kind == PrefabDifferenceKind::AddedComponent && item.field.as_str().starts_with("scripts.")).collect();
    if slots.is_empty() { return false; }
    let id_map = scene.entities.iter().filter_map(|record| {
        let link = record.prefab_link.as_ref().filter(|link| link.instance_root_id == confirmed.instance_root_id)?;
        Some((record.stable_id, link.source_entity_id))
    }).collect();
    let mut changed = false;
    for record in &mut scene.entities {
        let Some(link) = record.prefab_link.as_ref().filter(|link| link.instance_root_id == confirmed.instance_root_id) else { continue; };
        let Some(source) = registry.get(&link.source).filter(|entry| entry.state.resolved_source().is_some_and(|source| source.guid == confirmed.source.guid)) else { continue; };
        let Some(template) = source.template.as_ref().and_then(|asset| asset.entities.iter().find(|entity| entity.stable_id == link.source_entity_id)) else { continue; };
        for item in slots.iter().filter(|item| item.source_entity_id == template.stable_id) {
            let mut local = record.clone();
            if remap_selected_references(&mut local, &id_map, item.field.as_str()).is_ok()
                && read_prefab_field(&local, &item.field).is_ok_and(|value| value == item.after)
                && read_prefab_field(template, &item.field).is_ok_and(|value| value == item.after) {
                changed |= record.prefab_link.as_mut().expect("linked member").overridden_fields.remove(item.field.as_str());
            }
        }
    }
    changed
}

fn plan(world: &mut World, project: &Path, entity: Entity, scope: PrefabApplyScope) -> Result<ApplyPlan, PrefabApplyError> {
    if let PrefabApplyScope::Component(component) = &scope && component.component_key() != Some(component.as_str()) {
        return Err(PrefabApplyError::Unsupported(format!("{component} is not a component key")));
    }
    let (_, selected) = node(world, entity.to_bits()).map_err(|error| PrefabApplyError::Unsupported(error.to_string()))?;
    let source = &selected.source;
    let Some(resolved) = selected.source_state.resolved_source() else { return Err(PrefabApplyError::Unresolved(source.path.clone())); };
    let root_id = selected.instance_root_id;
    let selected_id = record_id(world, entity);
    let index = PrefabAssetIndex::scan(project)?;
    let target = index.resolve(resolved.guid.or(source.guid), &source.path)?.source.clone();
    if target.guid.is_none() || source.guid.is_some_and(|guid| Some(guid) != target.guid) || resolved.guid.is_some_and(|guid| Some(guid) != target.guid) {
        return Err(PrefabApplyError::Unresolved(source.path.clone()));
    }
    let revision = target.read_for_apply().map_err(|error| file_error(&target, error))?;
    let text = std::str::from_utf8(&revision.0).map_err(|error| file_error(&target, io::Error::new(io::ErrorKind::InvalidData, error)))?;
    let prefab: PrefabAsset = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(SceneFormatError::from)?;
    let source_version = prefab.schema_version;
    let original = upgrade_prefab(prefab)?;

    // Keep provisional IDs of unrelated scene objects out of the live world until a normal save.
    let before = capture_scene(world, String::new(), record_id);
    if before.entities.iter().map(|record| record.stable_id).collect::<HashSet<_>>().len() != before.entities.len() {
        return Err(PrefabApplyError::Unsupported("Scene record IDs are ambiguous; save the scene before applying".into()));
    }
    let mut roots = HashSet::new();
    let mut sources = HashSet::new();
    for record in &before.entities {
        let Some(link) = &record.prefab_link else { continue; };
        if link.source.guid.is_some_and(|guid| Some(guid) != target.guid) { continue; }
        if index.resolve(link.source.guid, &link.source.path).is_ok_and(|found| *found.source == target) {
            sources.insert(link.source.clone());
            if record.stable_id == link.instance_root_id { roots.insert(link.instance_root_id); }
        }
    }
    if !roots.contains(&root_id) { return Err(PrefabApplyError::Changed); }

    let members: HashMap<_, _> = before.entities.iter().filter_map(|record| {
        let link = record.prefab_link.as_ref().filter(|link| link.instance_root_id == root_id)?;
        Some((link.source_entity_id, record))
    }).collect();
    let source_to_live: HashMap<_, _> = members.iter().map(|(&source, record)| (source, record.stable_id)).collect();
    let live_to_source: HashMap<_, _> = source_to_live.iter().map(|(&source, &live)| (live, source)).collect();
    let root = members.get(&original.entities[0].stable_id).filter(|record| record.stable_id == root_id).ok_or(PrefabApplyError::Changed)?;
    let mut template = original.clone();
    let mut items = Vec::new();
    for (source, next) in original.entities.iter().zip(&mut template.entities) {
        let local = members.get(&source.stable_id).ok_or(PrefabApplyError::Changed)?;
        if scope != PrefabApplyScope::Instance && local.stable_id != selected_id { continue; }
        let keys = &local.prefab_link.as_ref().expect("grouped member").overridden_fields;
        // Reject a stored unknown key in the chosen scope, even if the diff registry cannot describe it.
        for key in keys.iter().filter(|key| in_scope(&scope, key)) { key.parse::<PrefabFieldId>()?; }
        for diff in diff_prefab_instance(local, Some(source), &source_to_live)? {
            let key = diff.field.as_str();
            if diff.is_root_placement || (local.stable_id == root_id && key == "name") || !keys.contains(key) || !in_scope(&scope, key) { continue; }
            if matches!(scope, PrefabApplyScope::Field(_)) && diff.kind != PrefabDifferenceKind::Field {
                return Err(PrefabApplyError::Unsupported(format!("{key} must be applied as a component")));
            }
            if matches!(key, "parent_id" | "sibling_index") || (local.stable_id == root_id && key == "rect_transform" && diff.kind == PrefabDifferenceKind::RemovedComponent) {
                return Err(PrefabApplyError::Unsupported(format!("{}: cannot apply structural change to {key}", local.name)));
            }
            let mut authored = (*local).clone();
            if local.stable_id == root_id && key == "rect_transform" && let Some(rect) = &mut authored.rect_transform {
                rect.anchored_position = [0.0; 2];
            }
            remap_selected_references(&mut authored, &live_to_source, key)?;
            let value = read_prefab_field(&authored, &diff.field)?;
            write_raw(next, key, value.as_ref())?;
            items.push(PrefabApplyItem { source_entity_id: source.stable_id, member_name: local.name.clone(), before: read_prefab_field(source, &diff.field)?, after: value, field: diff.field, kind: diff.kind });
        }
    }
    if items.is_empty() { return Err(PrefabApplyError::NoOverrides); }
    let template = upgrade_prefab(template)?;
    validate_scope(&original, &template, &items)?;
    let mut after = before.clone();
    let chosen: HashSet<_> = items.iter().map(|item| (item.source_entity_id, item.field.as_str())).collect();
    for record in &mut after.entities {
        if let Some(link) = &mut record.prefab_link && link.instance_root_id == root_id {
            link.overridden_fields.retain(|key| !chosen.contains(&(link.source_entity_id, key.as_str())));
        }
    }
    let mut staged = PrefabSourceRegistry::default();
    let state = source_state(&target, SCENE_SCHEMA_VERSION);
    for source in &sources { staged.remember(source.clone(), state.clone(), template.clone()); }
    let report = reconcile_selected_prefabs(&mut after, &mut staged, &roots)?;
    if (report.added_entities, report.removed_entities, report.rescued_entities, report.unresolved_instances) != (0, 0, 0, 0) {
        return Err(PrefabApplyError::Unsupported("Prefab membership changed; re-scan the source before applying".into()));
    }
    let impact = sibling_impact(&before, &after, &roots, root_id, &items);
    let mut kept = Vec::new();
    if scope == PrefabApplyScope::Instance {
        kept.push("Root placement and name".into());
        let attachments = before.entities.iter().filter(|record| record.parent_id.is_some_and(|id| live_to_source.contains_key(&id)) && !live_to_source.contains_key(&record.stable_id)).count();
        if attachments > 0 { kept.push(format!("{attachments} attached scene object(s)")); }
    }
    let replacement = ron::ser::to_string_pretty(&template, ron::ser::PrettyConfig::default()).map_err(SceneFormatError::from)?.into_bytes();
    let preview = PrefabApplyPreview { entity, instance_root_id: root_id, scope, source: PrefabSourceRef::from(&target), source_file: target.path.clone(), source_version, instance_name: root.name.clone(), items, kept, impact, revision, replacement };
    Ok(ApplyPlan { preview, target, template, before, after, sources })
}

fn in_scope(scope: &PrefabApplyScope, key: &str) -> bool {
    match scope {
        PrefabApplyScope::Field(field) => field.as_str() == key,
        PrefabApplyScope::Component(component) => within(key, component.as_str()),
        PrefabApplyScope::Instance => true,
    }
}

fn within(key: &str, prefix: &str) -> bool {
    key == prefix || key.strip_prefix(prefix).is_some_and(|suffix| suffix.starts_with('.'))
}

fn remap_selected_references(record: &mut EntityRecord, ids: &HashMap<u64, u64>, field: &str) -> Result<(), PrefabApplyError> {
    let mut unmapped = None;
    map_references(record, |key, id, missing| {
        if !within(key, field) { return Some((id, missing)); }
        if let Some(&source) = ids.get(&id) && (!missing || crate::particle_references::is_slot(key)) { return Some((source, missing)); }
        unmapped = Some(format!("{key}: scene entity {id} has no source member mapping"));
        Some((id, missing))
    });
    if let Some(reason) = unmapped { return Err(PrefabApplyError::Unsupported(format!("{}: {reason}", record.name))); }
    Ok(())
}

fn validate_scope(before: &PrefabAsset, after: &PrefabAsset, items: &[PrefabApplyItem]) -> Result<(), PrefabApplyError> {
    let identity = before.entities.iter().map(|record| (record.stable_id, record.stable_id)).collect();
    for (old, new) in before.entities.iter().zip(&after.entities) {
        let actual = diff_prefab_instance(new, Some(old), &identity)?;
        let expected: Vec<_> = items.iter().filter(|item| item.source_entity_id == old.stable_id).collect();
        if actual.len() != expected.len() || actual.iter().zip(expected).any(|(diff, item)| diff.field != item.field || diff.kind != item.kind) {
            return Err(PrefabApplyError::Unsupported(format!("{}: applying the selection would also change a field outside that scope", old.name)));
        }
    }
    for item in items {
        let record = after.entities.iter().find(|record| record.stable_id == item.source_entity_id).expect("validated source member");
        if read_prefab_field(record, &item.field)? != item.after {
            return Err(PrefabApplyError::Unsupported(format!("{}: {} cannot be stored with the confirmed value", item.member_name, item.field)));
        }
    }
    Ok(())
}

fn sibling_impact(before: &SceneAsset, after: &SceneAsset, roots: &HashSet<u64>, chosen_root: u64, items: &[PrefabApplyItem]) -> PrefabApplyImpact {
    let mut updated = HashSet::new();
    let mut retained = HashSet::new();
    let mut removed = Vec::new();
    for (before, after) in before.entities.iter().zip(&after.entities) {
        let (Some(old), Some(new)) = (&before.prefab_link, &after.prefab_link) else { continue; };
        if old.instance_root_id == chosen_root || !roots.contains(&old.instance_root_id) { continue; }
        if before != after { updated.insert(old.instance_root_id); }
        for item in items.iter().filter(|item| item.source_entity_id == old.source_entity_id) {
            if new.overridden_fields.iter().any(|key| within(item.field.as_str(), key) || within(key, item.field.as_str())) {
                retained.insert(old.instance_root_id);
            }
            if item.kind == PrefabDifferenceKind::RemovedComponent {
                removed.extend(old.overridden_fields.difference(&new.overridden_fields).filter(|key| within(key, item.field.as_str())).map(|key| (before.stable_id, key.clone())));
            }
        }
    }
    PrefabApplyImpact { updated_siblings: updated.len(), siblings_with_retained_overrides: retained.len(), removed_sibling_overrides: removed }
}

fn source_state(target: &PrefabAssetLocation, source_schema_version: u32) -> PrefabSourceState {
    PrefabSourceState::Resolved { resolved_guid: target.guid, resolved_path: target.relative.clone(), source_schema_version }
}

fn file_error(target: &PrefabAssetLocation, source: io::Error) -> PrefabApplyError {
    PrefabApplyError::File { path: target.relative.clone(), source }
}
