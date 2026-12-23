use crate::{insp_widgets, inspector_2d as ui, kit, state::{EditorState, FocusedInput, FocusPanel, OpenMenu}};
use me_app::App;
use me_asset::color_texture::ColorTextureIndex;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, RawImageTexture, UiRawImage};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};
use crate::theme_ext::pk;
use crate::inspector_actions::{components, fields, header, transforms::MIXED};
use crate::state::CompKind::UiRawImage as RAW;
use std::path::Path;

pub(crate) const FOLD: &str = "Fold_UiRawImage";
const PICK: &str = "RawImageTexturePick";
const LOCATE: &str = "RawImageTextureLocate";
const CLEAR: &str = "RawImageTextureClear";
const RESET: &str = "RawImageResetUv";
const RAYCAST: &str = "RawImageRaycast";
const TINT: &str = "OpenColor_UiRawImage";
const APPLY_TINT: &str = "RawImageApplyTint";
const CANCEL_TINT: &str = "RawImageCancelTint";
const UV: [&str; 4] = ["RawUvX", "RawUvY", "RawUvW", "RawUvH"];

pub(crate) struct Draft {
    owners: Vec<Entity>,
    edits: [Option<String>; 4],
    invalid: bool,
}

pub(crate) fn editable(state: &EditorState, entity: Entity) -> bool {
    components::editable(state, entity, RAW)
}

fn can_edit(state: &EditorState, app: &App) -> bool {
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e| editable(state, e) && components::exists(app, e, RAW))
}

fn edit_selection(state: &mut EditorState, app: &mut App, change: impl Fn(&mut UiRawImage)) {
    fields::edit_selection(state, app, RAW, |value| if let components::Value::RawImage(raw) = value { change(raw); });
}

fn uv_text(state: &EditorState, app: &App, index: usize) -> String {
    if let Some(draft) = &state.raw_image_draft && draft.owners == state.inspected_entities() && let Some(value) = &draft.edits[index] {
        return value.clone();
    }
    header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| raw.uv_rect[index]))
        .flatten().map_or_else(|| MIXED.into(), |v| v.to_string())
}

pub(crate) fn tint_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        TINT => {
            let was_open = state.raw_image_tint_draft.is_some() && state.open_menu == OpenMenu::ColorPicker;
            state.close_menus();
            if !was_open && let Some(entity) = state.inspected_entity().filter(|&entity| editable(state, entity))
                && let Some(raw) = app.world.get::<UiRawImage>(entity) {
                state.raw_image_tint_draft = Some((entity, raw.preview_tint()));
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
    let Some((entity, tint)) = state.raw_image_tint_draft.take() else { return false; };
    state.color_target = None;
    state.close_menus();
    if commit && state.inspected_entity() == Some(entity) { edit(state, app, entity, "Edit Raw Image Tint", |raw| raw.tint = tint); }
    true
}

pub(crate) fn keep_menu(state: &EditorState, name: &str) -> bool {
    (state.open_menu == OpenMenu::ColorPicker && state.raw_image_tint_draft.is_some()
        && (matches!(name, TINT | APPLY_TINT | CANCEL_TINT) || name.starts_with("ColorSwatch_")))
        || (state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK)
            && matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious"))
}

pub(crate) fn tint_footer(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let row = tree.spawn("RawImageTintActions", me_ui::WidgetKind::Panel, me_ui::UiStyle { direction: me_ui::FlexDir::Row, gap: 6.0, ..Default::default() });
    ui::action(tree, state, row, CANCEL_TINT, "Cancel");
    ui::action(tree, state, row, APPLY_TINT, "Apply");
    tree.add_child(parent, row);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let Some(raw) = app.world.get::<UiRawImage>(entity) else { return; };
    let Some(body) = ui::section(tree, state, parent, FOLD, "Raw Image", ic::IMAGE, pk::IC_UI_WIDGET) else { return; };
    let section_width = insp_widgets::inspector_available_width(tree, body);
    insp_widgets::compact_inspector_section(tree, body, section_width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let width = (section_width - left - right - 4.0).max(24.0);
    let bound = !raw.texture.is_empty();
    let available = bound.then(|| ColorTextureIndex::scan(&state.project_root).and_then(|index| {
        let source = index.resolve(raw.texture.guid, &raw.texture.path)?;
        source.validate_decode()?;
        Ok(source.relative.clone())
    }));
    let display = match &available {
        None => "None".to_owned(),
        Some(Ok(path)) => Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
        Some(Err(error)) if error.starts_with("Missing Texture") => "Missing Texture".into(),
        Some(Err(_)) => "Unsupported Texture".into(),
    };
    ui::label(tree, body, "RawImageTextureLabel", "Texture", pk::TEXT);
    if editable(state, entity) {
        let row = kit::row(tree, "RawImageTextureRow", insp_widgets::FIELD_H, 6.0, [0.0; 2]);
        let picker = insp_widgets::picker_field(tree, state, PICK, None, &display, state.canvas_picker.as_deref() == Some(PICK));
        tree.add_child(row, picker);
        tree.add_child(body, row);
        if bound {
            let actions = kit::row(tree, "RawImageTextureActions", insp_widgets::FIELD_H, 6.0, [0.0; 2]);
            if matches!(available, Some(Ok(_))) { ui::action(tree, state, actions, LOCATE, "Locate"); }
            ui::action(tree, state, actions, CLEAR, "Clear");
            tree.add_child(body, actions);
        }
    } else {
        ui::label(tree, body, "RawImageTextureReadOnly", &display, pk::TEXT);
    }
    if let Some(result) = &available {
        let detail = result.as_ref().map_or_else(|_| texture_reference(&raw.texture), Clone::clone);
        let height = kit::wrapped_text_height(&detail, 11.0, FontKind::Sans, width).ceil().max(17.0);
        let reference = kit::text(tree, "RawImageTextureReference", &detail, 11.0, pk::MUTED, FontKind::Sans, Some(width));
        tree.set_style(reference, me_ui::UiStyle { height: Some(height), ellipsis: false, flex_shrink: 0.0, ..tree.get(reference).unwrap().style });
        tree.add_child(body, reference);
    }
    uv_fields(tree, app, state, body, editable(state, entity));
    if !UiRawImage::valid_tint(raw.tint) { ui::label(tree, body, "RawImageInvalidTint", "Invalid Tint · preview uses white", pk::ERR); }
    if editable(state, entity) {
        ui::swatch(tree, state, body, TINT, "Tint", raw.preview_tint());
        let row = kit::row(tree, "RawImageRaycast_Row", insp_widgets::FIELD_H, 5.0, [0.0; 2]);
        let label = kit::text_grow(tree, "RawImageRaycast_Row::lbl", "Raycast Target", 12.0, pk::TEXT, FontKind::Sans);
        let checkbox = insp_widgets::checkbox_box(tree, RAYCAST, raw.raycast_target);
        tree.add_child(row, label);
        tree.add_child(row, checkbox);
        tree.add_child(body, row);
    } else {
        crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageReadOnly", &format!("Tint {:?} · Raycast Target {}", raw.tint, raw.raycast_target), pk::TEXT, width);
    }
}

pub(crate) fn uv_fields(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, enabled: bool) {
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let width = (insp_widgets::inspector_available_width(tree, body) - left - right - 4.0).max(24.0);
    ui::label(tree, body, "RawImageUvLabel", "UV Rect", pk::TEXT);
    crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageUvHelp", "Bottom-left origin, 0–1", pk::MUTED, width);
    for (index, (field, label)) in UV.into_iter().zip(["X", "Y", "W", "H"]).enumerate() {
        let value = uv_text(state, app, index);
        if enabled { ui::field(tree, state, body, field, label, &value, 24.0); }
        else { ui::label(tree, body, field, &format!("{label}  {value}"), pk::TEXT); }
    }
    if state.raw_image_draft.as_ref().is_some_and(|draft| draft.owners == state.inspected_entities() && draft.invalid)
        || state.inspected_entities().iter().any(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| !UiRawImage::valid_uv(raw.uv_rect))) {
        crate::canvas_binding_ui::wrapped_label(tree, body, "RawImageInvalidUv", "Enter a positive UV rectangle within 0–1.", pk::ERR, width);
    }
    if enabled { ui::action(tree, state, body, RESET, "Reset UV"); }
}

pub(crate) fn is_field(name: &str) -> bool { UV.contains(&name) }
pub(crate) fn tab_control(name: &str) -> bool { matches!(name, PICK | LOCATE | CLEAR | RESET | TINT | RAYCAST) }

fn texture_reference(texture: &RawImageTexture) -> String {
    if texture.path.is_empty() { texture.guid.map_or_else(String::new, |guid| guid.to_string()) }
    else { texture.path.clone() }
}

pub(crate) fn texture_tip<'a>(app: &App, state: &EditorState, id: &'a str) -> Option<(&'a str, String)> {
    let anchor = id.split("::").next().filter(|&name| name == PICK)?;
    let raw = app.world.get::<UiRawImage>(state.inspected_entity()?)?;
    let tip = if raw.texture.is_empty() { "Select Texture".into() } else { texture_reference(&raw.texture) };
    Some((anchor, tip))
}

pub(crate) fn same_group(state: &EditorState, command: &str) -> bool {
    state.numeric_field.as_deref().is_some_and(is_field) && command.strip_prefix("CanvasEdit_").is_some_and(is_field)
}

fn capture_field(state: &mut EditorState) {
    if let Some(index) = state.numeric_field.as_deref().and_then(|field| UV.iter().position(|&id| id == field))
        && !state.canvas_replace_draft && let Some(draft) = &mut state.raw_image_draft {
        draft.edits[index] = Some(state.numeric_draft.clone());
    }
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App) -> bool {
    if !state.numeric_field.as_deref().is_some_and(is_field) { return false; }
    capture_field(state);
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    let Some(mut draft) = state.raw_image_draft.take() else { return true; };
    if draft.owners != state.inspected_entities() || !can_edit(state, app) || draft.edits.iter().all(Option::is_none) { return true; }
    let edits = draft.edits.each_ref().map(|text| text.as_ref().map(|v| v.trim().parse::<f32>().unwrap_or(f32::NAN)));
    let updated = |raw: &UiRawImage| std::array::from_fn(|i| edits[i].unwrap_or(raw.uv_rect[i]));
    if draft.owners.iter().all(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| UiRawImage::valid_uv(updated(raw)))) {
        edit_selection(state, app, |raw| raw.uv_rect = updated(raw));
    } else {
        draft.invalid = true;
        state.raw_image_draft = Some(draft);
    }
    true
}

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    if state.raw_image_draft.take().is_none() { return false; }
    if state.numeric_field.as_deref().is_some_and(is_field) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
    }
    true
}

pub(crate) fn picker(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::item;
    if picker != PICK { return None; }
    let mut entries = vec![item("RawImageTextureClear", None, "None", "")];
    if let Ok(index) = ColorTextureIndex::scan(&state.project_root) {
        let choices: Vec<_> = index.iter().filter_map(|source| {
            let index = state.asset_index.iter().position(|asset| asset.path == source.path)?;
            Some((index, source))
        }).collect();
        const PAGE: usize = 16;
        let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / PAGE);
        for (position, (index, source)) in choices.into_iter().skip(page * PAGE).take(PAGE + 1).enumerate() {
            if position == PAGE { entries.push(item("CanvasPickerNext", None, "Next", "")); break; }
            let name = source.path.file_name().unwrap_or_default().to_string_lossy();
            entries.push(item(format!("RawImageTextureChoice_{index}"), None, name.as_ref(), &source.relative));
        }
        if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    }
    Some(entries)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if let Some(index) = name.strip_prefix("CanvasEdit_").and_then(|field| UV.iter().position(|&id| id == field)) {
        if !can_edit(state, app) { return true; }
        if state.raw_image_draft.as_ref().is_some_and(|draft| draft.owners == state.inspected_entities()) {
            if state.numeric_field.as_deref() == Some(UV[index]) { return true; }
            capture_field(state);
        } else {
            state.raw_image_draft = Some(Draft { owners: state.inspected_entities().to_vec(), edits: Default::default(), invalid: false });
        }
        state.numeric_draft = uv_text(state, app, index);
        state.numeric_field = Some(UV[index].into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = true;
        return true;
    }
    if let Some(index) = name.strip_prefix("RawImageTextureChoice_").and_then(|index| index.parse::<usize>().ok()) {
        if let Some(asset) = state.asset_index.get(index) { bind(state, app, entity, &asset.path.clone()); }
        state.close_menus();
        return true;
    }
    if !matches!(name, PICK | LOCATE | CLEAR | RESET | RAYCAST) { return false; }
    if !can_edit(state, app) { return true; }
    match name {
        PICK => {
            state.canvas_picker = Some(PICK.into());
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
        LOCATE => {
            if let Some(raw) = app.world.get::<UiRawImage>(entity)
                && let Ok(index) = ColorTextureIndex::scan(&state.project_root)
                && let Ok(source) = index.resolve(raw.texture.guid, &raw.texture.path)
                && let Some(parent) = source.path.parent() {
                state.open_folder(parent.to_owned());
                state.selected_asset = Some(source.path.clone());
                state.focus_panel = FocusPanel::Project;
            }
        }
        CLEAR => { state.close_menus(); edit(state, app, entity, "Clear Raw Image Texture", |raw| raw.texture = RawImageTexture::default()); }
        RESET => { cancel(state); edit_selection(state, app, |raw| raw.uv_rect = UiRawImage::FULL_UV); }
        RAYCAST => {
            let next = !state.inspected_entities().iter().all(|&e| app.world.get::<UiRawImage>(e).is_some_and(|raw| raw.raycast_target));
            edit_selection(state, app, |raw| raw.raycast_target = next);
        }
        _ => {}
    }
    true
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    if hit != PICK && !hit.starts_with("RawImageTexturePick::") { return false; }
    if let Some(entity) = state.inspected_entity() { bind(state, app, entity, path); }
    true
}

fn bind(state: &mut EditorState, app: &mut App, entity: Entity, path: &Path) {
    if !editable(state, entity) { return; }
    let result = ColorTextureIndex::scan(&state.project_root).and_then(|index| {
        let source = index.resolve(None, &state.rel_path(path))?;
        source.validate_decode()?;
        Ok(RawImageTexture { guid: Some(source.meta.guid), path: source.relative.clone() })
    });
    match result {
        Ok(texture) => edit(state, app, entity, "Bind Raw Image Texture", |raw| raw.texture = texture),
        Err(error) => state.log("WARN", error),
    }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, update: impl FnOnce(&mut UiRawImage)) {
    if !editable(state, entity) { return; }
    if let Some(mut raw) = app.world.get::<UiRawImage>(entity).cloned() {
        update(&mut raw);
        crate::canvas_ops::edit_components(state, app, entity, label, [Edit::RawImage(Some(raw))]);
    }
}
