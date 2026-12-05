use super::*;
use me_ui::UiRect;

#[derive(Clone, Copy, Debug)]
pub(crate) struct AlphaDrag { owner: Entity, rect: UiRect, value: f32 }

impl AlphaDrag {
    pub(crate) fn begin(state: &EditorState, app: &App, rect: UiRect) -> bool {
        let Some(owner) = state.inspected_entity().filter(|&e| editable(state, e)) else { return false };
        let Some(source) = app.world.get::<UiDragSource>(owner) else { return false };
        state.canvas_controls.drag_drop_alpha.set(Some(Self { owner, rect, value: source.preview_alpha }));
        true
    }

    pub(crate) fn preview(state: &EditorState, e: Entity) -> Option<f32> {
        state.canvas_controls.drag_drop_alpha.get().filter(|drag| drag.owner == e).map(|drag| drag.value)
    }

    pub(crate) fn update(state: &EditorState, x: f32) {
        if let Some(mut drag) = state.canvas_controls.drag_drop_alpha.get() {
            drag.value = ((x - drag.rect.x) / drag.rect.width.max(1.0)).clamp(0.0, 1.0);
            state.canvas_controls.drag_drop_alpha.set(Some(drag));
        }
    }

    pub(crate) fn finish(state: &mut EditorState, app: &mut App, x: f32, save: bool) {
        if save { Self::update(state, x); }
        if let Some(drag) = state.canvas_controls.drag_drop_alpha.take()
            && save && state.inspected_entity() == Some(drag.owner) {
            edit_source(state, app, drag.owner, |v| v.preview_alpha = drag.value);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ZoneColor { Normal, Accept, Reject, Disabled }

impl ZoneColor {
    pub(crate) const ALL: [Self; 4] = [Self::Normal, Self::Accept, Self::Reject, Self::Disabled];
    pub(crate) fn trigger(self) -> &'static str { match self { Self::Normal => "OpenColor_DropNormal", Self::Accept => "OpenColor_DropAccept", Self::Reject => "OpenColor_DropReject", Self::Disabled => "OpenColor_DropDisabled" } }
    pub(crate) fn label(self) -> &'static str { match self { Self::Normal => "Normal Color", Self::Accept => "Hover Accept", Self::Reject => "Hover Reject", Self::Disabled => "Disabled Color" } }
    pub(crate) fn get(self, zone: &UiDropZone) -> [f32; 4] {
        match self { Self::Normal => zone.normal_color, Self::Accept => zone.hover_accept_color, Self::Reject => zone.hover_reject_color, Self::Disabled => zone.disabled_color }
    }
    pub(crate) fn set(self, zone: &mut UiDropZone, rgba: [f32; 4]) {
        *match self { Self::Normal => &mut zone.normal_color, Self::Accept => &mut zone.hover_accept_color, Self::Reject => &mut zone.hover_reject_color, Self::Disabled => &mut zone.disabled_color } = rgba;
    }
    pub(crate) fn commit(self, state: &mut EditorState, app: &mut App, e: Entity, rgba: [f32; 4]) {
        edit_zone(state, app, e, |zone| self.set(zone, rgba));
    }
}
