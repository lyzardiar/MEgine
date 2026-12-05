//! Second-pass resolution for authored drag/drop references.

use bevy_ecs::{entity::Entity, world::EntityWorldMut};

use super::{EntityRecord, prefab_edit::put};
use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, UiDragSource, UiDropZone};

pub(super) struct ResolvedDragDrop(Option<UiDragSource>, Option<UiDropZone>);

pub(super) fn resolve(record: &EntityRecord, target: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> ResolvedDragDrop {
    let binding = |value: CanvasEntityBinding| match value.resolve_with(&target) {
        RuntimeCanvasEntityBinding::Missing(id) if matches!(value, CanvasEntityBinding::Entity(_)) => RuntimeCanvasEntityBinding::Missing(missing_id(id)),
        resolved => resolved,
    };
    let source = record.ui_drag_source.clone().map(|source| {
        let mut source = source.map_bindings(binding);
        source.normalize_values();
        source
    });
    let zone = record.ui_drop_zone.clone().map(|zone| {
        let mut zone = zone.map_bindings(binding);
        zone.normalize_values();
        zone
    });
    ResolvedDragDrop(source, zone)
}

pub(super) fn normalize(record: &mut EntityRecord) {
    if let Some(source) = &mut record.ui_drag_source { source.normalize_values(); }
    if let Some(zone) = &mut record.ui_drop_zone { zone.normalize_values(); }
}

pub(super) fn has_components(record: &EntityRecord) -> bool { record.ui_drag_source.is_some() || record.ui_drop_zone.is_some() }

impl ResolvedDragDrop {
    pub(super) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if let Some(value) = self.0 { owner.insert(value); }
        if let Some(value) = self.1 { owner.insert(value); }
    }

    pub(super) fn apply_changes(self, owner: &mut EntityWorldMut<'_>, before: &EntityRecord, after: &EntityRecord) {
        if before.ui_drag_source != after.ui_drag_source { put(owner, self.0); }
        if before.ui_drop_zone != after.ui_drop_zone { put(owner, self.1); }
    }
}
