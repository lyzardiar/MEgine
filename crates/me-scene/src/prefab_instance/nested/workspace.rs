use super::super::upgrade_prefab;
use super::*;
use crate::prefab_diff::ROOT_PLACEMENT_KEYS;
#[cfg(feature = "ron-format")]
use crate::transaction::prefab_transaction::apply::source_edit::publication_lock;
#[cfg(feature = "ron-format")]
use std::io;
use std::{path::{Path, PathBuf}, sync::{Arc, Mutex}, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug)]
pub enum NestedRevertScope {
    Field { member: u64, field: PrefabFieldId },
    Component { member: u64, component: PrefabFieldId },
    Position(u64),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NestedPositionImpact {
    pub overrides: Vec<(u64, String)>,
    /// Referring parent member, authored field, removed parent-space target.
    pub inbound_references: Vec<(u64, String, u64)>,
}

type Revisions = HashMap<me_base::AssetGuid, Arc<(PrefabAssetLocation, Revision)>>;

struct Draft {
    asset: PrefabAsset,
    revisions: Mutex<Revisions>,
}

/// Independent parent-asset edit session. History here uses parent document IDs.
pub struct NestedPrefabWorkspace {
    project: PathBuf,
    location: PrefabAssetLocation,
    revision: Revision,
    draft: Draft,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    reserved_ids: HashSet<u64>,
}

impl NestedPrefabWorkspace {
    #[cfg(feature = "ron-format")]
    pub fn open(project: &Path, parent: &PrefabSourceRef) -> Result<Self, String> {
        let index = PrefabAssetIndex::scan(project).map_err(|error| error.to_string())?;
        let location = index.resolve_strict(parent.guid, &parent.path).map_err(|error| error.to_string())?.clone();
        let revision = location.read_for_apply().map_err(|error| error.to_string())?;
        let text = text(&revision).map_err(debug)?;
        if header(text).map_err(debug)?.base.is_some() { return Err("Nested positions require an ordinary parent Prefab".into()); }
        let draft = upgrade_prefab(asset(text).map_err(debug)?).map_err(|error| error.to_string())?;
        let reserved_ids = draft.entities.iter().map(|record| record.stable_id).collect();
        let reference = PrefabSourceRef::from(&location);
        let revisions = match materialize(&index, &reference, draft.clone(), None) {
            Ok((info, _)) => info.dependencies.into_values().filter_map(|entry| entry.0.guid.map(|guid| (guid, Arc::new(entry)))).collect(),
            Err(_) => reachable_revisions(&index, &reference, &draft),
        };
        let draft = Draft { asset: draft, revisions: Mutex::new(revisions) };
        Ok(Self { project: project.into(), location, revision, draft, undo: Vec::new(), redo: Vec::new(), reserved_ids })
    }

    #[cfg(not(feature = "ron-format"))]
    pub fn open(_project: &Path, _parent: &PrefabSourceRef) -> Result<Self, String> {
        Err("RON format disabled in this build".into())
    }

    pub fn authored(&self) -> &PrefabAsset { &self.draft.asset }

    pub fn resolve(&self) -> Result<(RegisteredNestedPrefab, PrefabAsset), String> {
        self.resolve_in(&self.index()?)
    }

    fn index(&self) -> Result<PrefabAssetIndex, String> {
        PrefabAssetIndex::scan(&self.project).map_err(|error| error.to_string())
    }

    fn resolve_in(&self, index: &PrefabAssetIndex) -> Result<(RegisteredNestedPrefab, PrefabAsset), String> {
        let resolved = self.validate(index, self.draft.asset.clone())?;
        let mut revisions = self.draft.revisions.lock().expect("workspace revisions");
        *revisions = checked_revisions(&resolved.0, &revisions)?;
        Ok(resolved)
    }

    fn validate(&self, index: &PrefabAssetIndex, draft: PrefabAsset) -> Result<(RegisteredNestedPrefab, PrefabAsset), String> {
        let draft = upgrade_prefab(draft).map_err(|error| error.to_string())?;
        materialize(index, &PrefabSourceRef::from(&self.location), draft, None).map_err(|error| error.to_string())
    }

    fn confirm_edit(&mut self, index: &PrefabAssetIndex, next: PrefabAsset, inserted: Option<&Dependencies>) -> Result<(), String> {
        let (info, next) = self.validate(index, next)?;
        if let Some(inserted) = inserted && inserted.iter().any(|(path, revision)| info.dependencies.get(path) != Some(revision)) {
            return Err("Inserted Prefab or its dependencies changed during edit".into());
        }
        let revisions = checked_revisions(&info, self.draft.revisions.get_mut().expect("workspace revisions"))?;
        self.commit(next, Some(revisions));
        Ok(())
    }

    fn commit(&mut self, next: PrefabAsset, revisions: Option<Revisions>) {
        if self.draft.asset != next {
            let revisions = revisions.unwrap_or_else(|| self.draft.revisions.get_mut().expect("workspace revisions").clone());
            let next = Draft { asset: next, revisions: Mutex::new(revisions) };
            self.undo.push(std::mem::replace(&mut self.draft, next));
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else { return false; };
        self.redo.push(std::mem::replace(&mut self.draft, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false; };
        self.undo.push(std::mem::replace(&mut self.draft, next));
        true
    }

    pub fn set_field(&mut self, member: u64, field: &PrefabFieldId, value: Option<&PrefabFieldValue>) -> Result<(), String> {
        let index = self.index()?;
        let (info, mut next) = self.resolve_in(&index)?;
        let inherited = info.inherited_member(member).ok_or("Select a nested member")?;
        let position = info.position_of(member).expect("resolved member");
        if matches!(field.as_str(), "parent_id" | "sibling_index") || field.is_root_placement(position.root_id == member) {
            return Err("Use Move Position to edit nested placement".into());
        }
        let ids = next.entities.iter().map(|record| (record.stable_id, record.stable_id)).collect();
        let record = next.entities.iter_mut().find(|record| record.stable_id == member).expect("resolved member");
        edit_member(record, inherited, &ids, field, value).map_err(|error| error.to_string())?;
        self.confirm_edit(&index, next, None)
    }

    pub fn revert(&mut self, scope: NestedRevertScope) -> Result<(), String> {
        let index = self.index()?;
        let (info, mut next) = self.resolve_in(&index)?;
        let members: Vec<_> = match &scope {
            NestedRevertScope::Field { member, .. } | NestedRevertScope::Component { member, .. } => vec![*member],
            NestedRevertScope::Position(root) => info.positions.get(root).ok_or("Select a nested position")?.members.values().copied().collect(),
        };
        for member in members {
            let inherited = info.inherited_member(member).ok_or("Select a nested member")?;
            let record = next.entities.iter_mut().find(|record| record.stable_id == member).expect("resolved member");
            let root = link(record).instance_root_id == member;
            let keys = &mut record.prefab_link.as_mut().expect("resolved member").overridden_fields;
            match &scope {
                NestedRevertScope::Position(_) => keys.clear(),
                NestedRevertScope::Field { field, .. } => {
                    if field.is_root_placement(root) { return Err("Nested placement belongs to the parent".into()); }
                    keys.remove(field.as_str());
                }
                NestedRevertScope::Component { component, .. } => {
                    let prefix = component.as_str();
                    if component.component_key() != Some(prefix) { return Err("Select a Prefab component".into()); }
                    keys.retain(|key| !crate::prefab_diff::in_component_scope(key, prefix));
                }
            }
            // Automatic inheritance deliberately leaves untracked audio intact.
            // An explicit revert can remove the last key, so copy its value first.
            match &scope {
                NestedRevertScope::Position(_) => record.prefab_audio_tracked = true,
                NestedRevertScope::Field { field, .. } | NestedRevertScope::Component { component: field, .. }
                    if matches!(field.component_key(), Some("audio_source" | "audio_listener")) => {
                    let value = read_prefab_field(inherited, field).map_err(|error| error.to_string())?;
                    write_raw(record, field.as_str(), value.as_ref()).map_err(|error| error.to_string())?;
                }
                _ => {}
            }
            inherit_with_keys(record, inherited, true).map_err(|error| error.to_string())?;
        }
        self.confirm_edit(&index, next, None)
    }

    pub fn move_position(&mut self, root: u64, host: u64, sibling_index: u32, translation: [f32; 3], anchored_position: [f32; 2]) -> Result<(), String> {
        let index = self.index()?;
        let (_, mut next) = self.resolve_in(&index)?;
        if !next.entities.iter().any(|record| record.stable_id == host && record.prefab_link.is_none()) {
            return Err("Select an owned parent member as the position host".into());
        }
        let record = next.entities.iter_mut().find(|record| record.stable_id == root
            && record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == root)).ok_or("Select a nested position root")?;
        let old_host = record.parent_id;
        record.translation = translation;
        if let Some(rect) = &mut record.rect_transform { rect.anchored_position = anchored_position; }
        record.prefab_link.as_mut().expect("resolved member").overridden_fields.retain(|key| !ROOT_PLACEMENT_KEYS.contains(&key.as_str()));
        place_position(&mut next, root, old_host, host, sibling_index)?;
        self.confirm_edit(&index, next, None)
    }

    pub fn removal_impact(&self, root: u64) -> Result<NestedPositionImpact, String> {
        let grouped = groups(&self.draft.asset.entities);
        let members = grouped.get(&root).ok_or("Select a nested position")?;
        let ids: HashSet<_> = members.iter().map(|record| record.stable_id).collect();
        let overrides = members.iter().flat_map(|record| link(record).overridden_fields.iter()
            .filter(|key| !crate::prefab_diff::is_override_metadata(key)).map(|key| (record.stable_id, key.clone()))).collect();
        let mut inbound_references = Vec::new();
        for record in self.draft.asset.entities.iter().filter(|record| !ids.contains(&record.stable_id)) {
            if let Some(parent) = record.parent_id.filter(|parent| ids.contains(parent)) {
                inbound_references.push((record.stable_id, "parent_id".into(), parent));
            }
            map_references(&mut record.clone(), |key, id, missing| {
                if ids.contains(&id) && !(missing && key == crate::format::relative_joint_2d::BINDING_FIELD) {
                    inbound_references.push((record.stable_id, key.to_owned(), id));
                }
                Some((id, missing))
            });
        }
        Ok(NestedPositionImpact { overrides, inbound_references })
    }

    /// Stage a reference edit before removal, including when the position source is unavailable.
    /// Editing an inner member records the field as a parent override.
    pub fn repair_reference(&mut self, member: u64, field: &PrefabFieldId, value: Option<&PrefabFieldValue>) -> Result<(), String> {
        let mut next = self.draft.asset.clone();
        let record = next.entities.iter_mut().find(|record| record.stable_id == member).ok_or("Select a parent member")?;
        let mut cleared = record.clone();
        let mut found = false;
        map_references(&mut cleared, |key, id, missing| {
            if key == field.as_str() {
                found = true;
                None
            } else { Some((id, missing)) }
        });
        let owned_parent_field = field.as_str() == "parent_id" && record.prefab_link.is_none() && record.parent_id.is_some();
        if !owned_parent_field && !found { return Err("Select an existing reference field".into()); }
        if let Some(value) = value {
            write_raw(record, field.as_str(), Some(value)).map_err(|error| error.to_string())?;
        } else {
            if owned_parent_field { return Err("Choose another parent member. A Prefab must have a single root.".into()); }
            // Lost targets remain Missing for these two bindings. An explicit clear has a different authored value.
            if field.as_str() == crate::format::relative_joint_2d::BINDING_FIELD {
                if let Some(joint) = &mut cleared.relative_joint_2d { joint.connected_body = crate::SerializedRelativeBodyBinding2D::World; }
            }
            if field.as_str() == crate::format::composite_2d::GROUP_FIELD {
                if let Some(member) = &mut cleared.composite_member_2d { member.group = me_physics::SerializedBodyBinding::Unassigned; }
            }
            let mut still_bound = false;
            map_references(&mut cleared, |key, id, missing| {
                still_bound |= key == field.as_str();
                Some((id, missing))
            });
            if still_bound { return Err(format!("{field} requires a replacement value. Enter the repaired field in RON.")); }
            let cleared_value = read_prefab_field(&cleared, field).map_err(|error| error.to_string())?;
            write_raw(record, field.as_str(), cleared_value.as_ref()).map_err(|error| error.to_string())?;
        }
        if let Some(link) = &mut record.prefab_link { link.overridden_fields.insert(field.as_str().to_owned()); }
        references_closed(&next.entities).map_err(debug)?;
        let next = upgrade_prefab(next).map_err(|error| error.to_string())?;
        self.commit(next, None);
        Ok(())
    }

    /// Confirm the current impact before dropping the position. Save performs full resolution.
    pub fn remove_position(&mut self, root: u64, confirmed: &NestedPositionImpact) -> Result<(), String> {
        let impact = self.removal_impact(root)?;
        if &impact != confirmed { return Err("Nested position impact changed".into()); }
        if !impact.inbound_references.is_empty() { return Err("Resolve inbound references before removing this position".into()); }
        let mut next = self.draft.asset.clone();
        next.entities.retain(|record| record.prefab_link.as_ref().is_none_or(|link| link.instance_root_id != root));
        self.commit(next, None);
        Ok(())
    }

    /// Insert the effective child with fresh parent member IDs and empty local override keys.
    pub fn insert_position(&mut self, child: &PrefabSourceRef, host: u64, sibling_index: u32, translation: [f32; 3]) -> Result<u64, String> {
        let index = self.index()?;
        self.resolve_in(&index)?;
        let location = index.resolve_strict(child.guid, &child.path).map_err(|error| error.to_string())?;
        if location.guid.is_none() { return Err("Nested source requires a GUID".into()); }
        let (resolved, dependencies) = graph::resolve_base(&index, &PrefabSourceRef::from(&self.location), &PrefabSourceRef::from(location), None).map_err(|error| match error {
            graph::GraphError::Base(reason) => debug(reason),
            graph::GraphError::Nested(issue) => issue.to_string(),
        })?;
        let child = resolved.template;
        let mut next = self.draft.asset.clone();
        let mut reserved = self.reserved_ids.clone();
        let mut candidate = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_nanos() as u64;
        let ids: HashMap<_, _> = child.entities.iter().map(|record| {
            while candidate == 0 || !reserved.insert(candidate) { candidate = candidate.wrapping_add(1); }
            (record.stable_id, candidate)
        }).collect();
        let root = ids[&child.entities[0].stable_id];
        for mut record in child.entities.iter().cloned() {
            let member = record.stable_id;
            remap_prefab_record_references(&mut record, &ids);
            record.stable_id = ids[&member];
            if record.stable_id == root {
                record.translation = translation;
            }
            record.prefab_audio_tracked = true;
            record.prefab_link = Some(SerializedPrefabLink { source: location.into(), instance_root_id: root, source_entity_id: member, overridden_fields: Default::default() });
            next.entities.push(record);
        }
        place_position(&mut next, root, None, host, sibling_index)?;
        self.confirm_edit(&index, next, Some(&dependencies))?;
        self.reserved_ids = reserved;
        Ok(root)
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&mut self) -> Result<(), String> {
        let _write = publication_lock().map_err(|error| error.to_string())?;
        let (info, mut next) = self.resolve()?;
        for record in &mut next.entities {
            if let Some(link) = &mut record.prefab_link { link.source = info.positions[&link.instance_root_id].child.clone(); }
        }
        let bytes = ron::ser::to_string_pretty(&next, ron::ser::PrettyConfig::default()).map_err(|error| error.to_string())?.into_bytes();
        let recheck = || {
            let index = PrefabAssetIndex::scan(&self.project).map_err(io::Error::other)?;
            check_dependencies(&index, &info.dependencies)?;
            check_revision(&index, &self.location, &self.revision)
        };
        if self.revision.0 != bytes {
            self.location.replace_for_apply_checked(&self.revision, &bytes, recheck).map_err(|error| error.to_string())?;
        } else {
            recheck().map_err(|error| error.to_string())?;
        }
        self.revision.0 = bytes;
        self.draft.asset = next;
        Ok(())
    }

    #[cfg(not(feature = "ron-format"))]
    pub fn save(&mut self) -> Result<(), String> {
        Err("RON format disabled in this build".into())
    }
}

fn checked_revisions(info: &RegisteredNestedPrefab, expected: &Revisions) -> Result<Revisions, String> {
    info.dependencies.values().map(|current| {
        let guid = current.0.guid.ok_or("Nested source requires a GUID")?;
        let revision = match expected.get(&guid) {
            Some(revision) if revision.as_ref() != current => return Err(format!("{} changed during Prefab edit. Reopen the workspace to edit the current source.", current.0.relative)),
            Some(revision) => Arc::clone(revision),
            None => Arc::new(current.clone()),
        };
        Ok((guid, revision))
    }).collect()
}

#[cfg(feature = "ron-format")]
fn reachable_revisions(index: &PrefabAssetIndex, parent: &PrefabSourceRef, draft: &PrefabAsset) -> Revisions {
    // A broken position must still open for repair. Capture the readable branches
    // once, in shallowest-first order, so an unrelated error cannot lose their revisions.
    let mut pending = std::collections::VecDeque::new();
    let mut seen: HashSet<_> = parent.guid.into_iter().collect();
    let mut revisions = Revisions::new();
    pending.extend(draft.entities.iter().filter_map(|record| record.prefab_link.as_ref()).map(|link| (1, link.source.clone())));
    while let Some((depth, source)) = pending.pop_front() {
        let Ok(location) = index.resolve_strict(source.guid, &source.path) else { continue; };
        let Some(guid) = location.guid else { continue; };
        if !seen.insert(guid) { continue; }
        let Ok(revision) = read(location) else { continue; };
        let Ok(document) = decode(&revision) else { continue; };
        revisions.insert(guid, Arc::new((location.clone(), revision)));
        if depth < MAX_NESTED_DEPTH {
            match document {
                Document::Prefab(child) => pending.extend(child.entities.into_iter().filter_map(|record| record.prefab_link).map(|link| (depth + 1, link.source))),
                Document::Variant(variant) => pending.push_back((depth + 1, variant.base)),
            }
        }
    }
    revisions
}

fn place_position(asset: &mut PrefabAsset, root: u64, old_host: Option<u64>, host: u64, index: u32) -> Result<(), String> {
    let owner = asset.entities.iter().position(|record| record.stable_id == root).ok_or("Missing nested position root")?;
    asset.entities[owner].parent_id = Some(host);
    for branch in [Some(host), old_host.filter(|old| *old != host)].into_iter().flatten() {
        let mut siblings: Vec<_> = asset.entities.iter().enumerate()
            .filter(|(i, record)| *i != owner && record.parent_id == Some(branch)).map(|(i, _)| i).collect();
        me_base::sort::sort_by_key(&mut siblings, |&i| asset.entities[i].sibling_index);
        if branch == host { siblings.insert((index as usize).min(siblings.len()), owner); }
        for (sibling_index, i) in siblings.into_iter().enumerate() {
            asset.entities[i].sibling_index = u32::try_from(sibling_index).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn debug(error: NestedPrefabFailure) -> String { format!("{error:?}") }
