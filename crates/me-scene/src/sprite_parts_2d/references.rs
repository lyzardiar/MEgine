//! Shared Sprite Skin stores a document ID, even in snapshots keyed by ECS handles.
use super::*;
use crate::format::{EntityRecord, SceneFormatError};

pub(crate) fn root_id(record: &EntityRecord) -> Option<u64> {
    Some(record.sprite_skin_2d.as_ref()?.shared_member?.group_root_id)
}

pub(crate) fn prefab_roots(records: &[EntityRecord]) -> Result<HashMap<u64, u64>, SceneFormatError> {
    if !records.iter().any(|row| root_id(row).is_some()) { return Ok(HashMap::new()); }
    let mut sources = HashMap::with_capacity(records.len());
    let mut parents = HashMap::with_capacity(records.len());
    for row in records {
        let id = row.snapshot_record_id.unwrap_or(row.stable_id);
        if sources.insert(id, row.stable_id).is_some() { return Err(SceneFormatError::DuplicateEntityId(id)); }
        if parents.insert(row.stable_id, row.parent_id).is_some() { return Err(SceneFormatError::DuplicateEntityId(row.stable_id)); }
    }
    for row in records {
        let Some(root) = root_id(row) else { continue; };
        let found = std::iter::successors(row.parent_id, |id| parents.get(id).copied().flatten()).take(records.len())
            .any(|id| row.stable_id != id && sources.get(&root) == Some(&id));
        if !found {
            return Err(SceneFormatError::InvalidPrefab(format!("entity {}: sprite_skin_2d.binding requires ancestor {root} in the template", row.stable_id)));
        }
    }
    Ok(sources)
}

pub(crate) fn ancestor(world: &World, mut entity: Entity, root_id: u64) -> Option<Entity> {
    let mut visited = HashSet::new();
    while visited.insert(entity) {
        if world.get::<SceneRecordId>(entity).is_some_and(|id| id.0 == root_id) { return Some(entity); }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}

pub(crate) fn remap_live(world: &mut World, entities: &[Entity], ids: &HashMap<u64, u64>) {
    if ids.is_empty() { return; }
    for &entity in entities {
        if let Some(mut skin) = world.get_mut::<SpriteSkin2D>(entity)
            && let Some(id) = skin.shared_member.and_then(|member| ids.get(&member.group_root_id))
        {
            skin.shared_member.as_mut().unwrap().group_root_id = *id;
        }
    }
}
