use crate::{insp_widgets, inspector_2d as ui, kit, state::{EditorState, FocusedInput, FocusPanel, OpenMenu}};
use me_asset::color_texture::ColorTextureIndex;
use me_app::App;
use me_ecs::Entity;
use me_scene::{RawImageTexture, UiRawImage};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};
use crate::theme_ext::pk;
use crate::inspector_actions::{fields, header, multi_components, transforms::MIXED};
use crate::state::CompKind::UiRawImage as RAW;
mod texture;
use texture::Textures;
pub(crate) use texture::{drop_project, picker, texture_tip};
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use texture::drop_asset;

pub(crate) mod texture_picker;

pub(crate) const FOLD: &str = "Fold_UiRawImage";
pub(crate) const PICK: &str = "RawImageTexturePick";
const LOCATE: &str = "RawImageTextureLocate";
const CLEAR: &str = "RawImageTextureClear";
const RESET: &str = "RawImageResetUv";
const RAYCAST: &str = "RawImageRaycast";
const PRESERVE_ASPECT: &str = "RawImagePreserveAspect";
const TINT: &str = "OpenColor_UiRawImage";
const APPLY_TINT: &str = "RawImageApplyTint";
const CANCEL_TINT: &str = "RawImageCancelTint";
const UV: [&str; 4] = ["RawUvX", "RawUvY", "RawUvW", "RawUvH"];
const RAY_PAD: [&str; 4] = ["RawRayLeft", "RawRayBottom", "RawRayRight", "RawRayTop"];

pub(crate) fn add_reason(state: &EditorState, app: &App, entity: Option<Entity>) -> &'static str {
    let Some(entity) = entity else { return "Select a GameObject"; };
    let reason = crate::inspector_actions::components::blocked(state, app, entity);
    if !reason.is_empty() { return reason; }
    let world = &app.world;
    if world.get::<UiRawImage>(entity).is_some() || world.get::<me_scene::UiImage>(entity).is_some() { return "A graphic component already exists"; }
    if world.get::<me_scene::UiButton>(entity).is_some() { return "Button requires Image"; }
    if world.get::<me_scene::UiMask>(entity).is_some() { return "Mask requires Image"; }
    ""
}

#[derive(Default)]
pub(crate) struct RawImageInspectorState {
    pub(crate) picker: Option<texture_picker::Picker>,
    pub(crate) draft: Option<Draft>,
    pub(crate) tint_draft: Option<Tint>,
    textures: std::cell::RefCell<Option<Textures>>,
}

pub(crate) struct Draft {
    owners: Vec<Entity>,
    edits: [Option<String>; 4],
    invalid: bool,
}

pub(crate) struct Tint {
    owners: Vec<Entity>,
    pub color: [f32; 4],
    pub changed: [bool; 4],
}

pub(crate) fn stage_tint(state: &mut EditorState, color: [f32; 4], channels: [bool; 4]) -> bool {
    let Some(draft) = &mut state.raw_image.tint_draft else { return false; };
    if UiRawImage::valid_tint(color) {
        for i in 0..4 { if channels[i] { draft.color[i] = color[i]; draft.changed[i] = true; } }
    }
    true
}

pub(crate) fn set_tint(state: &mut EditorState, app: &mut App, color: [f32; 4], changed: [bool; 4]) {
    if !changed.contains(&true) || !UiRawImage::valid_tint(color) || !can_edit(state, app) { return; }
    edit_selection(state, app, |raw| {
        let original = raw.preview_tint();
        raw.tint = std::array::from_fn(|i| if changed[i] { color[i] } else { original[i] });
    });
}

pub(crate) fn editable(state: &EditorState, entity: Entity) -> bool {
    multi_components::editable(state, entity, RAW)
}

fn can_edit(state: &EditorState, app: &App) -> bool {
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e| editable(state, e) && multi_components::exists(app, e, RAW))
}

fn edit_selection(state: &mut EditorState, app: &mut App, change: impl Fn(&mut UiRawImage)) {
    fields::edit_selection(state, app, RAW, |value| if let multi_components::Value::RawImage(raw) = value { change(raw); });
}

fn uv_text(state: &EditorState, app: &App, index: usize) -> String {
    if let Some(draft) = &state.raw_image.draft && draft.owners == state.inspected_entities() && let Some(value) = &draft.edits[index] {
        return value.clone();
    }
    header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| raw.uv_rect[index]))
        .flatten().map_or_else(|| MIXED.into(), |v| v.to_string())
}

pub(crate) fn tint_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        TINT => {
            let was_open = state.raw_image.tint_draft.is_some() && state.open_menu == OpenMenu::ColorPicker;
            state.close_menus();
            if !was_open && can_edit(state, app) && let Some(entity) = state.active_inspected_entity()
                && let Some(raw) = app.world.get::<UiRawImage>(entity) {
                state.raw_image.tint_draft = Some(Tint { owners: state.inspected_entities().to_vec(), color: raw.preview_tint(), changed: [false; 4] });
                state.color_target = Some(crate::state::ColorTarget::Canvas(crate::canvas_color::CanvasColor::RawImage));
                state.open_menu = OpenMenu::ColorPicker;
            }
        }
        APPLY_TINT | CANCEL_TINT => { finish_tint(state, app, name == APPLY_TINT); }
        _ => return false,
    }
    true
}

pub(crate) fn finish_tint(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    if state.open_menu != OpenMenu::ColorPicker { return false; }
    let Some(draft) = state.raw_image.tint_draft.take() else { return false; };
    state.color_target = None;
    state.close_menus();
    if commit && draft.owners == state.inspected_entities() { set_tint(state, app, draft.color, draft.changed); }
    true
}

pub(crate) fn keep_menu(state: &EditorState, name: &str) -> bool {
    texture_picker::is_choice(name)
        || (state.open_menu == OpenMenu::ColorPicker && state.raw_image.tint_draft.is_some()
        && (matches!(name, TINT | APPLY_TINT | CANCEL_TINT) || name.starts_with("ColorSwatch_")))
        || texture_picker::active(state) && matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious")
}

pub(crate) fn tint_footer(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let row = tree.spawn("RawImageTintActions", me_ui::WidgetKind::Panel, me_ui::UiStyle { direction: me_ui::FlexDir::Row, gap: 6.0, ..Default::default() });
    ui::action(tree, state, row, CANCEL_TINT, "Cancel");
    ui::action(tree, state, row, APPLY_TINT, "Apply");
    tree.add_child(parent, row);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if !multi_components::exists(app, entity, RAW) { return; }
    let Some(body) = ui::section(tree, state, parent, FOLD, "Raw Image", ic::IMAGE, pk::IC_UI_WIDGET) else { return; };
    properties(tree, app, state, body, editable(state, entity));
}

pub(crate) fn properties(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, enabled: bool) {
    let section_width = insp_widgets::inspector_available_width(tree, body);
    insp_widgets::compact_inspector_section(tree, body, section_width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let width = (section_width - left - right - 4.0).max(24.0);
    texture::field(tree, app, state, body, enabled, width);
    uv_fields(tree, app, state, body, enabled, width);
    let images = || state.inspected_entities().iter().filter_map(|&e| app.world.get::<UiRawImage>(e));
    if images().any(|raw| !UiRawImage::valid_tint(raw.tint)) {
        crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageInvalidTint", "Invalid Tint · preview uses white", pk::ERR, width);
    }
    let tint = header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(UiRawImage::preview_tint)).flatten();
    let raycast = header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| raw.raycast_target)).flatten();
    let preserve = header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| raw.preserve_aspect)).flatten();
    let pad = header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| raw.raycast_padding)).flatten();
    if enabled {
        if let Some(color) = tint { ui::swatch(tree, state, body, TINT, "Tint", color); }
        else {
            let row = insp_widgets::prop_row(tree, body, "OpenColor_UiRawImageRow", "Tint");
            let field = insp_widgets::picker_field(tree, state, TINT, None, MIXED, state.raw_image.tint_draft.is_some());
            tree.add_child(row, field);
        }
        let row = insp_widgets::checkbox_property(tree, body, "RawImageRaycast_Row", "Raycast Target", 0.0);
        let checkbox = insp_widgets::checkbox_value(tree, RAYCAST, raycast, true);
        tree.add_child(row, checkbox);
        let prow = insp_widgets::checkbox_property(tree, body, "RawImagePreserveAspect_Row", "Preserve Aspect", 0.0);
        let pcheck = insp_widgets::checkbox_value(tree, PRESERVE_ASPECT, preserve, true);
        tree.add_child(prow, pcheck);
        ui::label(tree, body, "RawImageRayPadLabel", "Raycast Padding (L / B / R / T)", pk::MUTED);
        let mut prows = body;
        for (i, (id, lbl)) in RAY_PAD.into_iter().zip(["L", "B", "R", "T"]).enumerate() {
            if i % 2 == 0 {
                prows = kit::row(tree, format!("{id}Row"), insp_widgets::FIELD_H, 4.0, [0.0; 2]);
                tree.add_child(body, prows);
            }
            let axis = kit::text(tree, format!("{id}Row::lbl"), lbl, 11.0, pk::TEXT, FontKind::Sans, Some(13.0));
            tree.add_child(prows, axis);
            let txt = pad.map_or_else(|| MIXED.into(), |p| insp_widgets::fmt_num(p[i]));
            ui::field_in_row(tree, state, prows, id, &txt, insp_widgets::FIELD_H);
        }
    } else {
        let tint = tint.map_or_else(|| MIXED.to_owned(), |color| format!("{color:?}"));
        let raycast = raycast.map_or_else(|| MIXED.to_owned(), |value| value.to_string());
        crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageReadOnly", &format!("Tint {tint} · Raycast Target {raycast}"), pk::TEXT, width);
    }
}

fn uv_fields(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, enabled: bool, width: f32) {
    ui::label(tree, body, "RawImageUvLabel", "UV Rect", pk::TEXT);
    crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageUvHelp", "Bottom-left origin, 0–1", pk::MUTED, width);
    let values: [String; 4] = std::array::from_fn(|i| uv_text(state, app, i));
    let paired = enabled && values.iter().all(|s| kit::measure(s, 12.0, FontKind::Sans) + 30.0 <= width * 0.5);
    let mut row = body;
    for (i, (field, label)) in UV.into_iter().zip(["X", "Y", "W", "H"]).enumerate() {
        if paired {
            if i % 2 == 0 {
                row = kit::row(tree, format!("{field}Row"), insp_widgets::FIELD_H, 4.0, [0.0; 2]);
                tree.add_child(body, row);
            }
            let axis = kit::text(tree, format!("{field}Row::lbl"), label, 12.0, pk::TEXT, FontKind::Sans, Some(13.0));
            tree.add_child(row, axis);
            ui::field_in_row(tree, state, row, field, &values[i], insp_widgets::FIELD_H);
        } else if enabled { ui::field(tree, state, body, field, label, &values[i], insp_widgets::FIELD_H); }
        else { ui::label(tree, body, field, &format!("{label}  {}", values[i]), pk::TEXT); }
    }
    if state.raw_image.draft.as_ref().is_some_and(|draft| draft.owners == state.inspected_entities() && draft.invalid)
        || state.inspected_entities().iter().any(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| !UiRawImage::valid_uv(raw.uv_rect))) {
        crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageInvalidUv", "Enter a positive UV rectangle within 0–1.", pk::ERR, width);
    }
    if enabled { ui::action(tree, state, body, RESET, "Reset UV"); }
}

pub(crate) fn is_field(name: &str) -> bool { UV.contains(&name) || RAY_PAD.contains(&name) }
pub(crate) fn tab_control(name: &str) -> bool { matches!(name, PICK | LOCATE | CLEAR | RESET | TINT | RAYCAST | PRESERVE_ASPECT) }

pub(crate) fn same_group(state: &EditorState, command: &str) -> bool {
    state.numeric_field.as_deref().is_some_and(is_field) && command.strip_prefix("CanvasEdit_").is_some_and(is_field)
}

fn capture_field(state: &mut EditorState) {
    if let Some(index) = state.numeric_field.as_deref().and_then(|field| UV.iter().position(|&id| id == field))
        && !state.canvas_replace_draft && let Some(draft) = &mut state.raw_image.draft {
        draft.edits[index] = Some(state.numeric_draft.clone());
    }
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App) -> bool {
    if let Some(idx) = state.numeric_field.as_deref().and_then(|f| RAY_PAD.iter().position(|&id| id == f)) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        if can_edit(state, app) && let Ok(v) = state.numeric_draft.trim().parse::<f32>() && v.is_finite() {
            edit_selection(state, app, |raw| raw.raycast_padding[idx] = v);
        }
        return true;
    }
    if !state.numeric_field.as_deref().is_some_and(is_field) { return false; }
    capture_field(state);
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    let Some(mut draft) = state.raw_image.draft.take() else { return true; };
    if draft.owners != state.inspected_entities() || !can_edit(state, app) || draft.edits.iter().all(Option::is_none) { return true; }
    let edits = draft.edits.each_ref().map(|text| text.as_ref().map(|v| v.trim().parse::<f32>().unwrap_or(f32::NAN)));
    let updated = |raw: &UiRawImage| std::array::from_fn(|i| edits[i].unwrap_or(raw.uv_rect[i]));
    if draft.owners.iter().all(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| UiRawImage::valid_uv(updated(raw)))) {
        edit_selection(state, app, |raw| raw.uv_rect = updated(raw));
    } else {
        draft.invalid = true;
        state.raw_image.draft = Some(draft);
    }
    true
}

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    if state.raw_image.draft.take().is_none() { return false; }
    if state.numeric_field.as_deref().is_some_and(is_field) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if texture_picker::choose(name, state, app) { return true; }
    if texture::command(name, state, app) { return true; }
    if let Some(index) = name.strip_prefix("CanvasEdit_").and_then(|field| UV.iter().position(|&id| id == field)) {
        if !can_edit(state, app) { return true; }
        if state.raw_image.draft.as_ref().is_some_and(|draft| draft.owners == state.inspected_entities()) {
            if state.numeric_field.as_deref() == Some(UV[index]) { return true; }
            capture_field(state);
        } else {
            state.raw_image.draft = Some(Draft { owners: state.inspected_entities().to_vec(), edits: Default::default(), invalid: false });
        }
        state.numeric_draft = uv_text(state, app, index);
        state.numeric_field = Some(UV[index].into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = true;
        return true;
    }
    if let Some(index) = name.strip_prefix("CanvasEdit_").and_then(|field| RAY_PAD.iter().position(|&id| id == field)) {
        if !can_edit(state, app) { return true; }
        let value = header::common(state, app, |a, e| a.world.get::<UiRawImage>(e).map(|r| r.raycast_padding[index])).flatten();
        state.numeric_draft = value.map_or_else(|| MIXED.into(), |v| v.to_string());
        state.numeric_field = Some(RAY_PAD[index].into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = true;
        return true;
    }
    if !matches!(name, RESET | RAYCAST | PRESERVE_ASPECT) { return false; }
    if !can_edit(state, app) { return true; }
    if name == RESET {
        cancel(state);
        edit_selection(state, app, |raw| raw.uv_rect = UiRawImage::FULL_UV);
    } else if name == PRESERVE_ASPECT {
        let next = !state.inspected_entities().iter().all(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| raw.preserve_aspect));
        edit_selection(state, app, |raw| raw.preserve_aspect = next);
    } else {
        let next = !state.inspected_entities().iter().all(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| raw.raycast_target));
        edit_selection(state, app, |raw| raw.raycast_target = next);
    }
    true
}
