//! Source Alpha hit settings in the UI Image Inspector.

use super::*;
use me_ecs::{Entity, World};
use me_ui_bridge::{CanvasImageAlphaSourceIssue, CanvasImageAlphaUnavailable, CanvasMaskAssets, CanvasRuntime};
use actions::alpha::{FIELD, NUMBER, PICK, SHAPES, lock_reason, parse};
use crate::state::FocusedInput;

pub(crate) const SOURCE_WARNING: &str = "UiImgAlphaSourceWarning";
pub(crate) const RANGE_ERROR: &str = "UiImgAlphaThresholdError";
pub(crate) const LOCK_REASON: &str = "UiImgAlphaHitLocked";

pub(crate) fn unavailable(world: &World, entity: Entity, image: &UiImage) -> bool {
    if image.alpha_hit_threshold.is_none() || !image.raycast_target || image.draw_mode == SpriteDrawMode::Filled { return false; }
    let failure = CanvasMaskAssets::image_alpha(world, image).err();
    failure.is_some_and(|reason| !matches!(reason, CanvasImageAlphaUnavailable::Unpublished))
        || world.get_resource::<CanvasRuntime>().and_then(|runtime| runtime.frame().image_alpha_source(entity))
            .is_some_and(|source| matches!(source, Err(CanvasImageAlphaSourceIssue::MissingAnimationFrame)))
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, image: &UiImage, width: f32, unavailable: bool) {
    let reason = lock_reason(state, image);
    let inner = inner_width(tree, body, width);
    let shape = SHAPES[usize::from(image.alpha_hit_threshold.is_some())];
    let row = picker(tree, state, body, PICK, "Hit Shape", shape);
    if reason.is_some() {
        let choice = *tree.get(row).unwrap().children.last().unwrap();
        disable(tree, choice);
    }

    if let Some(value) = image.alpha_hit_threshold { threshold(tree, state, body, width, Some(value), reason.is_none(), unavailable); }
    if let Some(reason) = reason { canvas_binding_ui::wrapped_label(tree, body, LOCK_REASON, reason, pk::MUTED, inner); }
}

pub(crate) fn threshold(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, value: Option<f32>, enabled: bool, unavailable: bool) {
    let inner = inner_width(tree, body, width);
    let row = canvas_binding_ui::property_row(tree, body, "UiImgAlphaThresholdRow", "Alpha Threshold");
    let active = enabled && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(FIELD);
    let invalid = active && !(state.canvas_replace_draft && state.numeric_draft == MIXED) && parse(&state.numeric_draft).is_none();
    let input = field_box(tree, NUMBER, enabled && state.hovered == NUMBER);
    let style = tree.get(input).unwrap().style;
    let focused = enabled && (active || state.canvas_controls.focus.as_deref() == Some(FIELD));
    let border_color = if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color };
    tree.set_style(input, UiStyle { clip_children: true, border_color, ..style });
    let value = value.map_or_else(|| MIXED.into(), |v| v.to_string());
    number_content(tree, state, input, NUMBER, &value, active, if width < 260.0 { inner } else { (inner - 110.0).max(16.0) });
    tree.add_child(row, input);
    if !enabled { disable(tree, input); }
    if invalid && state.canvas_controls.image_fill.show_error {
        canvas_binding_ui::wrapped_label(tree, body, RANGE_ERROR, "Enter a finite number from 0 to 1.", pk::ERR, inner);
    }
    if unavailable {
        canvas_binding_ui::wrapped_label(tree, body, SOURCE_WARNING, "Sprite alpha unavailable. Image pointer hits pass through.", pk::WARN, inner);
    }
}

pub(super) fn disable(tree: &mut UiTree, id: UiNodeId) {
    let node = tree.get_mut(id).unwrap();
    node.kind = WidgetKind::Panel;
    node.style.hit_test_transparent = true;
    node.style.border_color = pk::INPUT_BORDER;
}
