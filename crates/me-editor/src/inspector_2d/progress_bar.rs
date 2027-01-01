//! Commercial Inspector for `UiProgressBar`: live preview, value/range, direction, smoothing, colors, and bindings.

use crate::canvas_ops::edit_components;
use crate::insp_widgets::{checkbox_row, fmt_num, property_rows};
use crate::inspector_2d::{field, field_in_row, label, number, section};
use crate::inspector_2d_actions::object_locked;
use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, ProgressBarDirection, SceneName, UiProgressBar};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const FOLD: &str = "Fold_UiProgressBar";
const ENABLE: &str = "UiProgressEnabledToggle";
const DIR_BTN_PREFIX: &str = "UiProgressDir_";
const FILL_PRESET: &str = "UiProgressFillColorCycle";
const BG_PRESET: &str = "UiProgressBgColorCycle";
const ADD_ID: &str = "Add2D_ProgressBar";

const DIRS: [(ProgressBarDirection, &str); 5] = [
    (ProgressBarDirection::LeftToRight, "L→R"),
    (ProgressBarDirection::RightToLeft, "R→L"),
    (ProgressBarDirection::BottomToTop, "B→T"),
    (ProgressBarDirection::TopToBottom, "T→B"),
    (ProgressBarDirection::Radial360, "360°"),
];

const FILL_SWATCHES: [[f32; 4]; 5] = [
    [0.22, 0.62, 0.96, 1.0],
    [0.24, 0.78, 0.48, 1.0],
    [0.96, 0.62, 0.22, 1.0],
    [0.92, 0.32, 0.42, 1.0],
    [0.72, 0.48, 0.96, 1.0],
];

const BG_SWATCHES: [[f32; 4]; 3] = [
    [0.16, 0.18, 0.22, 0.92],
    [0.10, 0.10, 0.12, 0.85],
    [0.28, 0.30, 0.34, 0.75],
];

pub(crate) const FIELDS: [&str; 5] = [
    "UiProgressValue",
    "UiProgressMin",
    "UiProgressMax",
    "UiProgressSmooth",
    "UiProgressFormat",
];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let Some(bar) = app.world.get::<UiProgressBar>(entity) else { return; };
    let Some(body) = section(tree, state, parent, FOLD, "Progress Bar", ic::SCALING, pk::IC_UI_WIDGET) else { return; };
    checkbox_row(tree, body, ENABLE, "Enabled", bar.enabled);
    preview_bar(tree, body, bar);

    number(tree, state, body, "UiProgressValue", "Value", bar.value);
    let range_row = property_rows(tree, body, "UiProgressRangeRow", "Min / Max", 80.0, 4.0).1;
    field_in_row(tree, state, range_row, "UiProgressMin", &fmt_num(bar.min_value), 22.0);
    field_in_row(tree, state, range_row, "UiProgressMax", &fmt_num(bar.max_value), 22.0);

    let dir_row = property_rows(tree, body, "UiProgressDirRow", "Direction", 120.0, 2.0).1;
    for (idx, (dir, caption)) in DIRS.into_iter().enumerate() {
        let id = format!("{DIR_BTN_PREFIX}{idx}");
        let active = bar.direction == dir;
        let btn = kit::text_btn(tree, state, &id, None, caption, false, 20.0, false, active, pk::TEXT);
        tree.set_style(btn, UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            padding: 2.0,
            fill_color: if active { pk::PINK } else if state.hovered == id { pk::HOVER } else { pk::INPUT },
            text_color: if active { pk::WHITE } else { pk::TEXT },
            ..tree.get(btn).unwrap().style
        });
        tree.add_child(dir_row, btn);
    }

    number(tree, state, body, "UiProgressSmooth", "Smooth Speed", bar.smooth_speed);
    field(tree, state, body, "UiProgressFormat", "Label Format", &bar.label_format, 24.0);

    let col_row = property_rows(tree, body, "UiProgressColorsRow", "Colors", 100.0, 4.0).1;
    for (id, title, color) in [
        (FILL_PRESET, "Fill", bar.fill_color),
        (BG_PRESET, "Bg", bar.background_color),
    ] {
        let btn = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row,
            align_items: Some(Align::Center),
            gap: 4.0,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(22.0),
            padding: 3.0,
            fill_color: pk::INPUT,
            border_width: 1.0,
            border_color: if state.hovered == id { pk::WHITE } else { pk::INPUT_BORDER },
            corner_radius: 3.0,
            ..Default::default()
        });
        let sw = tree.spawn(format!("{id}::swatch"), WidgetKind::Panel, UiStyle {
            width: Some(14.0), height: Some(14.0), corner_radius: 2.0, fill_color: color, hit_test_transparent: true, ..Default::default()
        });
        let txt = kit::text(tree, format!("{id}::lbl"), title, 11.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(btn, sw);
        tree.add_child(btn, txt);
        tree.add_child(col_row, btn);
    }

    let fill_status = binding_status(&app.world, bar.fill_rect);
    let text_status = binding_status(&app.world, bar.label_text);
    label(tree, body, "UiProgressFillRectStatus", &format!("Fill Rect: {fill_status}"), pk::MUTED);
    label(tree, body, "UiProgressLabelTextStatus", &format!("Label Text: {text_status}"), pk::MUTED);
}

fn preview_bar(tree: &mut UiTree, body: UiNodeId, bar: &UiProgressBar) {
    let frac = bar.normalized_value();
    let avail = crate::insp_widgets::inspector_available_width(tree, body);
    let pad_x = tree.get(body).and_then(|n| n.style.pad).map_or(28.0, |p| p[0] + p[2]);
    let track_w = if avail.is_finite() { (avail - pad_x).max(24.0) } else { 180.0 };
    let track_h = 18.0;
    let track = tree.spawn("UiProgressPreview", WidgetKind::Panel, UiStyle {
        width: Some(track_w),
        height: Some(track_h),
        flex_shrink: 0.0,
        corner_radius: 4.0,
        fill_color: bar.background_color,
        border_width: 1.0,
        border_color: pk::INPUT_BORDER,
        clip_children: true,
        ..Default::default()
    });
    let min_vis = if frac > 0.0 { 2.0 } else { 0.0 };
    let (fill_pos, fill_w, fill_h) = match bar.direction {
        ProgressBarDirection::RightToLeft => {
            let w = (track_w * frac).max(min_vis);
            ([track_w - w, 0.0], w, track_h)
        }
        ProgressBarDirection::BottomToTop => {
            let h = (track_h * frac).max(min_vis);
            ([0.0, track_h - h], track_w, h)
        }
        ProgressBarDirection::TopToBottom => {
            let h = (track_h * frac).max(min_vis);
            ([0.0, 0.0], track_w, h)
        }
        ProgressBarDirection::LeftToRight | ProgressBarDirection::Radial360 => {
            let w = (track_w * frac).max(min_vis);
            ([0.0, 0.0], w, track_h)
        }
    };
    let fill = tree.spawn("UiProgressPreview::Fill", WidgetKind::Panel, UiStyle {
        absolute_pos: Some(fill_pos),
        width: Some(fill_w),
        height: Some(fill_h),
        corner_radius: 3.0,
        fill_color: bar.fill_color,
        hit_test_transparent: true,
        ..Default::default()
    });
    let lbl = tree.spawn("UiProgressPreview::Label", WidgetKind::Label { text: bar.format_label(), font_size: 10.5 }, UiStyle {
        absolute_pos: Some([0.0, 0.0]),
        width: None,
        height: Some(18.0),
        text_color: pk::WHITE,
        text_align: TextAlign::Center,
        font: FontKind::Mono,
        hit_test_transparent: true,
        ..Default::default()
    });
    tree.add_child(track, fill);
    tree.add_child(track, lbl);
    tree.add_child(body, track);
}

fn binding_status(world: &me_ecs::World, binding: me_scene::RuntimeCanvasEntityBinding) -> String {
    match binding.resolve(world) {
        Some(e) => world.get::<SceneName>(e).map_or_else(|| format!("Entity #{}", e.to_bits()), |n| n.0.clone()),
        None => "Unassigned".into(),
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(entity) = state.active_inspected_entity() else { return false; };
    if name == ADD_ID {
        if !state.is_playing && !state.is_paused && !object_locked(state, &app.world, entity) && app.world.get::<UiProgressBar>(entity).is_none() {
            edit_components(state, app, entity, "Add Progress Bar", [Edit::ProgressBar(Some(UiProgressBar::default()))]);
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if let Some(field) = name.strip_prefix("CanvasEdit_") && FIELDS.contains(&field) {
        if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
        let Some(bar) = app.world.get::<UiProgressBar>(entity) else { return true; };
        state.numeric_draft = match field {
            "UiProgressValue" => bar.value.to_string(),
            "UiProgressMin" => bar.min_value.to_string(),
            "UiProgressMax" => bar.max_value.to_string(),
            "UiProgressSmooth" => bar.smooth_speed.to_string(),
            _ => bar.label_format.clone(),
        };
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = field != "UiProgressFormat";
        return true;
    }
    let Some(mut bar) = app.world.get::<UiProgressBar>(entity).cloned() else { return false; };
    let handled = match name {
        ENABLE => { bar.enabled = !bar.enabled; true }
        FILL_PRESET => { bar.fill_color = cycle_color(bar.fill_color, &FILL_SWATCHES); true }
        BG_PRESET => { bar.background_color = cycle_color(bar.background_color, &BG_SWATCHES); true }
        _ => if let Some(idx) = name.strip_prefix(DIR_BTN_PREFIX).and_then(|s| s.parse::<usize>().ok()) {
            if let Some(&(dir, _)) = DIRS.get(idx) { bar.direction = dir; true } else { false }
        } else { false },
    };
    if !handled { return false; }
    if !state.is_playing && !state.is_paused && !object_locked(state, &app.world, entity) {
        edit_components(state, app, entity, "Edit Progress Bar", [Edit::ProgressBar(Some(bar))]);
    }
    true
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !FIELDS.contains(&field) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
    let Some(mut bar) = app.world.get::<UiProgressBar>(entity).cloned() else { return true; };
    let before = bar.clone();
    if field == "UiProgressFormat" {
        bar.label_format = state.numeric_draft.clone();
    } else if let Ok(v) = state.numeric_draft.trim().parse::<f32>() && v.is_finite() {
        match field {
            "UiProgressValue" => {
                bar.value = v.clamp(bar.min_value, bar.max_value.max(bar.min_value));
                if bar.smooth_speed <= 0.0 { bar.display_value = bar.value; }
            }
            "UiProgressMin" => {
                bar.min_value = v;
                if bar.max_value < v { bar.max_value = v; }
                bar.value = bar.value.clamp(bar.min_value, bar.max_value);
                bar.display_value = bar.display_value.clamp(bar.min_value, bar.max_value);
            }
            "UiProgressMax" => {
                bar.max_value = v.max(bar.min_value);
                bar.value = bar.value.clamp(bar.min_value, bar.max_value);
                bar.display_value = bar.display_value.clamp(bar.min_value, bar.max_value);
            }
            "UiProgressSmooth" => bar.smooth_speed = v.max(0.0),
            _ => {}
        }
    }
    if bar != before {
        edit_components(state, app, entity, "Edit Progress Bar", [Edit::ProgressBar(Some(bar))]);
    }
    true
}

fn cycle_color(current: [f32; 4], palette: &[[f32; 4]]) -> [f32; 4] {
    let idx = palette.iter().position(|&c| c == current).map_or(0, |i| (i + 1) % palette.len());
    palette[idx]
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::LocalTransform;
    use me_scene::TransactionLog;

    #[test]
    fn progress_bar_inspector_builds_and_edits_with_undo() {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let e = app.world.spawn((LocalTransform::IDENTITY, UiProgressBar::default())).id();
        state.select_entity(Some(e), &app);

        let mut tree = UiTree::new();
        let parent = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
        build(&mut tree, &app, &state, parent, e);
        let names: Vec<_> = tree.iter().map(|(_, n)| n.name.clone()).collect();
        for expected in [
            "UiProgressPreview",
            "UiProgressPreview::Fill",
            "UiProgressPreview::Label",
            "CanvasEdit_UiProgressValue",
            "CanvasEdit_UiProgressMin",
            "CanvasEdit_UiProgressMax",
            "CanvasEdit_UiProgressSmooth",
            "CanvasEdit_UiProgressFormat",
            "UiProgressDir_4",
        ] {
            assert!(names.iter().any(|n| n == expected), "missing {expected}");
        }

        let tx0 = app.world.resource::<TransactionLog>().undo_len();
        assert!(command("UiProgressDir_4", &mut state, &mut app));
        assert_eq!(app.world.get::<UiProgressBar>(e).unwrap().direction, ProgressBarDirection::Radial360);
        assert!(command("CanvasEdit_UiProgressValue", &mut state, &mut app));
        state.numeric_draft = "0.75".into();
        assert!(commit(&mut state, &mut app, "UiProgressValue"));
        assert!((app.world.get::<UiProgressBar>(e).unwrap().value - 0.75).abs() < 1e-6);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), tx0 + 2);
        state.undo(&mut app).unwrap();
        assert!((app.world.get::<UiProgressBar>(e).unwrap().value - 0.5).abs() < 1e-6);
    }
}
