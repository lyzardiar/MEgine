use super::{EntityRecord, SerializedSortingGroup};
use bevy_ecs::prelude::*;

pub(super) fn capture(world: &World, entity: Entity) -> Option<SerializedSortingGroup> {
    world.get::<SerializedSortingGroup>(entity).cloned()
}

pub(super) fn needs_normalization(record: &EntityRecord) -> bool {
    record.sorting_group.as_ref().is_some_and(|group| group.sorting_layer.trim().is_empty())
}

fn normalize(group: &mut SerializedSortingGroup) {
    if group.sorting_layer.trim().is_empty() { group.sorting_layer = "Default".into(); }
}

pub(super) fn normalize_record(record: &mut EntityRecord) {
    if let Some(group) = &mut record.sorting_group { normalize(group); }
}

pub(super) fn insert(entity: &mut EntityWorldMut<'_>, record: &EntityRecord) {
    if let Some(mut group) = record.sorting_group.clone() {
        normalize(&mut group);
        entity.insert(group);
    }
}
