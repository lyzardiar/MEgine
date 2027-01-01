//! Wave 1 TMP typography fields on UiText: numeric spacing & SDF Outline/Underlay effects fold.

use crate::canvas_ops::edit_components;
use crate::insp_widgets::{fmt_num, property_rows};
use crate::inspector_2d::{canvas_form, field_in_row};
use crate::inspector_2d_actions::object_locked;
use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_app::App;
use me_scene::{CanvasComponentEdit as Edit, UiText, UiTextRenderMode};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(crate) const CHAR_SPACING: &str = "UiTextCharSpacing";
pub(crate) const WORD_SPACING: &str = "UiTextWordSpacing";
pub(crate) const PARA_SPACING: &str = "UiTextParaSpacing";
pub(crate) const SDF_FOLD: &str = "Fold_UiTextSdfEffects";
pub(crate) const SDF_OUTLINE_W: &str = "UiTextSdfOutlineW";
pub(crate) const SDF_UNDERLAY_OFF_X: &str = "UiTextSdfUnderlayOffX";
pub(crate) const SDF_UNDERLAY_OFF_Y: &str = "UiTextSdfUnderlayOffY";
pub(crate) const SDF_UNDERLAY_SOFT: &str = "UiTextSdfUnderlaySoft";
const OUTLINE_COLOR_TOGGLE: &str = "UiTextSdfOutlineColorBtn";
const UNDERLAY_COLOR_TOGGLE: &str = "UiTextSdfUnderlayColorBtn";

const OUTLINE_PRESETS: [[f32; 4]; 4] = [
    [0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
    [1.0, 1.0, 1.0, 1.0],
    [0.95, 0.35, 0.35, 1.0],
];

const UNDERLAY_PRESETS: [[f32; 4]; 3] = [
    [0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.65],
    [0.05, 0.08, 0.14, 0.85],
];

pub(crate) fn is_field(field: &str) -> bool {
    matches!(
        field,
        CHAR_SPACING | WORD_SPACING | PARA_SPACING | SDF_OUTLINE_W | SDF_UNDERLAY_OFF_X | SDF_UNDERLAY_OFF_Y | SDF_UNDERLAY_SOFT
    )
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, text: &UiText) {
    // Compact numeric Spacing section directly mapped to UiText fields.
    let spacing_row = property_rows(tree, body, "UiTextSpacingCompactRow", "Spacing", 150.0, 3.0).1;
    for (id, value) in [
        (CHAR_SPACING, text.character_spacing),
        (WORD_SPACING, text.word_spacing),
        (PARA_SPACING, text.paragraph_spacing),
    ] {
        field_in_row(tree, state, spacing_row, id, &fmt_num(value), 20.0);
    }

    if text.render_mode != UiTextRenderMode::Sdf { return; }
    let open = !state.canvas_fields_folded.contains(SDF_FOLD);
    if !canvas_form::fold(tree, state, body, SDF_FOLD, "SDF Effects", open) { return; }

    let out_row = property_rows(tree, body, "UiTextSdfOutlineRow", "Outline", 110.0, 4.0).1;
    field_in_row(tree, state, out_row, SDF_OUTLINE_W, &fmt_num(text.sdf_outline_width), 20.0);
    let out_btn = kit::text_btn(
        tree, state, OUTLINE_COLOR_TOGGLE, None,
        if text.sdf_outline_color[3] > 0.01 { "Color ●" } else { "Color Off" },
        false, 20.0, false, text.sdf_outline_color[3] > 0.01, pk::TEXT,
    );
    tree.set_style(out_btn, UiStyle { padding: 3.0, flex_shrink: 0.0, ..tree.get(out_btn).unwrap().style });
    tree.add_child(out_row, out_btn);

    let off_row = property_rows(tree, body, "UiTextSdfUnderlayOffRow", "Underlay Off", 110.0, 4.0).1;
    field_in_row(tree, state, off_row, SDF_UNDERLAY_OFF_X, &fmt_num(text.sdf_underlay_offset[0]), 20.0);
    field_in_row(tree, state, off_row, SDF_UNDERLAY_OFF_Y, &fmt_num(text.sdf_underlay_offset[1]), 20.0);

    let soft_row = property_rows(tree, body, "UiTextSdfUnderlaySoftRow", "Underlay Soft", 110.0, 4.0).1;
    field_in_row(tree, state, soft_row, SDF_UNDERLAY_SOFT, &fmt_num(text.sdf_underlay_softness), 20.0);
    let ul_btn = kit::text_btn(
        tree, state, UNDERLAY_COLOR_TOGGLE, None,
        if text.sdf_underlay_color[3] > 0.01 { "Shadow ●" } else { "Shadow Off" },
        false, 20.0, false, text.sdf_underlay_color[3] > 0.01, pk::TEXT,
    );
    tree.set_style(ul_btn, UiStyle { padding: 3.0, flex_shrink: 0.0, ..tree.get(ul_btn).unwrap().style });
    tree.add_child(soft_row, ul_btn);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == SDF_FOLD {
        if !state.canvas_fields_folded.remove(SDF_FOLD) { state.canvas_fields_folded.insert(SDF_FOLD); }
        return true;
    }
    if let Some(field) = name.strip_prefix("CanvasEdit_") && is_field(field) {
        let Some(entity) = state.inspected_entity() else { return true; };
        if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
        let Some(text) = app.world.get::<UiText>(entity) else { return true; };
        let value = match field {
            CHAR_SPACING => text.character_spacing,
            WORD_SPACING => text.word_spacing,
            PARA_SPACING => text.paragraph_spacing,
            SDF_OUTLINE_W => text.sdf_outline_width,
            SDF_UNDERLAY_OFF_X => text.sdf_underlay_offset[0],
            SDF_UNDERLAY_OFF_Y => text.sdf_underlay_offset[1],
            _ => text.sdf_underlay_softness,
        };
        state.numeric_draft = value.to_string();
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = true;
        return true;
    }
    if !matches!(name, OUTLINE_COLOR_TOGGLE | UNDERLAY_COLOR_TOGGLE) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
    let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true; };
    if name == OUTLINE_COLOR_TOGGLE {
        let idx = OUTLINE_PRESETS.iter().position(|&c| c == text.sdf_outline_color).map_or(1, |i| (i + 1) % OUTLINE_PRESETS.len());
        text.sdf_outline_color = OUTLINE_PRESETS[idx];
    } else {
        let idx = UNDERLAY_PRESETS.iter().position(|&c| c == text.sdf_underlay_color).map_or(1, |i| (i + 1) % UNDERLAY_PRESETS.len());
        text.sdf_underlay_color = UNDERLAY_PRESETS[idx];
    }
    edit_components(state, app, entity, "Edit Text SDF Effect", [Edit::Text(Some(text))]);
    true
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !is_field(field) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
    let Ok(v) = state.numeric_draft.trim().parse::<f32>() else { return true; };
    if !v.is_finite() { return true; }
    let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true; };
    let before = text.clone();
    match field {
        CHAR_SPACING => text.character_spacing = v.clamp(-64.0, 256.0),
        WORD_SPACING => text.word_spacing = v.clamp(-64.0, 256.0),
        PARA_SPACING => text.paragraph_spacing = v.clamp(-64.0, 256.0),
        SDF_OUTLINE_W => text.sdf_outline_width = v.clamp(0.0, 32.0),
        SDF_UNDERLAY_OFF_X => text.sdf_underlay_offset[0] = v.clamp(-16.0, 16.0),
        SDF_UNDERLAY_OFF_Y => text.sdf_underlay_offset[1] = v.clamp(-16.0, 16.0),
        SDF_UNDERLAY_SOFT => text.sdf_underlay_softness = v.clamp(0.0, 32.0),
        _ => {}
    }
    if text != before {
        edit_components(state, app, entity, "Edit Text Typography", [Edit::Text(Some(text))]);
    }
    true
}
