//! Resolve authored Canvas references after the entity ID map is complete.

use super::EntityRecord;
use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, ScrollRect, UiButton, UiCanvas, UiInputField, UiNavigation};
use bevy_ecs::prelude::*;

pub(super) struct ResolvedCanvasBindings {
    canvas: Option<(RuntimeCanvasEntityBinding, RuntimeCanvasEntityBinding)>,
    navigation: Option<UiNavigation>,
    scroll: Option<ScrollRect>,
    input: Option<UiInputField>,
}

pub(super) fn resolve(record: &EntityRecord, target: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> ResolvedCanvasBindings {
    let binding = |value: CanvasEntityBinding| match value.resolve_with(&target) {
        RuntimeCanvasEntityBinding::Missing(id) if matches!(value, CanvasEntityBinding::Entity(_)) => RuntimeCanvasEntityBinding::Missing(missing_id(id)),
        resolved => resolved,
    };
    ResolvedCanvasBindings {
        canvas: record.ui_canvas.map(|canvas| (canvas.camera_binding.resolve_with(&target), binding(canvas.first_selected))),
        navigation: record.ui_navigation.map(|nav| nav.map_bindings(binding)),
        scroll: record.ui_scroll_rect.map(|scroll| scroll.map_bindings(binding)),
        input: record.ui_input_field.clone().map(|input| input.map_bindings(binding)),
    }
}

impl ResolvedCanvasBindings {
    pub(super) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if let Some((camera, first)) = self.canvas {
            let mut canvas = owner.get_mut::<UiCanvas>().expect("Canvas inserted in first pass");
            canvas.camera_binding = camera;
            canvas.first_selected = first;
        }
        if let Some(navigation) = self.navigation { owner.insert(navigation); }
        if let Some(scroll) = self.scroll { owner.insert(scroll); }
        if let Some(input) = self.input { owner.insert(input); }
    }
}

pub(super) fn upgrade_legacy_button(button: &mut UiButton) {
    if button.hovered_color == button.normal_color { button.focused_color = button.normal_color; }
}
