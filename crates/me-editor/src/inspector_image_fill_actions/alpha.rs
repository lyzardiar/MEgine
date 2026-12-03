//! Authored Hit Shape and source Alpha threshold transactions.

use super::*;

pub(crate) const PICK: &str = "UiImgHitShapePickBtn";
pub(crate) const FIELD: &str = "UiImgAlphaThreshold";
pub(crate) const NUMBER: &str = "CanvasEdit_UiImgAlphaThreshold";
pub(crate) const OVERRIDE: &str = "ui_image.alpha_hit_threshold";
pub(crate) const REVERT: &str = "RevertField_ui_image.alpha_hit_threshold";
pub(crate) const SHAPES: [&str; 2] = ["Rectangle", "Sprite Alpha"];
pub(crate) const DEFAULT_THRESHOLD: f32 = 0.05;

pub(crate) fn lock_reason(state: &EditorState, image: &UiImage) -> Option<&'static str> {
    match (image.raycast_target, image.draw_mode == SpriteDrawMode::Filled, state.is_playing) {
        (false, true, _) => Some("Enable Raycast Target and choose a draw mode other than Filled."),
        (false, false, _) => Some("Raycast Target is off."),
        (true, true, _) => Some("Filled uses Rectangle hit testing."),
        (true, false, true) => Some("Read-only in Play Mode."),
        _ => None,
    }
}

pub(crate) fn parse(text: &str) -> Option<f32> {
    let value = text.trim().parse::<f64>().ok()?;
    (0.0..=1.0).contains(&value).then_some(if value == 0.0 { 0.0 } else { value as f32 })
}

pub(super) fn edit_value(state: &EditorState, app: &App, entity: Entity) -> Option<f32> {
    let image = editable(state, app, entity)?;
    if lock_reason(state, image).is_some() { return None; }
    image.alpha_hit_threshold
}

pub(super) fn focus(state: &mut EditorState, app: &App, entity: Entity, control: &'static str) {
    state.focus_panel = FocusPanel::Inspector;
    if app.world.get::<me_scene::PrefabInstanceNode>(entity).is_some() {
        state.canvas_controls.focus = None;
        crate::inspector_panel::prefab::focus(state, control.to_owned());
    } else {
        state.canvas_controls.focus = Some(if control == NUMBER { FIELD } else { control }.to_owned());
    }
}

pub(super) fn write(state: &mut EditorState, app: &mut App, entity: Entity, threshold: Option<f32>) {
    let Some(mut image) = editable(state, app, entity).cloned() else { return; };
    if lock_reason(state, &image).is_some() || image.alpha_hit_threshold.map(f32::to_bits) == threshold.map(f32::to_bits) { return; }
    let label = if image.alpha_hit_threshold.is_some() && threshold.is_some() { "Edit UI Image Alpha Threshold" } else { "Edit UI Image Hit Shape" };
    image.alpha_hit_threshold = threshold;
    edit_components(state, app, entity, label, [Edit::Image(Some(image))]);
}
