//! Authored virtual-list archive conversion.

use super::EntityRecord;
use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, SerializedUiVirtualList, UiVirtualList};
use bevy_ecs::prelude::*;
use std::collections::HashSet;

pub(super) fn capture(world: &World, owner: Entity, binding: impl FnMut(RuntimeCanvasEntityBinding) -> CanvasEntityBinding) -> Option<SerializedUiVirtualList> {
    let mut list = world.get::<UiVirtualList>(owner)?.clone();
    list.normalize_values();
    Some(list.map_bindings(binding))
}

pub(super) fn resolve(record: &EntityRecord, binding: impl FnMut(CanvasEntityBinding) -> RuntimeCanvasEntityBinding) -> Option<UiVirtualList> {
    let mut list = record.ui_virtual_list.clone()?.map_bindings(binding);
    list.normalize_values();
    Some(list)
}

pub(super) fn needs_normalization(records: &[EntityRecord]) -> bool {
    let mut lists = records.iter().filter_map(|record| record.ui_virtual_list.as_ref()).peekable();
    if lists.peek().is_none() { return false; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    lists.any(|list| {
        let mut canonical = list.clone();
        canonical.normalize_values();
        canonical != *list || [list.scroll_rect, list.row_template].into_iter()
            .any(|binding| matches!(binding, CanvasEntityBinding::Entity(id) if !ids.contains(&id)))
    })
}

pub(super) fn normalize_records(records: &mut [EntityRecord]) {
    if !records.iter().any(|record| record.ui_virtual_list.is_some()) { return; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for list in records.iter_mut().filter_map(|record| record.ui_virtual_list.as_mut()) {
        list.normalize_values();
        for binding in [&mut list.scroll_rect, &mut list.row_template] {
            if let CanvasEntityBinding::Entity(id) = *binding && !ids.contains(&id) {
                *binding = CanvasEntityBinding::Missing(id);
            }
        }
    }
}
