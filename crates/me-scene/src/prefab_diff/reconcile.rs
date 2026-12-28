use super::{PrefabDiffError as Error, compare_fields, is_root, merge, normalize, placement, project_source};
use crate::{EntityRecord, PrefabSourceRegistry, SceneAsset, SerializedPrefabLink};
use crate::prefab_instance::{PrefabSourceRef, PrefabSourceState, PrefabVariantSourceFailure, PrefabVariantSourceIssue, map_references, reserve_missing_record_ids};
use me_base::Vec2;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PrefabReconcileReport {
    pub has_effective_change: bool,
    pub has_link_change: bool,
    /// Consumed migration markers are internal. They must reach live nodes without dirtying a clean instance.
    pub migrated_links: usize,
    pub resolved_instances: usize,
    pub unresolved_instances: usize,
    pub added_entities: usize,
    pub removed_entities: usize,
    pub rescued_entities: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum PrefabVariantMaterializationError {
    #[error(transparent)]
    Nested(#[from] Box<crate::prefab_instance::nested::NestedPrefabIssue>),
    #[error(transparent)]
    Unavailable(#[from] Box<PrefabVariantSourceIssue>),
    #[error("could not reconcile Prefab sources {identities:?}: {source}")]
    Reconcile { identities: Vec<(PrefabSourceRef, PrefabSourceRef)>, source: Error },
}

/// Cook only author-scene instances linked to variants. Keep the document intact on failure.
pub fn materialize_scene_variants(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry) -> Result<PrefabReconcileReport, PrefabVariantMaterializationError> {
    materialize_linked_sources(scene, registry, false)
}

/// Cook enabled author scenes using the same effective sources as live scene reconciliation.
pub fn materialize_scene_prefabs(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry) -> Result<PrefabReconcileReport, PrefabVariantMaterializationError> {
    materialize_linked_sources(scene, registry, true)
}

fn materialize_linked_sources(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry, include_non_variants: bool) -> Result<PrefabReconcileReport, PrefabVariantMaterializationError> {
    let root_links: HashMap<_, _> = scene.entities.iter().filter_map(|record| {
        record.prefab_link.as_ref().filter(|link| record.stable_id == link.instance_root_id).map(|link| (record.stable_id, &link.source))
    }).collect();
    let mut roots = HashSet::new();
    let mut seen = HashSet::new();
    let mut identities = Vec::new();
    for link in scene.entities.iter().filter_map(|record| record.prefab_link.as_ref()) {
        let entry = registry.register(&link.source);
        if let Some(issue) = &entry.variant_issue { return Err(Box::new(issue.clone()).into()); }
        if include_non_variants {
            if let Some(issue) = &entry.nested_issue { return Err(Box::new(issue.clone()).into()); }
            if let Some(nested) = &entry.nested {
                let parent = nested.parent.clone();
                let (position, child) = crate::prefab_instance::nested::first_position(&nested.authored);
                let matches_root = root_links.get(&link.instance_root_id).is_some_and(|root_source| {
                    registry.register(root_source).nested.as_ref().is_some_and(|nested| nested.parent == parent)
                });
                if !matches_root {
                    use crate::prefab_instance::nested::{NestedPrefabFailure, NestedPrefabIssue};
                    let failure = NestedPrefabFailure::Mapping(format!("missing or mismatched scene instance root {}", link.instance_root_id));
                    return Err(Box::new(NestedPrefabIssue { parent, position, child, failure }).into());
                }
                roots.insert(link.instance_root_id);
                if seen.insert(parent.clone()) { identities.push((parent, child)); }
                continue;
            }
        }
        let Some(variant) = &entry.variant else { continue; };
        let source = PrefabSourceRef::from(&variant.source);
        let base = variant.document.base.clone();
        let matches_root = root_links.get(&link.instance_root_id).is_some_and(|root_source| {
            registry.register(root_source).variant.as_ref().is_some_and(|root_variant| PrefabSourceRef::from(&root_variant.source) == source)
        });
        if !matches_root {
            let reason = format!("missing or mismatched instance root {}", link.instance_root_id);
            return Err(Box::new(PrefabVariantSourceIssue { variant: source, base,
                failure: PrefabVariantSourceFailure::Direct(PrefabSourceState::InvalidAsset { reason }) }).into());
        }
        roots.insert(link.instance_root_id);
        if seen.insert(source.clone()) { identities.push((source, base)); }
    }
    if include_non_variants {
        roots.extend(root_links.into_iter().filter_map(|(root, source)| registry.get(source)?.template.as_ref().map(|_| root)));
    }
    reconcile_selected_prefabs(scene, registry, &roots).map_err(|source| PrefabVariantMaterializationError::Reconcile { identities, source })
}

/// Reconcile author records in place. Unavailable sources retain their materialized records and links.
pub fn reconcile_scene_prefabs(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry) -> Result<PrefabReconcileReport, Error> {
    reconcile(scene, registry, |_| true, true)
}

pub(in crate::prefab_diff) fn reconcile_root(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry, root: u64) -> Result<PrefabReconcileReport, Error> {
    reconcile(scene, registry, |id| id == root, true)
}

pub(crate) fn reconcile_selected_prefabs(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry, roots: &HashSet<u64>) -> Result<PrefabReconcileReport, Error> {
    reconcile(scene, registry, |id| roots.contains(&id), false)
}

fn reconcile(scene: &mut SceneAsset, registry: &mut PrefabSourceRegistry, includes: impl Fn(u64) -> bool, reserve_all_sources: bool) -> Result<PrefabReconcileReport, Error> {
    let mut report = PrefabReconcileReport::default();
    let mut groups = BTreeMap::<u64, Vec<usize>>::new();
    for (index, record) in scene.entities.iter().enumerate() {
        if let Some(link) = &record.prefab_link && includes(link.instance_root_id) { groups.entry(link.instance_root_id).or_default().push(index); }
    }
    if groups.is_empty() { return Ok(report); }
    let mut staged = scene.entities.clone();
    let mut occupied = staged.iter().map(|record| record.stable_id).collect::<HashSet<_>>();
    // A detached skin has only the old document ID, without a separate Missing variant.
    occupied.extend(staged.iter().filter_map(crate::sprite_parts_2d::references::root_id));
    reserve_missing_record_ids(staged.clone(), &mut occupied);
    let source_refs: HashSet<_> = staged.iter().filter_map(|record| record.prefab_link.as_ref().filter(|link| reserve_all_sources || includes(link.instance_root_id)).map(|link| &link.source)).collect();
    for source in source_refs {
        if let Some(template) = &registry.register(source).template {
            reserve_missing_record_ids(template.entities.clone(), &mut occupied);
        }
    }
    let mut next = 1u64;
    let mut removed = BTreeMap::new();
    let mut reordered = BTreeSet::new();

    for (root_id, members) in groups {
        let Some(&root_index) = members.iter().find(|&&index| staged[index].stable_id == root_id) else {
            report.unresolved_instances += 1;
            continue;
        };
        let author_link = staged[root_index].prefab_link.clone().expect("grouped linked root");
        let Some(template) = registry.get(&author_link.source).and_then(|entry| entry.template.as_ref()) else {
            report.unresolved_instances += 1;
            continue;
        };
        report.resolved_instances += 1;
        let source_root = template.entities[0].stable_id;
        let source_entities = template.entities.iter().map(|record| record.stable_id).collect::<HashSet<_>>();
        let mut mapped = HashMap::from([(source_root, (root_id, Some(root_index)))]);
        for member in members.into_iter().filter(|&index| index != root_index) {
            let record = &staged[member];
            let source = record.prefab_link.as_ref().expect("grouped linked member").source_entity_id;
            if source_entities.contains(&source) && !mapped.contains_key(&source) {
                mapped.insert(source, (record.stable_id, Some(member)));
            } else {
                if let Some(parent) = record.parent_id { reordered.insert(parent); }
                removed.insert(record.stable_id, (root_id, member));
            }
        }
        for source in &template.entities {
            if let std::collections::hash_map::Entry::Vacant(slot) = mapped.entry(source.stable_id) {
                while !occupied.insert(next) { next = next.checked_add(1).ok_or(Error::RecordIdExhausted)?; }
                slot.insert((next, None));
            }
        }
        let ids = mapped.iter().map(|(&source, &(id, _))| (source, id)).collect::<HashMap<_, _>>();
        for src in &template.entities {
            let (stable_id, index) = mapped[&src.stable_id];
            let mut source = project_source(src, &ids);
            source.stable_id = stable_id;
            if let Some(index) = index {
                let original = &staged[index];
                let mut before = original.clone();
                normalize(&mut before);
                let mut updated = before.clone();
                super::legacy::repair_references(&mut updated, src, &source);
                merge::inherit(&mut updated, &source)?;
                super::validate_physics(&before, &updated)?;
                updated.prefab_link.as_mut().expect("merged linked record").source_entity_id = src.stable_id;
                let changed = !compare_fields(&before, &updated, is_root(original))?.is_empty();
                if original.prefab_link != updated.prefab_link {
                    let keys = &mut before.prefab_link.as_mut().expect("linked member").overridden_fields;
                    let count = keys.len();
                    keys.retain(|key| super::legacy::version(key).is_none());
                    report.migrated_links += usize::from(keys.len() != count);
                    report.has_link_change |= before.prefab_link != updated.prefab_link;
                }
                if changed {
                    if (original.parent_id, original.sibling_index) != (updated.parent_id, updated.sibling_index) {
                        reordered.extend(original.parent_id);
                        reordered.extend(updated.parent_id);
                    }
                    report.has_effective_change = true;
                    staged[index] = updated;
                } else {
                    staged[index].prefab_link = updated.prefab_link;
                }
            } else {
                source.prefab_audio_tracked = true;
                source.prefab_link = Some(SerializedPrefabLink { source: author_link.source.clone(), instance_root_id: root_id,
                    source_entity_id: src.stable_id, overridden_fields: BTreeSet::new() });
                reordered.extend(source.parent_id);
                staged.push(source);
                report.added_entities += 1;
            }
        }
    }

    if !removed.is_empty() {
        let positions = staged.iter().enumerate().map(|(index, record)| (record.stable_id, index)).collect::<HashMap<_, _>>();
        for index in 0..staged.len() {
            if removed.contains_key(&staged[index].stable_id) { continue; }
            let Some(parent) = staged[index].parent_id.filter(|parent| removed.contains_key(parent)) else { continue; };
            let (root, _) = removed[&parent];
            let mut chain = Vec::new();
            let mut ancestor = parent;
            while let Some(&(_, removed_index)) = removed.get(&ancestor) {
                let record = &staged[removed_index];
                chain.push(record);
                ancestor = record.parent_id.unwrap_or(root);
                if chain.len() > removed.len() { return Err(Error::InvalidValue("cyclic removed Prefab hierarchy".into())); }
            }
            if !positions.contains_key(&ancestor) { ancestor = root; }
            let mut record = staged[index].clone();
            placement::preserve_attachment(&mut record, &chain, authored_canvas_parent_size(&staged, &positions, ancestor))?;
            record.parent_id = Some(ancestor);
            // An attached instance's scale, angle, and stretch are ordinary fields.
            // Claim the edits or its own source will undo them on the next reload.
            if record.prefab_link.is_some() {
                let edits = super::track_prefab_edits(&staged[index], &record, None, &HashMap::new())?;
                record.prefab_link.as_mut().expect("linked attachment").overridden_fields = edits.overridden_fields;
            }
            staged[index] = record;
            reordered.insert(ancestor);
            report.rescued_entities += 1;
        }
        staged.retain_mut(|record| {
            if removed.contains_key(&record.stable_id) { return false; }
            map_references(record, |key, id, missing| Some((id, missing || !crate::particle_references::is_slot(key) && removed.contains_key(&id))));
            true
        });
        report.removed_entities = removed.len();
    }
    append_external_children(&mut staged, &reordered);
    if report.rescued_entities != 0 {
        tracing::warn!(count = report.rescued_entities, "Reparented attachments from removed Prefab members");
    }
    report.has_effective_change |= report.added_entities != 0 || report.removed_entities != 0;
    report.has_link_change |= report.added_entities != 0 || report.removed_entities != 0;
    if report.has_effective_change || report.has_link_change || report.migrated_links != 0 { scene.entities = staged; }
    Ok(report)
}

fn append_external_children(records: &mut [EntityRecord], parents: &BTreeSet<u64>) {
    let mut linked = BTreeMap::<u64, (u64, Option<u32>)>::new();
    for record in records.iter() {
        if parents.contains(&record.stable_id) && let Some(link) = &record.prefab_link {
            linked.insert(record.stable_id, (link.instance_root_id, None));
        }
    }
    let mut external = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let Some(parent) = record.parent_id else { continue; };
        let Some((root, sibling)) = linked.get_mut(&parent) else { continue; };
        if record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == *root) {
            *sibling = Some(sibling.unwrap_or(0).max(record.sibling_index));
        } else {
            external.push((parent, record.sibling_index, index));
        }
    }
    external.sort_unstable();
    for (parent, _, index) in external {
        let sibling = &mut linked.get_mut(&parent).expect("tracked parent").1;
        let next = sibling.map_or(0, |sibling| sibling.saturating_add(1));
        records[index].sibling_index = next;
        *sibling = Some(next);
    }
}

fn authored_canvas_parent_size(records: &[EntityRecord], positions: &HashMap<u64, usize>, parent: u64) -> Vec2 {
    use me_base::rect_layout::CanvasRect;
    let mut chain = Vec::new();
    let mut next = Some(parent);
    let mut size = Vec2::from_array(crate::CanvasScaler::default().reference_resolution);
    for _ in 0..records.len() {
        let Some(index) = next.and_then(|id| positions.get(&id)) else { break; };
        let record = &records[*index];
        if let Some(canvas) = record.ui_canvas {
            size = Vec2::from_array(canvas.reference_resolution);
            break;
        }
        if let Some(rect) = record.rect_transform { chain.push(rect); }
        next = record.parent_id;
    }
    for rect in chain.into_iter().rev() {
        size = placement::rect_spec(rect).solve(CanvasRect { min: [0.0; 2], max: size.to_array() }).size();
    }
    size
}
