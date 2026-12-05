//! Scene storage for validated virtual-list script commands.

use crate::{InputContentType, SceneName, UiInputField, UiVirtualList, VirtualListRowInstance, VirtualListRuntimeData, VirtualRowKey, VirtualRowRecord, VirtualRowValue};
use me_ecs::{Entity, ParentEntity, SceneActive, World, sibling_sort_key};
use me_script::virtual_list_api::{ScriptVirtualRowIdentity, ScriptVirtualRowRecord, ScriptVirtualRowValue, VirtualListCommand};
use me_ui::virtual_list_math::MAX_VIRTUAL_LIST_ITEMS;
use std::collections::{HashMap, HashSet};

const _: () = assert!(MAX_VIRTUAL_LIST_ITEMS == me_script::virtual_list_api::MAX_SCRIPT_VIRTUAL_LIST_ITEMS);

pub(super) fn count(world: &World, list: Entity) -> Option<usize> {
    let authored = world.get::<UiVirtualList>(list)?;
    Some(world.get::<VirtualListRuntimeData>(list).map_or_else(|| static_count(authored), |data| data.items.len()))
}

pub(super) fn keys(world: &World, list: Entity) -> Option<HashSet<String>> {
    let authored = world.get::<UiVirtualList>(list)?;
    Some(match world.get::<VirtualListRuntimeData>(list) {
        Some(data) => data.key_to_index.keys().map(|key| key.0.clone()).collect(),
        None => (0..static_count(authored)).map(|index| VirtualRowKey::for_index(index).0).collect(),
    })
}

fn static_count(list: &UiVirtualList) -> usize { (list.item_count as usize).min(MAX_VIRTUAL_LIST_ITEMS) }

pub(super) fn identity(world: &World, mut entity: Entity) -> Option<ScriptVirtualRowIdentity> {
    let mut row = None;
    // Check effective activity through the full ancestor chain, including the list.
    for _ in 0..world.entities().len() {
        let node = world.get_entity(entity).ok()?;
        if node.get::<SceneActive>().is_some_and(|active| !active.0) { return None; }
        if row.is_none() && let Some(instance) = node.get::<VirtualListRowInstance>() {
            if instance.generation == 0 { return None; }
            row = Some(ScriptVirtualRowIdentity { list_entity: instance.list_owner, row_entity: entity,
                key: instance.bound_key.as_ref()?.0.clone(), index: instance.bound_index?, generation: instance.generation });
        }
        let Some(parent) = node.get::<ParentEntity>() else { return row; };
        entity = parent.0;
    }
    None
}

#[allow(deprecated, reason = "the script host has immutable access to the scene World")]
pub(super) fn find_child(world: &World, row: Entity, name: &str) -> Option<Entity> {
    if world.get::<VirtualListRowInstance>(row).is_none() { return None; }
    let mut children = HashMap::<Entity, Vec<Entity>>::new();
    for node in world.iter_entities() {
        if let Some(parent) = node.get::<ParentEntity>() { children.entry(parent.0).or_default().push(node.id()); }
    }
    let mut seen = HashSet::from([row]);
    let mut pending = Vec::new();
    let mut push_children = |parent, pending: &mut Vec<Entity>| {
        if let Some(mut children) = children.remove(&parent) {
            children.sort_unstable_by_key(|&child| sibling_sort_key(child, world.get(child), world.get(child)));
            pending.extend(children.into_iter().rev());
        }
    };
    push_children(row, &mut pending);
    while let Some(child) = pending.pop() {
        if !seen.insert(child) { continue; }
        if world.get::<SceneName>(child).is_some_and(|child_name| child_name.0 == name) { return Some(child); }
        push_children(child, &mut pending);
    }
    None
}

pub(super) fn password_mask(world: &World, control: Entity, text: &str) -> Option<String> {
    let field = world.get::<UiInputField>(control)?;
    (field.content_type == InputContentType::Password).then(|| {
        me_ui::text_edit::TextEdit::default().display(text, me_ui::text_edit::InputContentType::Password, true).text
    })
}

pub(super) fn apply(world: &mut World, list: Entity, command: VirtualListCommand) -> bool {
    let Some(authored) = world.get::<UiVirtualList>(list) else { return false; };
    if let Some(mut data) = world.get_mut::<VirtualListRuntimeData>(list) {
        return apply_data(&mut data, command);
    }
    let static_count = static_count(authored);
    let mut data = VirtualListRuntimeData::default();
    if matches!(command, VirtualListCommand::Clear) {
        data.data_revision = u64::from(static_count != 0);
    } else {
        data.items = (0..static_count).map(|index| VirtualRowRecord {
            key: VirtualRowKey::for_index(index), interactable: true, fields: Default::default(),
        }).collect();
        rebuild_index(&mut data);
        data.payload_revisions = data.items.iter().map(|item| (item.key.clone(), 0)).collect();
        let explicit_source = matches!(command, VirtualListCommand::Set(_));
        if !apply_data(&mut data, command) && !explicit_source { return false; }
    }
    world.entity_mut(list).insert(data);
    true
}

fn apply_data(data: &mut VirtualListRuntimeData, command: VirtualListCommand) -> bool {
    let revision = data.data_revision.saturating_add(1);
    match command {
        VirtualListCommand::Set(items) => {
            let items: Vec<_> = items.into_iter().map(scene_record).collect();
            if items == data.items { return false; }
            data.payload_revisions = items.iter().map(|item| {
                let unchanged = data.key_to_index.get(&item.key).is_some_and(|&index| data.items[index] == *item);
                let payload = if unchanged { data.payload_revisions.get(&item.key).copied().unwrap_or(0) } else { revision };
                (item.key.clone(), payload)
            }).collect();
            data.items = items;
        }
        VirtualListCommand::Insert(index, item) => {
            let item = scene_record(item);
            if data.items.len() >= MAX_VIRTUAL_LIST_ITEMS || data.key_to_index.contains_key(&item.key) { return false; }
            data.payload_revisions.insert(item.key.clone(), revision);
            data.items.insert(index.min(data.items.len()), item);
        }
        VirtualListCommand::Update(item) => {
            let item = scene_record(item);
            let Some(&index) = data.key_to_index.get(&item.key) else { return false; };
            let payload = data.payload_revisions.entry(item.key.clone()).or_default();
            *payload = payload.saturating_add(1);
            data.items[index] = item;
            data.data_revision = revision;
            return true;
        }
        VirtualListCommand::Remove(key) => {
            let key = VirtualRowKey(key);
            let Some(&index) = data.key_to_index.get(&key) else { return false; };
            data.items.remove(index);
            data.payload_revisions.remove(&key);
        }
        VirtualListCommand::Move(key, index) => {
            let Some(&from) = data.key_to_index.get(&VirtualRowKey(key)) else { return false; };
            let to = index.min(data.items.len() - 1);
            if from == to { return false; }
            let item = data.items.remove(from);
            data.items.insert(to, item);
        }
        VirtualListCommand::Clear => {
            if data.items.is_empty() { return false; }
            data.items.clear();
            data.payload_revisions.clear();
        }
        VirtualListCommand::Scroll(_) => return false,
    }
    rebuild_index(data);
    data.data_revision = revision;
    true
}

fn rebuild_index(data: &mut VirtualListRuntimeData) {
    data.key_to_index.clear();
    data.key_to_index.extend(data.items.iter().enumerate().map(|(index, item)| (item.key.clone(), index)));
}

fn scene_record(item: ScriptVirtualRowRecord) -> VirtualRowRecord {
    VirtualRowRecord { key: VirtualRowKey(item.key), interactable: item.interactable, fields: item.fields.into_iter().map(|(name, value)| {
        let value = match value {
            ScriptVirtualRowValue::Bool(value) => VirtualRowValue::Bool(value),
            ScriptVirtualRowValue::I32(value) => VirtualRowValue::I32(value),
            ScriptVirtualRowValue::F32(value) => VirtualRowValue::F32(value),
            ScriptVirtualRowValue::Text(value) => VirtualRowValue::Text(value),
            ScriptVirtualRowValue::Color(value) => VirtualRowValue::Color(value),
            ScriptVirtualRowValue::Sprite { guid, path, slice_id } => VirtualRowValue::Sprite { guid, path, slice_id },
        };
        (name, value)
    }).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::SiblingIndex;

    #[test]
    fn virtual_list_script_writes_keep_payload_and_slot_identity_independent() {
        let mut world = World::new();
        let list = world.spawn(UiVirtualList { item_count: 2, ..Default::default() }).id();
        let key = VirtualRowKey::for_index(0);
        let row = world.spawn((ParentEntity(list), SceneActive(true), VirtualListRowInstance {
            list_owner: list, bound_key: Some(key.clone()), bound_index: Some(0), generation: 2, slot_serial: 1,
        })).id();
        assert_eq!(count(&world, list), Some(2));
        assert!(apply(&mut world, list, VirtualListCommand::Insert(0, ScriptVirtualRowRecord {
            key: "new".into(), interactable: true, fields: Default::default(),
        })));
        let data = world.get::<VirtualListRuntimeData>(list).unwrap();
        assert_eq!(data.key_to_index[&key], 1);
        assert_eq!(data.payload_revisions[&key], 0);
        assert!(apply(&mut world, list, VirtualListCommand::Update(ScriptVirtualRowRecord {
            key: key.0.clone(), interactable: false, fields: Default::default(),
        })));
        let data = world.get::<VirtualListRuntimeData>(list).unwrap();
        assert_eq!(data.payload_revisions[&key], 1);
        assert_eq!(identity(&world, row).unwrap().generation, 2);
        assert!(apply(&mut world, list, VirtualListCommand::Clear));
        assert_eq!(count(&world, list), Some(0));
        assert_eq!(world.get::<UiVirtualList>(list).unwrap().item_count, 2);
    }

    #[test]
    fn virtual_list_script_reads_name_preorder_within_the_requested_row() {
        let mut world = World::new();
        let list = world.spawn_empty().id();
        let instance = VirtualListRowInstance { list_owner: list, bound_key: Some(VirtualRowKey::for_index(0)), bound_index: Some(0), generation: 2, slot_serial: 1 };
        let row = world.spawn((ParentEntity(list), instance.clone())).id();
        let other = world.spawn((ParentEntity(list), instance)).id();
        world.spawn((ParentEntity(other), SceneName("Button".into())));
        world.spawn((ParentEntity(row), SceneName("Button".into()), SiblingIndex(1)));
        let branch = world.spawn((ParentEntity(row), SiblingIndex(0))).id();
        let nested = world.spawn((ParentEntity(branch), SceneName("Button".into()))).id();
        assert_eq!(find_child(&world, row, "Button"), Some(nested));
        assert_eq!(find_child(&world, list, "Button"), None);
        assert_eq!(identity(&world, nested).unwrap().row_entity, row);
        world.entity_mut(nested).insert(UiInputField { content_type: InputContentType::Password, ..Default::default() });
        assert_eq!(password_mask(&world, nested, "私密").as_deref(), Some("••"));
        world.entity_mut(list).insert(SceneActive(false));
        assert_eq!(identity(&world, nested), None);
    }
}
