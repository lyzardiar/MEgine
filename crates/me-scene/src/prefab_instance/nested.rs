//! Resolve nested Prefabs into each immediate parent's member space.

#[cfg(feature = "ron-format")]
use super::Header;
use super::{PrefabSourceRef, map_references, remap_prefab_record_references};
#[cfg(feature = "ron-format")]
use super::upgrade_prefab;
use crate::{EntityRecord, PrefabAsset, SerializedPrefabLink};
#[cfg(feature = "ron-format")]
use crate::SCENE_SCHEMA_VERSION;
use crate::prefab_diff::{PrefabFieldId, PrefabFieldValue, merge::inherit_with_keys, read_prefab_field, track_prefab_edits, write_raw};
use me_asset::{PrefabAssetIndex, PrefabAssetLocation, PrefabIndexError};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

mod graph;
pub(crate) use graph::{Replacement, materialize};
#[cfg(feature = "ron-format")]
pub(crate) use graph::{GraphError, resolve_base};
use graph::Document;

/// Count both position and variant base edges, excluding the top-level source.
pub const MAX_NESTED_DEPTH: usize = 32;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum NestedPrefabFailure {
    Cycle(Vec<PrefabSourceRef>),
    Depth,
    UnsupportedType,
    Missing,
    GuidConflict(String),
    InvalidPath(String),
    Corrupt(String),
    UnsupportedVersion(u32),
    Mapping(String),
    Topology(String),
    Reference(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, thiserror::Error)]
#[error("Nested Prefab {parent:?}, position {position}, requested child {child:?}: {failure:?}")]
pub struct NestedPrefabIssue {
    pub parent: PrefabSourceRef,
    pub position: u64,
    pub child: PrefabSourceRef,
    pub failure: NestedPrefabFailure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NestedPrefabPosition {
    pub root_id: u64,
    pub name: String,
    pub child: PrefabSourceRef,
    /// Child member ID to parent member ID.
    pub members: BTreeMap<u64, u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NestedPrefabHop {
    pub position_id: u64,
    pub child: PrefabSourceRef,
    pub child_member: u64,
}

#[derive(Debug)]
struct Origin {
    hop: NestedPrefabHop,
    bases: Arc<[PrefabSourceRef]>,
    next: Option<Arc<Origin>>,
}

#[derive(Clone, Debug)]
pub struct RegisteredNestedPrefab {
    pub parent: PrefabSourceRef,
    pub authored: PrefabAsset,
    pub positions: BTreeMap<u64, NestedPrefabPosition>,
    origins: HashMap<u64, Arc<Origin>>,
    pub(crate) inherited: HashMap<u64, EntityRecord>,
    pub(crate) dependencies: Dependencies,
    pub(crate) depth: usize,
}

pub(crate) type Revision = (Vec<u8>, Vec<u8>);
pub(crate) type Dependencies = BTreeMap<String, (PrefabAssetLocation, Revision)>;

pub(super) fn check_dependencies(index: &PrefabAssetIndex, dependencies: &Dependencies) -> std::io::Result<()> {
    dependencies.values().try_for_each(|(location, revision)| check_revision(index, location, revision))
}

fn check_revision(index: &PrefabAssetIndex, location: &PrefabAssetLocation, revision: &Revision) -> std::io::Result<()> {
    use std::io;
    let current = index.resolve_strict(location.guid, &location.relative).map_err(io::Error::other)?;
    if current != location || current.read_revision()? != *revision {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} changed during Prefab edit", location.relative)));
    }
    Ok(())
}

impl RegisteredNestedPrefab {
    /// Outermost position first. Owned members have no nested origin.
    pub fn ancestry(&self, parent_member: u64) -> Vec<NestedPrefabHop> {
        let mut result = Vec::new();
        let mut origin = self.origins.get(&parent_member);
        while let Some(item) = origin {
            result.push(item.hop.clone());
            origin = item.next.as_ref();
        }
        result
    }

    /// Variant bases share a member space. Only a position changes the member ID.
    pub(crate) fn member_in_source(&self, parent_member: u64, target: &PrefabSourceRef) -> Option<u64> {
        let mut origin = self.origins.get(&parent_member);
        while let Some(item) = origin {
            if &item.hop.child == target || item.bases.contains(target) { return Some(item.hop.child_member); }
            origin = item.next.as_ref();
        }
        None
    }

    pub(crate) fn for_variant(&mut self, source: &PrefabSourceRef, template: &PrefabAsset) {
        self.parent.clone_from(source);
        for member in &template.entities {
            if let Some(position) = self.positions.get_mut(&member.stable_id) { position.name.clone_from(&member.name); }
        }
    }

    pub fn position_of(&self, parent_member: u64) -> Option<&NestedPrefabPosition> {
        self.positions.get(&self.origins.get(&parent_member)?.hop.position_id)
    }

    /// Child baseline already projected to parent member IDs.
    pub fn inherited_member(&self, parent_member: u64) -> Option<&EntityRecord> {
        self.inherited.get(&parent_member)
    }
}

pub(crate) fn has_links(prefab: &PrefabAsset) -> bool { prefab.entities.iter().any(|record| record.prefab_link.is_some()) }

fn groups(records: &[EntityRecord]) -> BTreeMap<u64, Vec<&EntityRecord>> {
    let mut result = BTreeMap::<_, Vec<_>>::new();
    for record in records {
        if let Some(link) = &record.prefab_link { result.entry(link.instance_root_id).or_default().push(record); }
    }
    result
}

pub(crate) fn first_position(template: &PrefabAsset) -> (u64, PrefabSourceRef) {
    let link = template.entities.iter().find_map(|record| record.prefab_link.as_ref()).expect("nested parent");
    (link.instance_root_id, link.source.clone())
}

fn link(record: &EntityRecord) -> &SerializedPrefabLink { record.prefab_link.as_ref().expect("nested member") }

pub(crate) fn validate_capture(records: &[EntityRecord]) -> Result<(), String> {
    let parent = &records[0];
    if let Some(link) = &parent.prefab_link { return Err(format!("selected parent root is linked to instance {}", link.instance_root_id)); }
    let by_id: HashMap<_, _> = records.iter().map(|record| (record.stable_id, record)).collect();
    for (root, members) in groups(records) {
        let Some(position) = by_id.get(&root).filter(|record| record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == root)) else {
            return Err(format!("capture cuts nested instance {root}"));
        };
        if position.parent_id.and_then(|id| by_id.get(&id)).is_none_or(|host| host.prefab_link.is_some()) {
            return Err(format!("nested instance {root} must attach to an owned parent member"));
        }
        for member in members {
            if member.stable_id != root && member.parent_id.and_then(|id| by_id.get(&id))
                .and_then(|host| host.prefab_link.as_ref()).is_none_or(|host| host.instance_root_id != root)
            {
                return Err(format!("capture cuts nested instance {root}"));
            }
        }
    }
    for record in records.iter().filter(|record| record.prefab_link.is_none()) {
        if let Some(host) = record.parent_id.and_then(|id| by_id.get(&id)).and_then(|host| host.prefab_link.as_ref()) {
            return Err(format!("nested instance {} contains an attached object", host.instance_root_id));
        }
    }
    Ok(())
}

fn references_closed(records: &[EntityRecord]) -> Result<(), NestedPrefabFailure> {
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for record in records {
        let mut bad = None;
        map_references(&mut record.clone(), |key, id, missing| {
            if missing && key == crate::format::relative_joint_2d::BINDING_FIELD { return Some((id, missing)); }
            if missing || !ids.contains(&id) { bad = Some(format!("member {} field {key} targets {id}", record.stable_id)); }
            Some((id, missing))
        });
        if let Some(bad) = bad { return Err(NestedPrefabFailure::Reference(bad)); }
    }
    Ok(())
}

mod workspace;
pub use workspace::{NestedPrefabWorkspace, NestedPositionImpact, NestedRevertScope};

pub(super) fn index_failure(error: PrefabIndexError) -> NestedPrefabFailure {
    match error {
        PrefabIndexError::Missing => NestedPrefabFailure::Missing,
        PrefabIndexError::Invalid(message) if message.contains("invalid project Prefab reference") => NestedPrefabFailure::InvalidPath(message),
        PrefabIndexError::Invalid(message) if message.contains("AssetGuid") => NestedPrefabFailure::GuidConflict(message),
        PrefabIndexError::Invalid(message) => NestedPrefabFailure::Corrupt(message),
    }
}

#[cfg(feature = "ron-format")]
fn decode(revision: &Revision) -> Result<Document, NestedPrefabFailure> {
    use NestedPrefabFailure::*;
    let text = text(revision)?;
    let header = header(text)?;
    if header.schema_version > SCENE_SCHEMA_VERSION { return Err(UnsupportedVersion(header.schema_version)); }
    if header.base.is_some() {
        return crate::prefab_variant::PrefabVariantDocument::from_ron(text).map(Document::Variant).map_err(|error| Corrupt(error.to_string()));
    }
    upgrade_prefab(asset(text)?).map(Document::Prefab).map_err(|error| Corrupt(error.to_string()))
}

#[cfg(not(feature = "ron-format"))]
fn decode(_revision: &Revision) -> Result<Document, NestedPrefabFailure> {
    Err(NestedPrefabFailure::Corrupt("RON format disabled in this build".into()))
}

#[cfg(feature = "ron-format")]
fn text(revision: &Revision) -> Result<&str, NestedPrefabFailure> {
    std::str::from_utf8(&revision.0).map(|text| text.trim_start_matches('\u{feff}')).map_err(|error| NestedPrefabFailure::Corrupt(error.to_string()))
}

fn read(location: &PrefabAssetLocation) -> Result<Revision, NestedPrefabFailure> {
    location.read_revision().map_err(|error| if error.kind() == std::io::ErrorKind::NotFound {
        NestedPrefabFailure::Missing
    } else { NestedPrefabFailure::Corrupt(error.to_string()) })
}

#[cfg(feature = "ron-format")]
fn asset(text: &str) -> Result<PrefabAsset, NestedPrefabFailure> {
    ron::from_str(text).map_err(|error| NestedPrefabFailure::Corrupt(format!("{error}")))
}

#[cfg(feature = "ron-format")]
fn header(text: &str) -> Result<Header, NestedPrefabFailure> {
    ron::from_str(text).map_err(|error| NestedPrefabFailure::Corrupt(format!("{error}")))
}

fn same_identity(a: &PrefabSourceRef, b: &PrefabSourceRef) -> bool {
    if let (Some(a), Some(b)) = (a.guid, b.guid) { a == b } else { a.path == b.path }
}

/// Each layer inherits from its effective children, retaining only its own links and keys.
fn project(index: &PrefabAssetIndex, parent: &PrefabSourceRef, authored: PrefabAsset, children: &HashMap<String, graph::Resolved>)
    -> Result<(RegisteredNestedPrefab, PrefabAsset), NestedPrefabIssue>
{
    use NestedPrefabFailure::*;
    let positions = groups(&authored.entities);
    let mut info = RegisteredNestedPrefab { parent: parent.clone(), authored: authored.clone(), positions: BTreeMap::new(), origins: HashMap::new(), inherited: HashMap::new(), dependencies: BTreeMap::new(), depth: 0 };
    let mut effective = authored.clone();
    let ids: HashMap<_, _> = authored.entities.iter().enumerate().map(|(i, record)| (record.stable_id, i)).collect();
    for record in &authored.entities {
        let Some(host) = record.parent_id.and_then(|id| ids.get(&id)).and_then(|&i| authored.entities[i].prefab_link.as_ref()) else { continue; };
        if record.prefab_link.as_ref().is_none_or(|link| link.instance_root_id != host.instance_root_id) {
            return Err(NestedPrefabIssue { parent: parent.clone(), position: host.instance_root_id, child: host.source.clone(), failure: Topology("position contains an attached object".into()) });
        }
    }
    for (position, members) in positions {
        let root = members.iter().find(|record| record.stable_id == position).copied();
        let child = &link(root.unwrap_or(members[0])).source;
        let issue = |failure| NestedPrefabIssue { parent: parent.clone(), position, child: child.clone(), failure };
        let root = root.ok_or_else(|| issue(Mapping("missing position root".into())))?;
        if root.parent_id.and_then(|id| ids.get(&id)).is_none_or(|&i| authored.entities[i].prefab_link.is_some()) {
            return Err(issue(Topology("position root must attach to an owned parent member".into())));
        }
        let location = index.resolve_strict(child.guid, &child.path).map_err(|error| issue(index_failure(error)))?;
        let resolved = children.get(&location.relative).ok_or_else(|| issue(Missing))?;
        let source = &resolved.template;
        let mut map = HashMap::new();
        for member in &members {
            let member_link = link(member);
            let matched = index.resolve_strict(member_link.source.guid, &member_link.source.path).map_err(|error| issue(index_failure(error)))?;
            if matched != location || member_link.source.guid != child.guid || map.insert(member_link.source_entity_id, member.stable_id).is_some() {
                return Err(issue(Mapping(format!("mismatched child or duplicate member {}", member.stable_id))));
            }
        }
        if map.get(&source.entities[0].stable_id) != Some(&position) || source.entities.len() != members.len()
            || source.entities.iter().any(|record| !map.contains_key(&record.stable_id))
        {
            return Err(issue(Topology("child root or membership changed".into())));
        }
        for raw in &source.entities {
            let mut upstream = raw.clone();
            let id = map[&upstream.stable_id];
            let member = &authored.entities[ids[&id]];
            let hop = NestedPrefabHop { position_id: position, child: location.into(), child_member: raw.stable_id };
            info.origins.insert(id, Arc::new(Origin { hop, bases: resolved.bases.clone(), next: resolved.nested.as_ref().and_then(|info| info.origins.get(&raw.stable_id)).cloned() }));
            upstream.prefab_link = None;
            remap_prefab_record_references(&mut upstream, &map);
            upstream.stable_id = id;
            if id == position {
                (upstream.parent_id, upstream.sibling_index, upstream.translation) = (member.parent_id, member.sibling_index, member.translation);
                if let Some(rect) = &mut upstream.rect_transform {
                    rect.anchored_position = member.rect_transform.map_or([0.0; 2], |rect| rect.anchored_position);
                }
            } else if (upstream.parent_id, upstream.sibling_index) != (member.parent_id, member.sibling_index) {
                return Err(issue(Topology(format!("child hierarchy changed at member {id}"))));
            }
            let stored = &mut info.authored.entities[ids[&id]];
            let merged = &mut effective.entities[ids[&id]];
            crate::prefab_diff::legacy::repair_references(stored, raw, &upstream);
            merged.fixed_joint_3d = stored.fixed_joint_3d;
            merged.hinge_joint_3d = stored.hinge_joint_3d;
            merged.distance_joint_3d = stored.distance_joint_3d;
            merged.spring_joint_3d = stored.spring_joint_3d;
            merged.prismatic_joint_3d = stored.prismatic_joint_3d;
            merged.configurable_joint_3d = stored.configurable_joint_3d;
            merged.sprite_skin_2d.clone_from(&stored.sprite_skin_2d);
            inherit_with_keys(merged, &upstream, true).map_err(|error| issue(Corrupt(error.to_string())))?;
            crate::prefab_diff::validate_physics(member, merged).map_err(|error| issue(Corrupt(error.to_string())))?;
            if stored.prefab_link != merged.prefab_link { stored.prefab_link.clone_from(&merged.prefab_link); }
            info.inherited.insert(id, upstream);
        }
        info.positions.insert(position, NestedPrefabPosition { root_id: position, name: effective.entities[ids[&root.stable_id]].name.clone(), child: location.into(), members: map.into_iter().collect() });
    }
    if let Some(position) = info.positions.values().next() {
        for prefab in [&info.authored, &effective] {
            references_closed(&prefab.entities).map_err(|failure| NestedPrefabIssue {
                parent: parent.clone(), position: position.root_id, child: position.child.clone(), failure,
            })?;
        }
    }
    Ok((info, effective))
}

/// Replace one field on a parent-space record and track just the authored edit.
pub(crate) fn edit_member(record: &mut EntityRecord, inherit: &EntityRecord, ids: &HashMap<u64, u64>, field: &PrefabFieldId, value: Option<&PrefabFieldValue>) -> Result<(), crate::prefab_diff::PrefabDiffError> {
    let before = record.clone();
    write_raw(record, field.as_str(), value)?;
    track_member_edit(&before, record, inherit, ids, [field])
}

pub(crate) fn track_member_edit<'a>(before: &EntityRecord, record: &mut EntityRecord, inherit: &EntityRecord, ids: &HashMap<u64, u64>, fields: impl IntoIterator<Item = &'a PrefabFieldId>) -> Result<(), crate::prefab_diff::PrefabDiffError> {
    let mut keys = track_prefab_edits(before, record, Some(inherit), ids)?.overridden_fields;
    for field in fields {
        if read_prefab_field(record, field)? == read_prefab_field(inherit, field)? { keys.remove(field.as_str()); }
    }
    record.prefab_link.as_mut().expect("nested member").overridden_fields = keys;
    Ok(())
}

/// Resolved position identity for a member of a scene instance. Stored records can
/// supply the position even when its source is unavailable.
#[derive(Clone, Debug)]
pub struct SceneNestedPrefabPosition {
    pub parent: PrefabSourceRef,
    pub position_id: u64,
    pub name: String,
    pub child: PrefabSourceRef,
    pub child_member: u64,
    pub ancestry: Vec<NestedPrefabHop>,
    pub scene_root: bevy_ecs::entity::Entity,
    pub issue: Option<NestedPrefabIssue>,
}

pub fn scene_position(world: &bevy_ecs::world::World, member: bevy_ecs::entity::Entity) -> Option<SceneNestedPrefabPosition> {
    use crate::{PrefabInstanceNode, PrefabSourceRegistry};
    let node = world.get::<PrefabInstanceNode>(member)?;
    let registry = world.get_resource::<PrefabSourceRegistry>()?;
    let entry = registry.get(&node.source)?;
    let authored = registry.nested_document(&node.source)?;
    let member_link = authored.entities.iter().find(|record| record.stable_id == node.source_entity_id)?.prefab_link.as_ref()?;
    let root = authored.entities.iter().find(|record| record.stable_id == member_link.instance_root_id)?;
    #[allow(deprecated)]
    let scene_root = world.iter_entities().find(|entity| entity.get::<PrefabInstanceNode>().is_some_and(|candidate| {
        candidate.instance_root == node.instance_root && candidate.source_entity_id == root.stable_id
    }))?.id();
    let position = entry.nested.as_ref().and_then(|nested| nested.positions.get(&root.stable_id));
    Some(SceneNestedPrefabPosition {
        parent: entry.state.resolved_source().unwrap_or_else(|| node.source.clone()),
        position_id: root.stable_id,
        name: position.map_or_else(|| root.name.clone(), |position| position.name.clone()),
        child: position.map_or_else(|| member_link.source.clone(), |position| position.child.clone()),
        child_member: member_link.source_entity_id,
        ancestry: entry.nested.as_ref().map(|info| info.ancestry(node.source_entity_id)).unwrap_or_default(),
        scene_root,
        issue: entry.nested_issue.clone(),
    })
}

/// Build a single scene history transaction that clears the outer overrides of a position.
pub fn revert_scene_position(world: &mut bevy_ecs::world::World, member: bevy_ecs::entity::Entity) -> Result<crate::TransactionBatch, String> {
    use crate::{PrefabInstanceNode, PrefabSourceRegistry, SceneOp, TransactionBatch};
    let position = scene_position(world, member).ok_or("Select a nested scene member")?;
    if let Some(issue) = position.issue { return Err(issue.to_string()); }
    let selected = world.get::<PrefabInstanceNode>(member).expect("linked member");
    let outer = selected.instance_root;
    let registry = world.resource::<PrefabSourceRegistry>();
    let entry = registry.get(&selected.source).and_then(|entry| entry.nested.as_ref()).ok_or("Nested Prefab source unavailable")?;
    let ids: HashSet<_> = entry.positions[&position.position_id].members.values().copied().collect();
    let mut ops = Vec::new();
    for (entity, node) in world.query::<(bevy_ecs::entity::Entity, &PrefabInstanceNode)>().iter(world) {
        if node.instance_root != outer || !ids.contains(&node.source_entity_id) { continue; }
        for key in &node.overridden_fields {
            if crate::prefab_diff::is_override_metadata(key) { continue; }
            let field = key.parse::<PrefabFieldId>().map_err(|error| error.to_string())?;
            if let Some(component) = field.component_key() {
                if component == key {
                    ops.push(SceneOp::RevertPrefabComponent { entity_bits: entity.to_bits(), component_key: key.clone() });
                    continue;
                }
                if node.overridden_fields.contains(component) { continue; }
            }
            ops.push(SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: key.clone() });
        }
    }
    Ok(TransactionBatch { label: "Revert nested Prefab position in scene".into(), ops })
}
