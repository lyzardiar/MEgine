//! CanvasScaler Inspector extensions: ConstantPhysicalSize fields and Unity-style Match W↔H slider.

use crate::canvas_ops::edit_components;
use crate::inspector_2d::{field_in_row, number};
use crate::inspector_2d_actions::{object_locked, screen_match};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, CanvasScaleMode, CanvasScaler};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const MATCH_SLIDER: &str = "CanvasMatchSlider";
const MATCH_PRESETS: [(&str, f32); 3] = [("W", 0.0), ("½", 0.5), ("H", 1.0)];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, scaler: &CanvasScaler) {
    use screen_match::{MATCH, SCALE, label};
    super::picker(tree, state, body, SCALE, "UI Scale Mode", label(SCALE, scaler.scale_mode));
    match scaler.scale_mode {
        CanvasScaleMode::ConstantPixelSize => {
            number(tree, state, body, "CanvasFactor", "Scale Factor", scaler.scale_factor);
        }
        CanvasScaleMode::ConstantPhysicalSize => {
            number(tree, state, body, "CanvasFallbackDpi", "Fallback DPI", scaler.fallback_screen_dpi);
            number(tree, state, body, "CanvasSpriteDpi", "Default Sprite DPI", scaler.default_sprite_dpi);
            number(tree, state, body, "CanvasFactor", "Scale Factor", scaler.scale_factor);
            number(tree, state, body, "CanvasRefPpu", "Ref PPU", scaler.reference_pixels_per_unit);
        }
        CanvasScaleMode::ScaleWithScreenSize | CanvasScaleMode::Expand | CanvasScaleMode::Shrink => {
            super::pair(tree, state, body, ["RefResX", "RefResY"], "Ref Resolution", scaler.reference_resolution);
            super::picker(tree, state, body, MATCH, "Screen Match Mode", label(MATCH, scaler.scale_mode));
            if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize {
                match_slider_row(tree, app, state, body, entity, scaler);
            }
        }
    }
}

fn match_slider_row(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, _entity: Entity, scaler: &CanvasScaler) {
    let t = scaler.match_width_or_height.clamp(0.0, 1.0);
    let row = crate::insp_widgets::property_rows(tree, body, "CanvasMatchRow", "Match W ↔ H", 120.0, 4.0).1;
    let bar = tree.spawn(MATCH_SLIDER, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row,
        align_items: Some(Align::Center),
        gap: 3.0,
        height: Some(22.0),
        flex_grow: 1.0,
        width: Some(0.0),
        ..Default::default()
    });
    let w_lbl = kit::text(tree, "CanvasMatchSlider::W", "W", 10.5, if t < 0.25 { pk::HI } else { pk::MUTED }, FontKind::SansSemibold, Some(11.0));
    tree.add_child(bar, w_lbl);

    let track_w = 58.0;
    let track = tree.spawn("CanvasMatchSlider::Track", WidgetKind::Panel, UiStyle {
        width: Some(track_w),
        height: Some(16.0),
        flex_shrink: 0.0,
        ..Default::default()
    });
    let rail = tree.spawn("CanvasMatchSlider::Rail", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 6.0]),
        width: Some(track_w),
        height: Some(4.0),
        corner_radius: 2.0,
        fill_color: pk::INPUT_BORDER,
        hit_test_transparent: true,
        ..Default::default()
    });
    let fill = tree.spawn("CanvasMatchSlider::Fill", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 6.0]),
        width: Some((track_w * t).max(2.0)),
        height: Some(4.0),
        corner_radius: 2.0,
        fill_color: pk::IC_CANVAS,
        hit_test_transparent: true,
        ..Default::default()
    });
    let thumb = tree.spawn("CanvasMatchSlider::Thumb", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([(track_w * t - 5.0).clamp(0.0, track_w - 10.0), 3.0]),
        width: Some(10.0),
        height: Some(10.0),
        corner_radius: 5.0,
        fill_color: pk::HI,
        hit_test_transparent: true,
        ..Default::default()
    });
    tree.add_child(track, rail);
    tree.add_child(track, fill);
    tree.add_child(track, thumb);
    tree.add_child(bar, track);

    let h_lbl = kit::text(tree, "CanvasMatchSlider::H", "H", 10.5, if t > 0.75 { pk::HI } else { pk::MUTED }, FontKind::SansSemibold, Some(10.0));
    tree.add_child(bar, h_lbl);
    tree.add_child(row, bar);

    // Keep CanvasEdit_CanvasMatch numeric field ID compatible.
    field_in_row(tree, state, row, "CanvasMatch", &crate::insp_widgets::fmt_num(scaler.match_width_or_height), 22.0);
    let numeric = *tree.get(row).unwrap().children.last().unwrap();
    tree.set_style(numeric, UiStyle { width: Some(42.0), flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(numeric).unwrap().style });

    // Quick W / 0.5 / H buttons
    let presets = kit::row(tree, "CanvasMatchPresets", 18.0, 3.0, [0.0; 2]);
    for (idx, (lbl, val)) in MATCH_PRESETS.into_iter().enumerate() {
        let id = format!("CanvasMatchPreset_{idx}");
        let active = (t - val).abs() < 0.01;
        let btn = kit::text_btn(tree, state, &id, None, lbl, false, 18.0, false, active, pk::TEXT);
        tree.set_style(btn, UiStyle { flex_grow: 1.0, width: Some(0.0), padding: 2.0, ..tree.get(btn).unwrap().style });
        tree.add_child(presets, btn);
    }
    tree.add_child(body, presets);

    // Live scale preview readout
    let [cur_w, cur_h] = current_viewport_size(app);
    let [ref_w, ref_h] = scaler.reference_resolution;
    if ref_w > 0.0 && ref_h > 0.0 && cur_w > 0.0 && cur_h > 0.0 {
        let lw = (cur_w / ref_w).log2();
        let lh = (cur_h / ref_h).log2();
        let factor = 2.0_f32.powf(lw * (1.0 - t) + lh * t);
        let hint = format!("Scale {factor:.2}× ({cur_w:.0}×{cur_h:.0} → {ref_w:.0}×{ref_h:.0})");
        super::label(tree, body, "CanvasMatchScaleHint", &hint, pk::MUTED);
    }
}

fn current_viewport_size(app: &App) -> [f32; 2] {
    app.world.get_resource::<me_ui_bridge::CanvasRuntime>()
        .and_then(|rt| rt.frame().view())
        .map_or([1280.0, 720.0], |view| {
            let slot = view.viewport.window_slot;
            if slot.width > 1.0 && slot.height > 1.0 {
                [slot.width, slot.height]
            } else {
                [view.viewport.target_size[0].max(1) as f32, view.viewport.target_size[1].max(1) as f32]
            }
        })
}

pub(crate) fn set_match_fraction(t: f32, state: &mut EditorState, app: &mut App) {
    let target = t.clamp(0.0, 1.0);
    let Some(entity) = state.active_inspected_entity() else { return; };
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return; }
    if state.inspected_entities().len() > 1 {
        crate::inspector_actions::fields::edit_selection(state, app, crate::state::CompKind::CanvasScaler, |v| {
            if let crate::inspector_actions::multi_components::Value::CanvasScaler(s) = v {
                s.match_width_or_height = target;
            }
        });
        return;
    }
    let Some(mut scaler) = app.world.get::<CanvasScaler>(entity).copied() else { return; };
    if scaler.scale_mode != CanvasScaleMode::ScaleWithScreenSize || (scaler.match_width_or_height - target).abs() < f32::EPSILON {
        return;
    }
    scaler.match_width_or_height = target;
    edit_components(state, app, entity, "Edit Canvas Match", [Edit::Scaler(Some(scaler))]);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(idx_str) = name.strip_prefix("CanvasMatchPreset_") else { return false; };
    let Ok(idx) = idx_str.parse::<usize>() else { return true; };
    let Some(&(_, target)) = MATCH_PRESETS.get(idx) else { return true; };
    set_match_fraction(target, state, app);
    true
}
