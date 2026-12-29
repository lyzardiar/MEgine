use super::{PrefabApplyError, PrefabApplyPreview, apply_record_patch, capture_scene, file_error, live_ids, prepare_map_patch, record_id};
use crate::{EntityRecord, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SceneAsset, prefab_diff::PrefabReconcileReport, prefab_instance::RegisteredPrefabSource, transaction::TransactionLog};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabAssetLocation};
use std::{collections::{HashMap, HashSet}, io, path::{Path, PathBuf}, sync::{Mutex, MutexGuard}};

type Revision = (Vec<u8>, Vec<u8>);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SourceRevision {
    pub(super) location: PrefabAssetLocation,
    pub(super) bytes: Revision,
}

impl SourceRevision {
    pub(super) fn read(location: PrefabAssetLocation) -> Result<Self, PrefabApplyError> {
        let bytes = location.read_for_apply().map_err(|error| file_error(&location, error))?;
        Ok(Self { location, bytes })
    }

    pub(super) fn read_dependency(location: PrefabAssetLocation) -> Result<Self, PrefabApplyError> {
        let bytes = location.read_revision().map_err(|_| PrefabApplyError::Changed)?;
        Ok(Self { location, bytes })
    }

    pub(super) fn validate(&self, index: &PrefabAssetIndex) -> Result<(), PrefabApplyError> {
        let current = index.resolve_strict(self.location.guid, &self.location.relative).map_err(|_| PrefabApplyError::Changed)?;
        if current != &self.location || self.location.read_revision().ok().as_ref() != Some(&self.bytes) {
            return Err(PrefabApplyError::Changed);
        }
        Ok(())
    }

    fn replace(&self, next: &Self, recheck: impl FnOnce() -> io::Result<()>) -> Result<(), PrefabApplyError> {
        self.location.replace_for_apply_checked(&self.bytes, &next.bytes.0, recheck).map_err(|source| {
            if source.kind() == io::ErrorKind::AlreadyExists { PrefabApplyError::Changed }
            else { file_error(&self.location, source) }
        })
    }
}

/// In-process serialization covers dependency validation through the target's atomic replacement.
pub(crate) fn publication_lock() -> Result<MutexGuard<'static, ()>, PrefabApplyError> {
    static WRITES: Mutex<()> = Mutex::new(());
    WRITES.lock().map_err(|_| PrefabApplyError::Unsupported("Prefab publication lock is poisoned".into()))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SceneFileRevision {
    pub(super) path: PathBuf,
    bytes: Vec<u8>,
}

impl SceneFileRevision {
    pub(super) fn read(path: &Path) -> Result<Self, PrefabApplyError> {
        let bytes = std::fs::read(path).map_err(|source| PrefabApplyError::File { path: path.display().to_string(), source })?;
        Ok(Self { path: path.to_owned(), bytes })
    }

    fn validate(&self) -> Result<(), PrefabApplyError> {
        if std::fs::read(&self.path).ok().as_ref() != Some(&self.bytes) { return Err(PrefabApplyError::Changed); }
        Ok(())
    }
}

/// Capture all members of the selected instances and the external objects parented to them.
pub(super) fn affected_records(scene: &SceneAsset, roots: &HashSet<u64>) -> Vec<EntityRecord> {
    let mut members: HashSet<_> = scene.entities.iter().filter_map(|record| {
        record.prefab_link.as_ref().filter(|link| roots.contains(&link.instance_root_id)).map(|_| record.stable_id)
    }).collect();
    let mut children: HashMap<_, Vec<_>> = HashMap::new();
    for record in &scene.entities {
        if let Some(parent) = record.parent_id { children.entry(parent).or_default().push(record.stable_id); }
    }
    let mut queue: Vec<_> = members.iter().copied().collect();
    while let Some(id) = queue.pop() {
        for &child in children.get(&id).into_iter().flatten() {
            if members.insert(child) { queue.push(child); }
        }
    }
    let mut records: Vec<_> = scene.entities.iter().filter(|record| members.contains(&record.stable_id)).cloned().collect();
    for record in &mut records {
        if let Some(binding) = &mut record.collider_material_3d { binding.resolved = None; }
    }
    me_base::sort::sort_unstable_by_key(&mut records, |record| record.stable_id);
    records
}

pub(super) fn linked_roots(scene: &SceneAsset, index: &PrefabAssetIndex, locations: &[PrefabAssetLocation]) -> HashSet<u64> {
    scene.entities.iter().filter_map(|record| {
        let link = record.prefab_link.as_ref().filter(|link| link.instance_root_id == record.stable_id)?;
        let location = index.resolve(link.source.guid, &link.source.path).ok()?.source;
        (link.source.guid.is_none_or(|guid| Some(guid) == location.guid) && locations.contains(location)).then_some(link.instance_root_id)
    }).collect()
}

#[derive(Clone, Debug)]
pub(super) struct EditSide {
    pub(super) source: SourceRevision,
    pub(super) records: Vec<EntityRecord>,
    pub(super) entries: Vec<(PrefabSourceRef, RegisteredPrefabSource)>,
}

#[derive(Clone, Debug)]
pub(in crate::transaction) struct PrefabSourceEdit {
    pub(super) project: PathBuf,
    pub(super) dependencies: Vec<SourceRevision>,
    pub(super) scene_file: Option<SceneFileRevision>,
    pub(super) locations: Vec<PrefabAssetLocation>,
    pub(super) before: EditSide,
    pub(super) after: EditSide,
}

impl PrefabSourceEdit {
    fn references(&self, source: &PrefabAssetLocation) -> bool {
        self.locations.contains(source) || self.dependencies.iter().any(|dependency| &dependency.location == source)
    }

    fn validate_disk(&self, source: &SourceRevision) -> Result<PrefabAssetIndex, PrefabApplyError> {
        let index = PrefabAssetIndex::scan(&self.project).map_err(|_| PrefabApplyError::Changed)?;
        if let Some(scene_file) = &self.scene_file { scene_file.validate()?; }
        for dependency in &self.dependencies { dependency.validate(&index)?; }
        source.validate(&index)?;
        Ok(index)
    }

    fn apply(&self, world: &mut World, forward: bool, write: bool, replay: bool, refresh: impl FnOnce() -> Result<(), String>) -> Result<Result<PrefabReconcileReport, String>, PrefabApplyError> {
        let (from, to) = if forward { (&self.before, &self.after) } else { (&self.after, &self.before) };
        let index = self.validate_disk(if write { &from.source } else { &to.source })?;
        let scene = capture_scene(world, String::new(), record_id);
        let roots = linked_roots(&scene, &index, &self.locations);
        if affected_records(&scene, &roots) != from.records { return Err(PrefabApplyError::Changed); }
        let ids = live_ids(world);
        if ids.len() != scene.entities.len() { return Err(PrefabApplyError::Changed); }
        let mut patches = Vec::new();
        for (old, new) in from.records.iter().zip(&to.records) {
            if old == new { continue; }
            let entity = *ids.get(&old.stable_id).ok_or(PrefabApplyError::Changed)?;
            patches.push((entity, old, new, prepare_map_patch(world, entity, old, new)?));
        }
        if write {
            from.source.replace(&to.source, || self.validate_disk(&from.source).map(|_| ())
                .map_err(|error| io::Error::new(io::ErrorKind::AlreadyExists, error)))?;
        }
        if let Err(error) = refresh() { return Ok(Err(error)); }

        let mut registry = world.get_resource::<PrefabSourceRegistry>().cloned().unwrap_or_default();
        if registry.project_root() != index.project_root() { registry.reload_from_index(index, |_, _| true); }
        if let Err(error) = refresh_registered_sources(&self.project, &mut registry, &to.entries) {
            if !replay { return Ok(Err(error)); }
            // The file is already committed. Keep scene replay exact even if the asset index
            // becomes unreadable during publication. The next source scan restores provenance.
            tracing::warn!(%error, "Prefab history replay completed with source refresh deferred");
            for (source, entry) in &to.entries { remember_template(&mut registry, source, entry); }
        }
        world.insert_resource(registry);
        let mut report = PrefabReconcileReport { resolved_instances: roots.len(), ..Default::default() };
        for (entity, old, new, patch) in patches {
            report.has_link_change |= old.prefab_link != new.prefab_link;
            report.has_effective_change |= without_link(old.clone()) != without_link(new.clone());
            apply_record_patch(world, entity, old, new, &ids, patch);
        }
        let entries: HashMap<_, _> = to.entries.iter().map(|(source, entry)| (source, &entry.state)).collect();
        for mut node in world.query::<&mut PrefabInstanceNode>().iter_mut(world) {
            if let Some(&state) = entries.get(&node.source) && node.source_state != *state { node.source_state.clone_from(state); }
        }
        Ok(Ok(report))
    }

    pub(in crate::transaction) fn replay(&self, world: &mut World, forward: bool) -> Result<(), PrefabApplyError> {
        let _write = publication_lock()?;
        self.apply(world, forward, true, true, || Ok(()))?.map(|_| ()).map_err(PrefabApplyError::Unsupported)
    }

    pub(super) fn publish(self, world: &mut World, confirmed: &PrefabApplyPreview, refresh: impl FnOnce() -> Result<(), String>) -> Result<Option<String>, PrefabApplyError> {
        match self.apply(world, true, true, false, refresh)? {
            Ok(_) => {
                self.record(world, confirmed);
                Ok(None)
            }
            Err(error) => {
                let log = world.get_resource_or_insert_with(TransactionLog::default).into_inner();
                log.pending_prefab_source_edits.push(PendingPrefabSourceEdit { confirmed: confirmed.clone(), edit: self });
                Ok(Some(error))
            }
        }
    }

    fn record(self, world: &mut World, confirmed: &PrefabApplyPreview) {
        let label = if confirmed.nested_position().is_some() { "Apply Nested Prefab Field" }
            else if confirmed.is_variant() {
                if confirmed.entity.is_some() { "Apply Prefab Variant Overrides" } else { "Revert Prefab Variant Overrides" }
            } else if matches!(confirmed.scope(), super::PrefabApplyScope::MeshSection(_)) { "Apply Prefab Mesh Section" }
            else if confirmed.involves_nested_sources() { "Apply Prefab Overrides" }
            else { return };
        world.get_resource_or_insert_with(TransactionLog::default).record_prefab_source_edit(label.into(), self);
    }
}

fn refresh_registered_sources(project: &Path, registry: &mut PrefabSourceRegistry, entries: &[(PrefabSourceRef, RegisteredPrefabSource)]) -> Result<(), String> {
    if entries.iter().all(|(_, entry)| entry.variant.is_none() && entry.nested.is_none()) {
        for (source, entry) in entries { remember_template(registry, source, entry); }
        return Ok(());
    }

    let affected: HashSet<_> = entries.iter().map(|(source, _)| source).collect();
    registry.reload_preserving(project, |source, _| !affected.contains(source)).map_err(|error| error.to_string())?;
    for (source, expected) in entries {
        let current = registry.register(source);
        let revisions_match = match (&current.variant, &expected.variant) {
            (None, None) => true,
            (Some(current), Some(expected)) => current.source_revision == expected.source_revision && current.base_revision == expected.base_revision,
            _ => false,
        };
        let nested_match = match (&current.nested, &expected.nested) {
            (None, None) => true,
            (Some(current), Some(expected)) => current.authored == expected.authored && current.dependencies == expected.dependencies,
            _ => false,
        };
        if !revisions_match || !nested_match || current.state != expected.state || current.template != expected.template {
            return Err(format!("{} changed during Prefab refresh", source.path));
        }
    }
    Ok(())
}

fn remember_template(registry: &mut PrefabSourceRegistry, source: &PrefabSourceRef, entry: &RegisteredPrefabSource) {
    registry.remember_entry(source.clone(), entry.clone());
}

fn without_link(mut record: EntityRecord) -> EntityRecord {
    record.prefab_link = None;
    record.prefab_audio_tracked = false;
    record
}

pub(in crate::transaction) struct PendingPrefabSourceEdit {
    confirmed: PrefabApplyPreview,
    edit: PrefabSourceEdit,
}

impl PendingPrefabSourceEdit {
    pub(in crate::transaction) fn conflicts_with(&self, edit: &PrefabSourceEdit) -> bool {
        self.edit.references(&edit.before.source.location) || edit.references(&self.edit.before.source.location)
    }

    fn conflicts_with_preview(&self, preview: &PrefabApplyPreview) -> bool {
        let target = &self.edit.before.source.location;
        self.edit.references(&preview.side.location) || preview.dependencies.iter().any(|dependency| &dependency.location == target)
    }
}

pub(super) fn refresh_pending(world: &World, confirmed: &PrefabApplyPreview) -> bool {
    world.get_resource::<TransactionLog>().is_some_and(|log| log.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with_preview(confirmed)))
}

pub(super) fn pending_source_refs(world: &World) -> HashSet<PrefabSourceRef> {
    world.get_resource::<TransactionLog>().into_iter().flat_map(|log| &log.pending_prefab_source_edits)
        .flat_map(|pending| &pending.edit.before.entries).map(|(source, _)| source.clone()).collect()
}

pub(super) fn recover(world: &mut World, confirmed: &PrefabApplyPreview) -> Result<Option<PrefabReconcileReport>, PrefabApplyError> {
    let _write = publication_lock()?;
    let Some(mut log) = world.get_resource_mut::<TransactionLog>() else { return Ok(None); };
    let Some(position) = log.pending_prefab_source_edits.iter().position(|pending| pending.confirmed == *confirmed) else {
        if log.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with_preview(confirmed)) {
            return Err(PrefabApplyError::PendingRefresh);
        }
        return Ok(None);
    };
    let pending = log.pending_prefab_source_edits.remove(position);
    match pending.edit.apply(world, true, false, false, || Ok(())).and_then(|result| result.map_err(PrefabApplyError::Unsupported)) {
        Ok(report) => {
            pending.edit.record(world, confirmed);
            Ok(Some(report))
        }
        Err(error) => {
            world.resource_mut::<TransactionLog>().pending_prefab_source_edits.insert(position, pending);
            Err(error)
        }
    }
}
