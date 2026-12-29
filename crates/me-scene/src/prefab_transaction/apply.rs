//! Preview and conditionally publish one Prefab source update with its live instance patches.

use super::{EntityRecord, SCENE_SCHEMA_VERSION, apply_record_patch, live_ids, node, prepare_map_patch, record_id};
use crate::format::{SceneFormatError, capture_scene};
use crate::prefab_diff::{PrefabDiffError, PrefabDifferenceKind, PrefabFieldId, PrefabFieldValue, diff_prefab_instance, read_prefab_field, reconcile_selected_prefabs, write_raw};
use crate::prefab_instance::nested;
use crate::prefab_instance::{RegisteredPrefabSource, RegisteredPrefabVariant, map_references};
use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantError, PrefabVariantOp};
use crate::{PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SceneAsset, SerializedPrefabLink, upgrade_prefab};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabAssetLocation, PrefabIndexError};
use std::{collections::{BTreeMap, HashMap, HashSet}, io, path::Path};

#[path = "source_edit.rs"]
pub(crate) mod source_edit;
pub(in crate::transaction) use source_edit::{PendingPrefabSourceEdit, PrefabSourceEdit};
use source_edit::{EditSide, SceneFileRevision, SourceRevision, affected_records, linked_roots, publication_lock, refresh_pending};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrefabApplyScope {
    Field(PrefabFieldId),
    Component(PrefabFieldId),
    MeshSection(crate::prefab_diff::PrefabMeshSection),
    Instance,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrefabApplyItem {
    pub source_entity_id: u64,
    pub member_name: String,
    pub field: PrefabFieldId,
    pub kind: PrefabDifferenceKind,
    pub base_value: Option<PrefabFieldValue>,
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

#[derive(Clone, Debug, PartialEq)]
pub struct PrefabApplyPreview {
    entity: Option<Entity>,
    revert_member: Option<u64>,
    instance_root_id: u64,
    scope: PrefabApplyScope,
    source: PrefabSourceRef,
    base: Option<PrefabSourceRef>,
    nested_position: Option<(u64, PrefabSourceRef)>,
    source_version: u32,
    instance_name: String,
    items: Vec<PrefabApplyItem>,
    kept: Vec<String>,
    impact: PrefabApplyImpact,
    affected_instances: Vec<(u64, String)>,
    affected_sources: Vec<PrefabSourceRef>,
    involves_nested_sources: bool,
    side: SourceRevision,
    dependencies: Vec<SourceRevision>,
    records: Vec<EntityRecord>,
    replacement: Vec<u8>,
    scene_file: Option<SceneFileRevision>,
}

impl PrefabApplyPreview {
    pub fn scope(&self) -> &PrefabApplyScope { &self.scope }
    /// The resolved direct source and actual write target.
    pub fn source(&self) -> &PrefabSourceRef { &self.source }
    pub fn base_source(&self) -> &PrefabSourceRef {
        self.base.as_ref().or(self.nested_position.as_ref().map(|(_, child)| child)).unwrap_or(&self.source)
    }
    pub fn nested_position(&self) -> Option<u64> { self.nested_position.as_ref().map(|(position, _)| *position) }
    pub fn is_variant(&self) -> bool { self.base.is_some() }
    pub fn is_variant_revert(&self) -> bool { self.entity.is_none() }
    pub fn affected_instances(&self) -> &[(u64, String)] { &self.affected_instances }
    /// The write target and the linked sources refreshed by this publication.
    pub fn affected_sources(&self) -> &[PrefabSourceRef] { &self.affected_sources }
    pub fn involves_nested_sources(&self) -> bool { self.involves_nested_sources }
    /// Every source revision protected while publishing or replaying the edit.
    pub fn guarded_sources(&self) -> impl Iterator<Item = PrefabSourceRef> + '_ {
        std::iter::once(self.source.clone()).chain(self.dependencies.iter().map(|revision| PrefabSourceRef::from(&revision.location)))
    }

    /// Bind the opened scene's on-disk revision when the editor has a saved scene path.
    pub fn with_scene_file(mut self, path: &Path) -> Result<Self, PrefabApplyError> {
        self.scene_file = Some(SceneFileRevision::read(path)?);
        Ok(self)
    }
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
    #[error("Prefab was saved; re-scan to complete scene reconciliation")]
    PendingRefresh,
    #[error("{0}")]
    Unsupported(String),
    #[error(transparent)]
    Variant(#[from] PrefabVariantError),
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
    edit: PrefabSourceEdit,
}

/// Read disk and prepare the exact change for the confirmation UI. The caller gates Play Mode.
pub fn preview_prefab_apply(world: &mut World, project: &Path, entity: Entity, scope: PrefabApplyScope) -> Result<PrefabApplyPreview, PrefabApplyError> {
    Ok(plan(world, project, Some(entity), None, None, scope)?.preview)
}

/// Preview clearing variant keys. A member is required for Field and Component.
/// Pass no member with Instance scope to revert the whole variant asset.
pub fn preview_prefab_variant_revert(world: &mut World, project: &Path, direct: &PrefabSourceRef, member: Option<u64>, scope: PrefabApplyScope) -> Result<PrefabApplyPreview, PrefabApplyError> {
    Ok(plan(world, project, None, Some(direct), member, scope)?.preview)
}

/// Publish the confirmed source and update live handles. Variant, nested and mesh section edits use the world's TransactionLog.
pub fn commit_prefab_apply(world: &mut World, project: &Path, confirmed: &PrefabApplyPreview) -> Result<usize, PrefabApplyError> {
    let result = commit_prefab_apply_with_refresh(world, project, confirmed, || Ok(()))?;
    if result.refresh_error.is_some() { return Err(PrefabApplyError::PendingRefresh); }
    Ok(result.applied_overrides)
}

pub struct PrefabApplyCommit {
    pub applied_overrides: usize,
    pub refresh_error: Option<String>,
}

/// Confirm a preview from either Apply or variant Revert. The hook runs after the source replacement.
pub fn commit_prefab_apply_with_refresh(
    world: &mut World, project: &Path, confirmed: &PrefabApplyPreview, before_refresh: impl FnOnce() -> Result<(), String>,
) -> Result<PrefabApplyCommit, PrefabApplyError> {
    let _write = publication_lock()?;
    if refresh_pending(world, confirmed) { return Err(PrefabApplyError::PendingRefresh); }
    let mut plan = match plan(world, project, confirmed.entity, Some(&confirmed.source), confirmed.revert_member, confirmed.scope.clone()) {
        Err(PrefabApplyError::NoOverrides | PrefabApplyError::Unresolved(_) | PrefabApplyError::Variant(_) | PrefabApplyError::Format(_) | PrefabApplyError::Index(_)) => return Err(PrefabApplyError::Changed),
        Err(_) if confirmed.involves_nested_sources && PrefabAssetIndex::scan(project).is_ok_and(|index| {
            std::iter::once(&confirmed.side).chain(&confirmed.dependencies).any(|revision| revision.validate(&index).is_err())
        }) => return Err(PrefabApplyError::Changed),
        result => result?,
    };
    plan.preview.scene_file = confirmed.scene_file.clone();
    plan.edit.scene_file = confirmed.scene_file.clone();
    if plan.preview != *confirmed { return Err(PrefabApplyError::Changed); }
    let refresh_error = plan.edit.publish(world, confirmed, before_refresh)?;
    Ok(PrefabApplyCommit { applied_overrides: confirmed.items.len(), refresh_error })
}

/// Finish a previously written Apply or Revert without replacing the file again.
pub fn recover_prefab_source_edit(world: &mut World, confirmed: &PrefabApplyPreview) -> Result<Option<crate::prefab_diff::PrefabReconcileReport>, PrefabApplyError> {
    source_edit::recover(world, confirmed)
}

pub(super) fn pending_source_refs(world: &World) -> HashSet<PrefabSourceRef> {
    source_edit::pending_source_refs(world)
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

#[cfg(not(feature = "ron-format"))]
fn plan(_world: &mut World, _project: &Path, _entity: Option<Entity>, _direct: Option<&PrefabSourceRef>, _revert_member: Option<u64>, _scope: PrefabApplyScope) -> Result<ApplyPlan, PrefabApplyError> {
    Err(PrefabApplyError::Unsupported("RON format disabled in this build".into()))
}

#[cfg(feature = "ron-format")]
fn plan(world: &mut World, project: &Path, entity: Option<Entity>, direct: Option<&PrefabSourceRef>, revert_member: Option<u64>, scope: PrefabApplyScope) -> Result<ApplyPlan, PrefabApplyError> {
    if let PrefabApplyScope::Component(component) = &scope && component.component_key() != Some(component.as_str()) {
        return Err(PrefabApplyError::Unsupported(format!("{component} is not a component key")));
    }
    let (requested, resolved, root_id, selected_id) = if let Some(entity) = entity {
        let (_, selected) = node(world, entity.to_bits()).map_err(|_| PrefabApplyError::Changed)?;
        let resolved = selected.source_state.resolved_source().ok_or_else(|| PrefabApplyError::Unresolved(selected.source.path.clone()))?;
        (selected.source.clone(), resolved, selected.instance_root_id, record_id(world, entity))
    } else {
        let source = direct.expect("Revert has a direct source");
        if revert_member.is_none() && scope != PrefabApplyScope::Instance {
            return Err(PrefabApplyError::Unsupported("Select a Prefab variant member to revert".into()));
        }
        (source.clone(), source.clone(), 0, 0)
    };
    let index = PrefabAssetIndex::scan(project)?;
    let target = index.resolve(resolved.guid.or(requested.guid), &requested.path)?.source.clone();
    if target.guid.is_none() || [requested.guid, resolved.guid].into_iter().flatten().any(|guid| Some(guid) != target.guid) {
        return Err(PrefabApplyError::Unresolved(requested.path));
    }
    let revision = SourceRevision::read(target.clone())?;
    let mut registry = PrefabSourceRegistry::default();
    registry.reload_from_index(index.clone(), |_, _| false);
    let loaded = registry.register(&requested).clone();
    let original = loaded.template.as_ref().ok_or_else(|| PrefabApplyError::Unresolved(format!("{} ({:?})", requested.path, loaded.state)))?;
    let variant = loaded.variant.as_ref();
    let base_revision = if let Some(variant) = variant {
        if variant.source != target || variant.source_revision != revision.bytes { return Err(PrefabApplyError::Changed); }
        Some(SourceRevision { location: variant.base.clone(), bytes: variant.base_revision.clone() })
    } else {
        let prefab = read_prefab_revision(&revision)?;
        if let Some(parent) = &loaded.nested {
            validate_nested_snapshot(&index, parent, prefab)?;
        } else if prefab != *original {
            return Err(PrefabApplyError::Changed);
        }
        None
    };
    let source_version = match &loaded.state {
        PrefabSourceState::Resolved { source_schema_version, .. } => *source_schema_version,
        _ => return Err(PrefabApplyError::Unresolved(requested.path)),
    };

    // Keep provisional IDs of unrelated scene objects out of the live world until a normal save.
    let before = capture_scene(world, String::new(), record_id);
    if before.entities.iter().map(|record| record.stable_id).collect::<HashSet<_>>().len() != before.entities.len() {
        return Err(PrefabApplyError::Unsupported("Scene record IDs are ambiguous; save the scene before applying".into()));
    }

    let mut nested_position = None;
    let (mut items, kept, replacement, next) = if entity.is_some() {
        if scope == PrefabApplyScope::Instance && let Some(nested) = &loaded.nested {
            let blocked = before.entities.iter().any(|record| record.prefab_link.as_ref().is_some_and(|link| {
                link.instance_root_id == root_id && nested.position_of(link.source_entity_id).is_some()
                    && link.overridden_fields.iter().any(|key| in_scope(&scope, key))
            }));
            if blocked {
                return Err(PrefabApplyError::Unsupported("Apply nested Prefab overrides on a single member by component or field".into()));
            }
        }
        let (items, kept, template) = project_instance_apply(&before, root_id, selected_id, &scope, original)?;
        let (replacement, next) = if let Some(variant) = variant {
            let mut document = write_variant_fields(&variant.document, &variant.base_template, &items)?;
            let replacement = document.to_ron_for_save()?.into_bytes();
            let next = materialized_entry(variant, document, &variant.base_template, Some(&replacement), None)?;
            validate_scope(original, next.template.as_ref().expect("prepared variant template"), &items)?;
            (replacement, next)
        } else if let Some(parent) = &loaded.nested {
            let mut authored = parent.authored.clone();
            let mut initialized = HashSet::new();
            let ids = original.entities.iter().map(|record| (record.stable_id, record.stable_id)).collect();
            for item in &items {
                let member = authored.entities.iter_mut().find(|record| record.stable_id == item.source_entity_id).expect("source member");
                if let Some(position) = parent.position_of(item.source_entity_id) {
                    let inherited = parent.inherited_member(item.source_entity_id).expect("resolved nested member");
                    let original_member = original.entities.iter().find(|record| record.stable_id == item.source_entity_id).expect("source member");
                    if item.field.is_root_placement(position.root_id == item.source_entity_id) {
                        return Err(PrefabApplyError::Unsupported("Nested position is locked in the scene".into()));
                    }
                    if initialized.insert(item.source_entity_id) { member.clone_from(original_member); }
                    nested::edit_member(member, inherited, &ids, &item.field, item.after.as_ref())?;
                    nested_position = Some((position.root_id, position.child.clone()));
                } else if initialized.insert(item.source_entity_id) {
                    member.clone_from(template.entities.iter().find(|record| record.stable_id == item.source_entity_id).expect("source member"));
                }
            }
            let (info, template) = nested::materialize(&index, &parent.parent, authored, None)
                .map_err(|issue| PrefabApplyError::Unsupported(issue.to_string()))?;
            if info.dependencies != parent.dependencies { return Err(PrefabApplyError::Changed); }
            validate_scope(original, &template, &items)?;
            let bytes = ron::ser::to_string_pretty(&info.authored, ron::ser::PrettyConfig::default()).map_err(SceneFormatError::from)?.into_bytes();
            (bytes, RegisteredPrefabSource { state: source_state(&target, SCENE_SCHEMA_VERSION), template: Some(template), variant: None, variant_issue: None, nested: Some(info), nested_issue: None })
        } else {
            let bytes = ron::ser::to_string_pretty(&template, ron::ser::PrettyConfig::default()).map_err(SceneFormatError::from)?.into_bytes();
            (bytes, RegisteredPrefabSource { state: source_state(&target, SCENE_SCHEMA_VERSION), template: Some(template), variant: None, variant_issue: None, nested: None, nested_issue: None })
        };
        (items, kept, replacement, next)
    } else {
        let variant = variant.ok_or_else(|| PrefabApplyError::Unsupported("Select a Prefab variant asset to revert".into()))?;
        let (items, mut document) = revert_variant_fields(variant, original, revert_member, &scope)?;
        let replacement = document.to_ron_for_save()?.into_bytes();
        let next = materialized_entry(variant, document, &variant.base_template, Some(&replacement), None)?;
        (items, Vec::new(), replacement, next)
    };
    if revision.bytes.0 == replacement { return Err(PrefabApplyError::NoOverrides); }
    if let Some(variant) = variant {
        for item in &mut items {
            item.base_value = variant.base_template.entities.iter().find(|record| record.stable_id == item.source_entity_id)
                .map(|record| read_prefab_field(record, &item.field)).transpose()?.flatten();
        }
    }

    if nested_position.is_some() {
        for item in &mut items {
            let inherited = loaded.nested.as_ref().and_then(|nested| nested.inherited_member(item.source_entity_id)).expect("nested field baseline");
            item.base_value = read_prefab_field(inherited, &item.field)?;
        }
    }

    let mut locations = vec![target.clone()];
    let mut dependencies = BTreeMap::new();
    if let Some(base) = base_revision { dependencies.insert(base.location.relative.clone(), base); }
    if let Some(nested) = &loaded.nested {
        for (location, bytes) in nested.dependencies.values() { add_dependency(&mut dependencies, location, bytes)?; }
    }
    let new_revision = (replacement.clone(), revision.bytes.1.clone());
    let target_source = PrefabSourceRef::from(&target);
    let mut entries = HashMap::from([(target.clone().relative, (loaded.clone(), next))]);
    let mut links: Vec<_> = before.entities.iter().filter_map(|record| record.prefab_link.as_ref().map(|link| link.source.clone())).collect();
    links.push(target_source.clone());
    me_base::sort::sort_unstable_by(&mut links, |left, right| left.path.cmp(&right.path).then_with(|| left.guid.cmp(&right.guid)));
    links.dedup();
    let mut old_entries = Vec::new();
    let mut new_entries = Vec::new();
    for link in links {
        let Ok(found) = index.resolve(link.guid, &link.path) else { continue; };
        let location = found.source;
        if link.guid.is_some_and(|guid| Some(guid) != location.guid) { continue; }
        if !entries.contains_key(&location.relative) && variant.is_none() {
            let child = registry.register(&link).clone();
            if let Some(parent) = &child.nested {
                let Some((previous_location, previous_bytes)) = parent.dependencies.get(&target.relative) else { continue; };
                if previous_location != &target || previous_bytes != &revision.bytes { return Err(PrefabApplyError::Changed); }
                let ancestor = SourceRevision::read_dependency(location.clone())?;
                validate_nested_snapshot(&index, parent, read_prefab_revision(&ancestor)?)?;
                let next = &entries[&target.relative].1;
                let base = next.nested.as_ref().map(|nested| &nested.authored).or(next.template.as_ref()).expect("prepared child");
                let (info, template) = nested::materialize(&index, &parent.parent, parent.authored.clone(), Some((&target, base, &new_revision)))
                    .map_err(|issue| PrefabApplyError::Unsupported(issue.to_string()))?;
                if info.dependencies.len() != parent.dependencies.len() || info.dependencies.get(&target.relative).is_none_or(|(location, bytes)| location != &target || bytes != &new_revision) {
                    return Err(PrefabApplyError::Changed);
                }
                for (name, (dependency, bytes)) in &parent.dependencies {
                    if name == &target.relative { continue; }
                    if info.dependencies.get(name).is_none_or(|(location, current)| location != dependency || current != bytes) { return Err(PrefabApplyError::Changed); }
                    add_dependency(&mut dependencies, dependency, bytes)?;
                }
                add_dependency(&mut dependencies, &ancestor.location, &ancestor.bytes)?;
                locations.push(location.clone());
                let updated = RegisteredPrefabSource { state: child.state.clone(), template: Some(template), variant: None, variant_issue: None, nested: Some(info), nested_issue: None };
                entries.insert(location.relative.clone(), (child, updated));
            } else if let Some(info) = &child.variant {
                if info.base != target { continue; }
                if info.base_revision != revision.bytes || info.source != *location { return Err(PrefabApplyError::Changed); }
                let base = entries[&target.relative].1.template.as_ref().expect("prepared base template");
                let updated = materialized_entry(info, info.document.clone(), base, None, Some(&replacement))?;
                add_dependency(&mut dependencies, location, &info.source_revision)?;
                locations.push(location.clone());
                entries.insert(location.relative.clone(), (child, updated));
            }
        }
        if let Some((old, new)) = entries.get(&location.relative) {
            old_entries.push((link.clone(), old.clone()));
            new_entries.push((link, new.clone()));
        }
    }
    let dependencies: Vec<_> = dependencies.into_values().collect();
    let roots = linked_roots(&before, &index, &locations);
    if entity.is_some() && !roots.contains(&root_id) { return Err(PrefabApplyError::Changed); }
    // A sibling may have explicitly overridden a field to the value now being published.
    // Keep that local intent even if the new template happens to match it.
    let involves_nested_sources = new_entries.iter().any(|(_, entry)| entry.nested.is_some());
    let preserve_sibling_keys = involves_nested_sources || matches!(scope, PrefabApplyScope::MeshSection(_));
    let (after, impact) = reconcile_plan(&before, &roots, root_id, &items, &new_entries, &target_source, preserve_sibling_keys)?;
    let records = affected_records(&before, &roots);
    let affected_instances = records.iter().filter(|record| roots.contains(&record.stable_id)).map(|record| (record.stable_id, record.name.clone())).collect();
    let instance_name = records.iter().find(|record| record.stable_id == root_id).map_or_else(|| original.name.clone(), |record| record.name.clone());
    let preview = PrefabApplyPreview { entity, revert_member, instance_root_id: root_id, scope, source: target_source,
        base: variant.map(|info| PrefabSourceRef::from(&info.base)), nested_position, source_version, instance_name, items, kept, impact, affected_instances,
        affected_sources: locations.iter().map(PrefabSourceRef::from).collect(), involves_nested_sources,
        side: revision.clone(), dependencies: dependencies.clone(), records: records.clone(), replacement: replacement.clone(), scene_file: None };
    let edit = PrefabSourceEdit { project: project.to_owned(), dependencies, scene_file: None, locations,
        before: EditSide { source: revision.clone(), records, entries: old_entries },
        after: EditSide { source: SourceRevision { location: target, bytes: new_revision }, records: affected_records(&after, &roots), entries: new_entries },
    };
    Ok(ApplyPlan { preview, edit })
}

#[cfg(feature = "ron-format")]
fn read_prefab_revision(revision: &SourceRevision) -> Result<PrefabAsset, PrefabApplyError> {
    let text = std::str::from_utf8(&revision.bytes.0).map_err(|error| file_error(&revision.location, io::Error::new(io::ErrorKind::InvalidData, error)))?;
    let prefab = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(SceneFormatError::from)?;
    Ok(upgrade_prefab(prefab)?)
}

#[cfg(feature = "ron-format")]
fn validate_nested_snapshot(index: &PrefabAssetIndex, parent: &nested::RegisteredNestedPrefab, prefab: PrefabAsset) -> Result<(), PrefabApplyError> {
    // Legacy links gain override keys when their children first resolve.
    if prefab != parent.authored && !nested::materialize(index, &parent.parent, prefab, None)
        .is_ok_and(|(disk, _)| disk.authored == parent.authored && disk.dependencies == parent.dependencies) {
        return Err(PrefabApplyError::Changed);
    }
    Ok(())
}

#[cfg(feature = "ron-format")]
fn add_dependency(dependencies: &mut BTreeMap<String, SourceRevision>, location: &PrefabAssetLocation, bytes: &nested::Revision) -> Result<(), PrefabApplyError> {
    if let Some(previous) = dependencies.get(&location.relative) {
        if &previous.location != location || &previous.bytes != bytes { return Err(PrefabApplyError::Changed); }
    } else {
        dependencies.insert(location.relative.clone(), SourceRevision { location: location.clone(), bytes: bytes.clone() });
    }
    Ok(())
}

fn project_instance_apply(before: &SceneAsset, root_id: u64, selected_id: u64, scope: &PrefabApplyScope, original: &PrefabAsset) -> Result<(Vec<PrefabApplyItem>, Vec<String>, PrefabAsset), PrefabApplyError> {
    let members: HashMap<_, _> = before.entities.iter().filter_map(|record| {
        let link = record.prefab_link.as_ref().filter(|link| link.instance_root_id == root_id)?;
        Some((link.source_entity_id, record))
    }).collect();
    let source_to_live: HashMap<_, _> = members.iter().map(|(&source, record)| (source, record.stable_id)).collect();
    let live_to_source: HashMap<_, _> = source_to_live.iter().map(|(&source, &live)| (live, source)).collect();
    members.get(&original.entities[0].stable_id).filter(|record| record.stable_id == root_id).ok_or(PrefabApplyError::Changed)?;
    let mut template = original.clone();
    let mut items = Vec::new();
    for (source, next) in original.entities.iter().zip(&mut template.entities) {
        let local = members.get(&source.stable_id).ok_or(PrefabApplyError::Changed)?;
        if *scope != PrefabApplyScope::Instance && local.stable_id != selected_id { continue; }
        let keys = &local.prefab_link.as_ref().expect("grouped member").overridden_fields;
        if matches!(scope, PrefabApplyScope::MeshSection(crate::prefab_diff::PrefabMeshSection::Filter))
            && (source.skinned_mesh_3d.is_some() || local.skinned_mesh_3d.is_some()) {
            return Err(PrefabApplyError::Unsupported("Change the skinned mesh source instead".into()));
        }
        if matches!(scope, PrefabApplyScope::MeshSection(_)) && keys.contains("mesh") {
            return Err(PrefabApplyError::Unsupported("Apply mesh presence as a whole component".into()));
        }
        // Reject a stored unknown key in the chosen scope, even if the diff registry cannot describe it.
        for key in keys.iter().filter(|key| in_scope(scope, key)) { key.parse::<PrefabFieldId>()?; }
        for diff in diff_prefab_instance(local, Some(source), &source_to_live)? {
            let key = diff.field.as_str();
            if diff.is_root_placement || (local.stable_id == root_id && key == "name") || !keys.contains(key) || !in_scope(scope, key) { continue; }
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
            let before = read_prefab_field(source, &diff.field)?;
            items.push(PrefabApplyItem { source_entity_id: source.stable_id, member_name: local.name.clone(), base_value: before.clone(), before, after: value, field: diff.field, kind: diff.kind });
        }
    }
    if items.is_empty() { return Err(PrefabApplyError::NoOverrides); }
    let template = upgrade_prefab(template)?;
    validate_scope(original, &template, &items)?;
    let mut kept = Vec::new();
    if *scope == PrefabApplyScope::Instance {
        kept.push("Root placement and name".into());
        let attachments = before.entities.iter().filter(|record| record.parent_id.is_some_and(|id| live_to_source.contains_key(&id)) && !live_to_source.contains_key(&record.stable_id)).count();
        if attachments > 0 { kept.push(format!("{attachments} attached scene object(s)")); }
    }
    Ok((items, kept, template))
}

fn reconcile_plan(before: &SceneAsset, roots: &HashSet<u64>, root_id: u64, items: &[PrefabApplyItem], entries: &[(PrefabSourceRef, RegisteredPrefabSource)], target: &PrefabSourceRef, preserve_sibling_keys: bool) -> Result<(SceneAsset, PrefabApplyImpact), PrefabApplyError> {
    let mut after = before.clone();
    let chosen: HashSet<_> = items.iter().map(|item| (item.source_entity_id, item.field.as_str())).collect();
    for record in &mut after.entities {
        if let Some(link) = &mut record.prefab_link && link.instance_root_id == root_id {
            link.overridden_fields.retain(|key| !chosen.contains(&(link.source_entity_id, key.as_str())));
        }
    }
    let mut staged = PrefabSourceRegistry::default();
    for (source, entry) in entries {
        staged.remember_entry(source.clone(), entry.clone());
    }
    let item_member = |link: &SerializedPrefabLink| {
        let entry = staged.get(&link.source)?;
        let Some(nested) = entry.nested.as_ref().filter(|nested| &nested.parent != target) else { return Some(link.source_entity_id); };
        nested.ancestry(link.source_entity_id).into_iter().find(|hop| &hop.child == target).map(|hop| hop.child_member)
    };
    let item_members: HashMap<_, _> = before.entities.iter().filter_map(|record| Some((record.stable_id, item_member(record.prefab_link.as_ref()?)?))).collect();
    let report = reconcile_selected_prefabs(&mut after, &mut staged, roots)?;
    if (report.added_entities, report.removed_entities, report.rescued_entities, report.unresolved_instances) != (0, 0, 0, 0) {
        return Err(PrefabApplyError::Unsupported("Prefab membership changed; re-scan the source before applying".into()));
    }
    if preserve_sibling_keys {
        let previous: HashMap<_, _> = before.entities.iter().filter_map(|record| record.prefab_link.as_ref().map(|link| (record.stable_id, link))).collect();
        for record in &mut after.entities {
            if let Some(link) = &mut record.prefab_link && link.instance_root_id != root_id
                && roots.contains(&link.instance_root_id) && let Some(old) = previous.get(&record.stable_id) && let Some(&member) = item_members.get(&record.stable_id)
            {
                link.overridden_fields.extend(old.overridden_fields.iter().filter(|key| chosen.contains(&(member, key.as_str()))).cloned());
            }
        }
    }
    let impact = sibling_impact(before, &after, roots, root_id, items, &item_members);
    Ok((after, impact))
}

fn materialized_entry(previous: &RegisteredPrefabVariant, document: PrefabVariantDocument, base: &PrefabAsset, source_bytes: Option<&[u8]>, base_bytes: Option<&[u8]>) -> Result<RegisteredPrefabSource, PrefabApplyError> {
    let mut variant = previous.clone();
    let materialized = document.materialize(base)?;
    variant.document = document;
    variant.base_template = base.clone();
    variant.effective_keys = materialized.effective_keys;
    variant.dormant_keys = materialized.dormant_keys;
    variant.orphan_keys = materialized.orphan_keys;
    if let Some(bytes) = source_bytes { variant.source_revision.0 = bytes.to_vec(); }
    if let Some(bytes) = base_bytes { variant.base_revision.0 = bytes.to_vec(); }
    Ok(RegisteredPrefabSource { state: source_state(&variant.source, variant.document.schema_version), template: Some(materialized.template), variant: Some(variant), variant_issue: None, nested: None, nested_issue: None })
}

fn write_variant_fields(document: &PrefabVariantDocument, base: &PrefabAsset, items: &[PrefabApplyItem]) -> Result<PrefabVariantDocument, PrefabApplyError> {
    let mut document = document.clone();
    for patch in &mut document.patches {
        patch.fields.retain(|field| !items.iter().any(|item| item.source_entity_id == patch.source_entity_id
            && (item.field.as_str() == field.key || item.kind != PrefabDifferenceKind::Field && within(&field.key, item.field.as_str()))));
    }
    // Keep authored keys outside the selection, even if the base now has the same value.
    let inherited = document.materialize(base)?.template;
    for item in items {
        let key = item.field.as_str();
        let base_record = base.entities.iter().find(|record| record.stable_id == item.source_entity_id).ok_or(PrefabApplyError::Changed)?;
        let inherited_record = inherited.entities.iter().find(|record| record.stable_id == item.source_entity_id).ok_or(PrefabApplyError::Changed)?;
        let upstream = read_prefab_field(inherited_record, &item.field)?;
        if item.after == upstream { continue; }
        let base_value = read_prefab_field(base_record, &item.field)?;
        if item.after == base_value && let Some(host) = item.field.component_key().filter(|host| *host != key)
            && let Some(field) = document.patches.iter_mut().find(|patch| patch.source_entity_id == item.source_entity_id)
                .and_then(|patch| patch.fields.iter_mut().find(|field| field.key == host))
            && let PrefabVariantOp::Set(raw) = &field.op {
            // Edit only the selected field inside an authored component payload.
            let mut payload = base_record.clone();
            let component = PrefabFieldValue::from_variant_ron(raw);
            write_raw(&mut payload, host, Some(&component))?;
            write_raw(&mut payload, key, item.after.as_ref())?;
            let value = read_prefab_field(&payload, &host.parse()?)?.ok_or(PrefabApplyError::Changed)?;
            field.op = PrefabVariantOp::set(&value)?;
            continue;
        }
        let op = match &item.after {
            Some(value) => PrefabVariantOp::set(value)?,
            None => PrefabVariantOp::Remove,
        };
        document.set_patch(item.source_entity_id, &item.field, Some(op))?;
    }
    document.patches.retain(|patch| !patch.fields.is_empty());
    Ok(document)
}

fn revert_variant_fields(variant: &RegisteredPrefabVariant, original: &PrefabAsset, member: Option<u64>, scope: &PrefabApplyScope) -> Result<(Vec<PrefabApplyItem>, PrefabVariantDocument), PrefabApplyError> {
    let mut document = variant.document.clone();
    for patch in &mut document.patches {
        if member.is_none_or(|id| id == patch.source_entity_id) { patch.fields.retain(|field| !in_scope(scope, &field.key)); }
    }
    document.patches.retain(|patch| !patch.fields.is_empty());
    let mut items = Vec::new();
    let after = document.materialize(&variant.base_template)?.template;
    for patch in &variant.document.patches {
        if member.is_some_and(|id| id != patch.source_entity_id) { continue; }
        let old = original.entities.iter().find(|record| record.stable_id == patch.source_entity_id);
        let new = after.entities.iter().find(|record| record.stable_id == patch.source_entity_id);
        for field in patch.fields.iter().filter(|field| in_scope(scope, &field.key)) {
            let key: PrefabFieldId = field.key.parse()?;
            if matches!(scope, PrefabApplyScope::Field(_)) && key.component_key() == Some(key.as_str()) {
                return Err(PrefabApplyError::Unsupported(format!("{key} must be reverted as a component")));
            }
            let before = old.map(|record| read_prefab_field(record, &key)).transpose()?.flatten();
            let after = new.map(|record| read_prefab_field(record, &key)).transpose()?.flatten();
            let kind = match (key.component_key() == Some(key.as_str()), before.is_some(), after.is_some()) {
                (true, false, true) => PrefabDifferenceKind::AddedComponent,
                (true, true, false) => PrefabDifferenceKind::RemovedComponent,
                _ => PrefabDifferenceKind::Field,
            };
            let member_name = old.map_or_else(|| format!("Member {}", patch.source_entity_id), |record| record.name.clone());
            items.push(PrefabApplyItem { source_entity_id: patch.source_entity_id, member_name, field: key, kind, base_value: None, before, after });
        }
    }
    if items.is_empty() { return Err(PrefabApplyError::NoOverrides); }
    Ok((items, document))
}


fn in_scope(scope: &PrefabApplyScope, key: &str) -> bool {
    if crate::prefab_diff::is_override_metadata(key) { return false; }
    match scope {
        PrefabApplyScope::Field(field) => field.as_str() == key,
        PrefabApplyScope::Component(component) => crate::prefab_diff::in_component_scope(key, component.as_str()),
        PrefabApplyScope::MeshSection(section) => section.fields().contains(&key),
        PrefabApplyScope::Instance => true,
    }
}

fn within(key: &str, prefix: &str) -> bool {
    key == prefix || key.strip_prefix(prefix).is_some_and(|suffix| suffix.starts_with('.'))
}

fn remap_selected_references(record: &mut EntityRecord, ids: &HashMap<u64, u64>, field: &str) -> Result<(), PrefabApplyError> {
    let mut unmapped = None;
    map_references(record, |key, id, missing| {
        if !within(key, field) || missing && matches!(key, "sprite_ik_2d.solvers" | crate::format::lod_group::LEVELS | crate::format::composite_2d::GROUP_FIELD) { return Some((id, missing)); }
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
        crate::prefab_diff::validate_physics(old, new)?;
        crate::prefab_diff::validate_authored_changes(old, new)?;
        crate::prefab_diff::nav_agent::validate(old.nav_agent_3d, new.nav_agent_3d)?;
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

fn sibling_impact(before: &SceneAsset, after: &SceneAsset, roots: &HashSet<u64>, chosen_root: u64, items: &[PrefabApplyItem], item_members: &HashMap<u64, u64>) -> PrefabApplyImpact {
    let mut updated = HashSet::new();
    let mut retained = HashSet::new();
    let mut removed = Vec::new();
    for (before, after) in before.entities.iter().zip(&after.entities) {
        let (Some(old), Some(new)) = (&before.prefab_link, &after.prefab_link) else { continue; };
        if old.instance_root_id == chosen_root || !roots.contains(&old.instance_root_id) { continue; }
        if before != after { updated.insert(old.instance_root_id); }
        let Some(member) = item_members.get(&before.stable_id) else { continue; };
        for item in items.iter().filter(|item| &item.source_entity_id == member) {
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
