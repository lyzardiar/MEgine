use super::{rgba, stretch_rect};
use crate::state::EditorState;
use me_ecs::{Entity, World};
use me_scene::{RectTransform, ScrollbarAxis, UiButton, UiDropdown, UiInputField, UiScrollbar, UiSlider, UiToggle};

pub(super) const CREATE: &str = "Menu_CreateUiScrollbar";
pub(crate) const ADD: &str = "AddComp_UiScrollbar";
pub(super) const TRACK_COLOR: [f32; 4] = rgba(0x262A31FF);
pub(super) const HANDLE_COLOR: [f32; 4] = rgba(0xB8C2D0FF);
pub(super) const CORNER_RADIUS: f32 = 3.0;

/// Rects for the track and its initial 25% handle, starting at the left or top edge.
pub(crate) fn scrollbar_template_rects(axis: ScrollbarAxis) -> (RectTransform, RectTransform) {
    let (track_size, handle) = match axis {
        ScrollbarAxis::Horizontal => ([200.0, 24.0], RectTransform {
            anchor_max: [0.0, 1.0], pivot: [0.0, 0.5], size_delta: [50.0, 0.0], ..stretch_rect()
        }),
        ScrollbarAxis::Vertical => ([24.0, 200.0], RectTransform {
            anchor_min: [0.0, 1.0], pivot: [0.5, 1.0], size_delta: [0.0, 50.0], ..stretch_rect()
        }),
    };
    (RectTransform { size_delta: track_size, ..Default::default() }, handle)
}

pub(crate) fn mount_blocker(state: &EditorState, world: &World, entity: Entity, command: &str) -> Option<&'static str> {
    match command {
        ADD if state.is_playing => Some("Read-only while playing"),
        ADD if state.locked_entities.contains(&entity.to_bits()) => Some("Entity is locked"),
        ADD if world.get::<UiButton>(entity).is_some() || world.get::<UiInputField>(entity).is_some() || world.get::<UiSlider>(entity).is_some()
            || world.get::<UiToggle>(entity).is_some() || world.get::<UiDropdown>(entity).is_some() => Some("Conflicts with an existing input control"),
        "Add2D_Button" | "AddComp_UiInputField" | "AddComp_UiSlider" | "AddComp_UiToggle" | "AddComp_UiDropdown"
            if world.get::<UiScrollbar>(entity).is_some() => Some("Conflicts with Scrollbar"),
        _ => None,
    }
}
