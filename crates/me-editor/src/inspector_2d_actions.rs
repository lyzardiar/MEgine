//! Typed Inspector modifications for authored Canvas and Sprite components.

pub(crate) mod screen_match;
mod object_lock;
pub(crate) use object_lock::object_locked;

use crate::canvas_ops::{SORTING_LAYERS, edit_components};
use crate::canvas_layout_actions::aspect;
use crate::menu_engine::{MenuEntry, item};
use crate::inspector_canvas_group_actions as groups;
use crate::inspector_2d::{adaptive, inline_sprites, rect_scale, selection, text_overflow};
use crate::inspector_image_fill_actions as fills;
use crate::inspector_actions::{fields::edit_selection, multi_components::Value};
use crate::state::CompKind as Kind;
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{Entity, World};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, SpriteRenderer};
use crate::inspector_actions::camera;
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{ButtonClickBinding as Binding, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText, UiTextAlignH, UiTextAlignV};
use std::path::Path;

// Keep the original button IDs stable for editor input replays.
pub(crate) const ANCHOR_ROWS: [[usize; 4]; 4] = [[0, 1, 2, 7], [9, 3, 10, 11], [4, 5, 6, 12], [13, 14, 15, 8]];
pub(crate) const ANCHORS: [(&str, [f32; 2], [f32; 2]); 16] = [
    ("Top Left", [0.0, 1.0], [0.0, 1.0]), ("Top Center", [0.5, 1.0], [0.5, 1.0]), ("Top Right", [1.0, 1.0], [1.0, 1.0]),
    ("Middle Center", [0.5; 2], [0.5; 2]),
    ("Bottom Left", [0.0; 2], [0.0; 2]), ("Bottom Center", [0.5, 0.0], [0.5, 0.0]), ("Bottom Right", [1.0, 0.0], [1.0, 0.0]),
    ("Stretch Horizontal Top", [0.0, 1.0], [1.0, 1.0]), ("Stretch All", [0.0; 2], [1.0; 2]),
    ("Middle Left", [0.0, 0.5], [0.0, 0.5]), ("Middle Right", [1.0, 0.5], [1.0, 0.5]),
    ("Stretch Horizontal Middle", [0.0, 0.5], [1.0, 0.5]), ("Stretch Horizontal Bottom", [0.0; 2], [1.0, 0.0]),
    ("Stretch Vertical Left", [0.0; 2], [0.0, 1.0]), ("Stretch Vertical Center", [0.5, 0.0], [0.5, 1.0]),
    ("Stretch Vertical Right", [1.0, 0.0], [1.0; 2]),
];

pub(crate) fn anchor_name(rect: &RectTransform) -> &'static str {
    ANCHORS.iter().find(|(_, min, max)| rect.anchor_min == *min && rect.anchor_max == *max).map_or("Custom", |entry| entry.0)
}

pub(crate) mod button;

pub(crate) fn picker_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let Some(picker) = state.canvas_picker.as_deref() else { return Vec::new() };
    if let Some(entries) = crate::inspector_raw_image::picker(state, picker) { return entries; }
    if let Some(entries) = crate::inspector_event_trigger::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_ik2d::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_canvas_sprite_swap::picker_entries(state, app, picker) { return entries; }
    if picker == crate::inspector_lod_group::MENU { return crate::inspector_lod_group::entries(state, app); }
    if picker == aspect::PICK { return aspect::picker_entries(state, app); }
    if picker == text_overflow::PICK { return text_overflow::entries(state, &app.world); }
    if let Some(entries) = crate::inspector_2d::inspector_sprite_shape_2d::actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_sprite_mask::picker_entries(state, picker) { return entries; }
    if let Some(entries) = inline_sprites::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::sprite_importer::normal_map::picker_entries(state) { return entries; }
    if let Some(entries) = crate::inspector_particle_2d::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_particle_3d::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::lighting_2d_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_tilemap::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::tile_palette::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_sorting_group::actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_panel::tile_inspector_actions::picker::entries(state, picker) { return entries; }
    if let Some(entries) = crate::rule_tile_actions::picker_entries(state, picker) { return entries; }
    if picker == crate::physics_2d::interpolation::PICK { return crate::physics_2d::interpolation::entries(state, &app.world); }
    if let Some(entries) = crate::physics_2d::component_picker::entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_skin2d::picker_entries(state, picker) { return entries; }
    if let Some(entries) = crate::timeline_2d_actions::pick_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_2d::inspector_ui_mask_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = fills::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::canvas_nav_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::canvas_binding_ui::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::texture_inspector::picker_entries(state, picker) { return entries; }
    if let Some(entries) = crate::sprite_importer::picker_entries(picker) { return entries; }
    if let Some(entries) = crate::sprite_slice_editor::picker_entries(state, picker) { return entries; }
    if let Some(entries) = crate::sprite_atlas_ui::picker_entries(state, picker) { return entries; }
    if let Some(entries) = crate::inspector_drag_drop_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_2d::overlays::menu_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_standard_control_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_canvas_control_actions::picker_entries(state, app, picker) { return entries; }
    if let Some(entries) = crate::inspector_virtual_list_actions::picker_entries(state, app, picker) { return entries; }
    if matches!(picker, "SortingLayerPickBtn" | "TilemapSortingLayerPickBtn") {
        return world_sorting_layer_entries(&format!("CanvasPick_{picker}_"), None);
    }
    let values: &[&str] = if let Some(values) = crate::canvas_layout_actions::picker_entries(picker) { values } else { match picker {
        "CamProjPickBtn" => &["Perspective", "Orthographic"],
        "CamClearFlagsPickBtn" => &["Skybox", "Solid Color"],
        "SpriteDrawModePickBtn" => &["Simple", "Sliced", "Tiled"],
        "SpriteTileModePickBtn" => &["Continuous", "Adaptive"],
        screen_match::SCALE | screen_match::MATCH => return screen_match::entries(state, app, picker),
        "UiAlignHPickBtn" => &["Left", "Center", "Right"],
        "UiAlignVPickBtn" => &["Top", "Middle", "Bottom"],
        button::PICK => &button::NAMES,
        "SpriteAssetPickBtn" | "UiImgSpritePickBtn" => {
            return sprite_picker_entries(state, picker);
        }
        _ => return Vec::new(),
    }};
    values.iter().enumerate().map(|(i, name)| item(format!("CanvasPick_{picker}_{i}"), None, *name, "")).collect()
}

pub(crate) fn world_sorting_layer_entries(prefix: &str, selected: Option<&str>) -> Vec<MenuEntry> {
    SORTING_LAYERS.iter().enumerate().map(|(index, layer)| {
        crate::menu_engine::item_ex(format!("{prefix}{index}"), None, *layer, "", true, selected == Some(*layer))
    }).collect()
}

pub(crate) fn sprite_picker_entries(state: &EditorState, picker: &str) -> Vec<MenuEntry> {
    sprite_picker_entries_with_empty(state, picker, "None (Solid Quad)")
}

pub(crate) fn sprite_picker_entries_with_empty(state: &EditorState, picker: &str, empty: &str) -> Vec<MenuEntry> {
    let mut entries = vec![item(format!("CanvasPick_{picker}_none"), None, empty, "")];
    let sprites = sprite_choices(state);
    const PAGE_SIZE: usize = 16;
    let page = state.canvas_picker_page.min(sprites.len().saturating_sub(1) / PAGE_SIZE);
    for (index, slice, name) in sprites.into_iter().skip(page * PAGE_SIZE).take(PAGE_SIZE + 1) {
        if entries.len() > PAGE_SIZE { entries.push(item("CanvasPickerNext", None, "Next", "")); break; }
        let key = if slice == 0 { index.to_string() } else { format!("{index}-{slice}") };
        entries.push(item(format!("CanvasPick_{picker}_{key}"), None, &name, ""));
    }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    entries
}

pub(crate) fn sprite_choices(state: &EditorState) -> Vec<(usize, u32, String)> {
    let mut sprites = Vec::new();
    visit_sprite_choices(state, |index, slice, label| sprites.push((index, slice.map_or(0, |s| s.id), label)));
    sprites
}

pub(crate) fn visit_sprite_choices(state: &EditorState, mut visit: impl FnMut(usize, Option<&me_asset::SpriteSlice>, String)) {
    let mut images: Vec<_> = state.asset_index.iter().enumerate().filter(|(index, entry)| {
        !entry.is_dir
            && crate::canvas_ops::image_asset(&entry.path)
            && state.asset_refresh.sprite_picker_eligible(*index)
            && match state.asset_refresh.sprite_guid(*index) {
                Some(guid) => state.sprite_picker_guid_indices.get(&guid) == Some(&Some(*index)),
                None if state.sprite_picker_guid_indices.is_empty() => true,
                None => !state.sprite_picker_guid_indices.contains_key(
                    &me_base::AssetGuid::from_hash(state.rel_path(&entry.path).as_bytes())
                ),
            }
    }).collect();
    images.sort_by_key(|(_, entry)| (entry.path.parent() != Some(&state.current_dir), &entry.path));
    for (index, entry) in images {
        let slices = state.project_sprite_sources.get(&entry.path).map_or(&[][..], |source| source.slices.as_slice());
        let label = if slices.is_empty() { entry.name.clone() } else { format!("{} / Whole Sprite #0", entry.name) };
        visit(index, None, label);
        // A reference stores the slice ID, not the list position. A repeated ID
        // cannot resolve to either row reliably, even if their labels differ.
        let mut unique = std::collections::HashMap::new();
        if slices.len() > 1 {
            for slice in slices {
                unique.entry(slice.id).and_modify(|valid| *valid = false).or_insert(true);
            }
        }
        for slice in slices {
            let [x, y, w, h] = slice.rect_px;
            if slice.id == 0 || w == 0 || h == 0 || x.checked_add(w).is_none() || y.checked_add(h).is_none()
                || unique.get(&slice.id) == Some(&false) { continue; }
            visit(index, Some(slice), format!("{} / {} #{}", entry.name, slice.name, slice.id));
        }
    }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    use crate::inspector_2d::canvas_form::{IMAGE_LAYOUT_FOLD, TEXT_LAYOUT_FOLD};
    if let Some(fold) = ["Fold_RectAnchors", "Fold_UiTextExtra", "Fold_UiTextConfigured", TEXT_LAYOUT_FOLD, IMAGE_LAYOUT_FOLD]
        .into_iter().find(|&id| id == name)
    {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if crate::inspector_2d::canvas_renderer::command(name, state, app) { return true; }
    if crate::inspector_2d::raycast_padding::command(name, state, app) { return true; }
    if crate::inspector_2d::rect_quick::command(name, state, app) { return true; }
    if crate::inspector_2d::scaler_ui::command(name, state, app) { return true; }
    if crate::inspector_2d::progress_bar::command(name, state, app) { return true; }
    if crate::inspector_2d::text_tmp::command(name, state, app) { return true; }
    if crate::inspector_2d::canvas_form::alignment_command(name, state, app) { return true; }
    if state.inspected_entities().len() > 1 && matches!(name, "UiTextWrapToggle" | "UiTextRichToggle" | "UiTextRaycastToggle" | "UiTextAutoSizeToggle" | "UiTextRenderModeBitmap" | "UiTextRenderModeSdf") {
        if !state.is_playing && !state.is_paused && !state.inspected_entities().iter().any(|&e| object_locked(state, &app.world, e)) {
            edit_selection(state, app, Kind::UiText, |v| if let Value::Text(t, _) = v {
                match name {
                    "UiTextWrapToggle" => t.wrap = !t.wrap,
                    "UiTextRichToggle" => t.rich_text = !t.rich_text,
                    "UiTextRaycastToggle" => t.raycast_target = !t.raycast_target,
                    "UiTextAutoSizeToggle" => t.auto_size.enabled = !t.auto_size.enabled,
                    "UiTextRenderModeBitmap" => t.render_mode = me_scene::UiTextRenderMode::Bitmap,
                    _ => t.render_mode = me_scene::UiTextRenderMode::Sdf,
                }
            });
        }
        return true;
    }
    if state.inspected_entities().len() > 1 && matches!(name, "OrderDecBtn" | "OrderIncBtn" | "SpriteSizeNaturalBtn") {
        edit_selection(state, app, Kind::Sprite, |v| if let Value::Sprite(sprite) = v {
            match name {
                "OrderDecBtn" => sprite.order_in_layer = sprite.order_in_layer.saturating_sub(1),
                "OrderIncBtn" => sprite.order_in_layer = sprite.order_in_layer.saturating_add(1),
                _ => sprite.size = None,
            }
        });
        return true;
    }
    if adaptive::command(name, state, app) { return true; }
    if crate::inspector_drag_drop_actions::entry_command(name, state, app) { return true; }
    if crate::inspector_2d::overlays::command(name, state, app) { return true; }
    if crate::inspector_event_trigger::command(name, state, app) { return true; }
    if crate::inspector_2d::inspector_sprite_shape_2d::actions::command(name, state, app) || crate::inspector_sprite_mask::command(name, state, app) { return true; }
    if inline_sprites::command(name, state, app) || crate::inspector_2d::text_style::command(name, state, app) { return true; }
    if crate::inspector_camera_follow_2d::actions::command(name, state, app) || crate::inspector_2d::inspector_ui_mask_actions::command(name, state, app) { return true; }
    if let Some(&id) = crate::inspector_2d::FOLDS.iter().find(|&&id| id == name) {
        if !state.canvas_fields_folded.remove(id) { state.canvas_fields_folded.insert(id); }
        return true;
    }
    if matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious") {
        state.canvas_picker_page = if name == "CanvasPickerNext" { state.canvas_picker_page + 1 } else { state.canvas_picker_page.saturating_sub(1) };
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    let Some(entity) = state.active_inspected_entity() else { return false };
    let multiple = state.inspected_entities().len() > 1;
    if !multiple && (crate::inspector_2d::button_scripts::reveal(name, state, app, entity) || rect_scale::command(name, state, app, entity) || crate::inspector_2d::button_extra::command(name, state, app, entity)) { return true; }
    if crate::canvas_binding_ui::tab_control(name)
        && !matches!(name, "CanvasPingCameraBtn" | "CanvasPingFirstSelectedBtn") && object_locked(state, &app.world, entity) {
        return true;
    }
    if multiple && crate::canvas_binding_ui::selection::command(name, state, app, entity) { return true; }
    if crate::canvas_binding_ui::command(name, state, app.world.get::<UiCanvas>(entity)) { return true; }
    if (matches!(name, text_overflow::WRAP | "UiAlignHPickBtn" | "CanvasEdit_UiText") || name.starts_with("CanvasPick_UiAlignHPickBtn_"))
        && matches!(text_overflow::input_role(&app.world, entity), Some(text_overflow::InputRole::Body(_))) { return true; }
    if !multiple && name == "UiTextAutoSizeToggle" {
        if auto_size_editable(state, &app.world, entity) && let Some(mut text) = app.world.get::<UiText>(entity).cloned() {
            text.auto_size.enabled = !text.auto_size.enabled;
            edit_components(state, app, entity, "Toggle Text Auto Size", [Edit::Text(Some(text))]);
        }
        return true;
    }
    if !multiple && name == "UiTextRichToggle" {
        if text_overflow::input_role(&app.world, entity).is_some() { return true; }
        if !state.is_playing && !object_locked(state, &app.world, entity)
            && let Some(mut text) = app.world.get::<UiText>(entity).cloned() {
            text.rich_text = !text.rich_text;
            edit_components(state, app, entity, "Toggle Rich Text", [Edit::Text(Some(text))]);
        }
        return true;
    }
    if crate::inspector_raw_image::command(name, state, app) { return true; }
    if crate::inspector_canvas_sprite_swap::command(name, state, app, entity) { return true; }
    if text_overflow::command(name, state, app, entity) { return true; }
    if groups::handle(name, state, app, entity) || fills::handle(name, state, app, entity) { return true; }
    if (!multiple || name == button::INTERACTABLE) && crate::canvas_nav_actions::handle(name, state, app, entity) { return true; }
    if crate::inspector_canvas_control_actions::handle(name, state, app, entity) { return true; }
    if !multiple && crate::inspector_virtual_list_actions::handle(name, state, app, entity) { return true; }
    if crate::canvas_layout_actions::handle_command(name, state, app, entity) || crate::canvas_binding_ui::handle_command(name, state, app, entity) { return true; }
    if !multiple && let Some(kind) = name.strip_prefix("Add2D_") {
        add_component(state, app, entity, kind);
        return true;
    }
    if !multiple && let Some(field) = name.strip_prefix("CanvasEdit_") && crate::lighting_2d_actions::focus_field(state, app, field) { return true; }
    if let Some(field) = name.strip_prefix("CanvasEdit_") {
        if state.inspected_entities().iter().any(|&e| object_locked(state, &app.world, e)) { return true; }
        if field == "LayoutPriority" && !multiple {
            if let Some(elem) = app.world.get::<me_scene::UiLayoutElement>(entity) {
                state.focused_input = FocusedInput::InspectorCanvas;
                state.focus_panel = FocusPanel::Inspector;
                state.numeric_field = Some(field.into());
                state.numeric_draft = elem.layout_priority.to_string();
                state.canvas_replace_draft = true;
            }
            return true;
        }
        if multiple { return selection::begin(state, app, field); }
        if matches!(field, "UiAutoSizeMin" | "UiAutoSizeMax") && !auto_size_editable(state, &app.world, entity) { return true; }
        let camera_field = field == "CamOrthoSize" || PIXEL_CAMERA_FIELDS.contains(&field);
        if camera_field && !camera::editable(state, app, entity) { return true; }
        if field == "UiText" && app.world.get::<UiText>(entity).is_some_and(|text| inline_sprites::source_read_only(state, text)) { return true; }
        if !crate::canvas_layout_actions::allows_rect_field(app, entity, field) { return true; }
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field)
            && (!camera_field || state.camera_field_owner.is_some_and(|(owner, _)| owner == entity)) { return true; }
        if (groups::is_alpha_field(field) || button::field(field)) && state.locked_entities.contains(&entity.to_bits()) { return true; }
        if let Some(value) = groups::field_value(&app.world, entity, field).or_else(|| field_edit(&app.world, entity, field, None).map(|(value, _)| value)) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.focus_panel = FocusPanel::Inspector;
            state.numeric_field = Some(field.into());
            if camera_field { state.camera_field_owner = app.world.get::<Camera3D>(entity).map(|camera| (entity, *camera)); }
            if field == "UiText" { crate::inspector_2d::text_edit::begin(state, entity, &value, None); }
            state.numeric_draft = value;
            state.canvas_replace_draft = !matches!(field, "UiText" | "ActionTarget" | "ActionTemplate" | "ActionCounter" | "ActionSprite" | "ActionScript");
        }
        return true;
    }
    if matches!(name, screen_match::SCALE | screen_match::MATCH) {
        screen_match::open(state, app, entity, name);
        return true;
    }
    if name == crate::canvas_binding_ui::CAMERA_PICKER {
        if app.world.get::<UiCanvas>(entity).is_some() && !object_locked(state, &app.world, entity) {
            state.canvas_picker_page = 0;
            crate::inspector_actions::components::MenuOwner::bind_shared_picker(state, OpenMenu::CanvasPicker, crate::canvas_binding_ui::CAMERA_PICKER);
        }
        return true;
    }
    if matches!(name, "SortingLayerPickBtn" | "CamProjPickBtn" | "CamClearFlagsPickBtn"
        | "UiAlignHPickBtn" | "UiAlignVPickBtn" | "UiBtnActionPickBtn" | "SpriteAssetPickBtn" | "UiImgSpritePickBtn") {
        if object_locked(state, &app.world, entity) { return true; }
        if matches!(name, "CamProjPickBtn" | "CamClearFlagsPickBtn") {
            if !state.inspected_entities().iter().all(|&e| camera::editable(state, app, e)) { return true; }
            let anchor = if name == "CamProjPickBtn" { "CamProjPickBtn" } else { "CamClearFlagsPickBtn" };
            state.canvas_picker_page = 0;
            crate::inspector_actions::components::MenuOwner::bind_shared_picker(state, OpenMenu::CanvasPicker, anchor);
            return true;
        }
        if matches!(name, "SpriteAssetPickBtn" | "UiImgSpritePickBtn") {
            if multiple && !selection::asset_editable(state, app, name) { return true; }
            crate::inspector_2d::sprite_browser::open(state, app, entity, name);
        }
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if let Some((picker, value)) = name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')) {
        if state.inspected_entities().iter().any(|&e| object_locked(state, &app.world, e)) {
            if state.canvas_picker.as_deref() == Some(picker) { state.close_menus(); }
            return true;
        }
        if multiple || !crate::canvas_binding_ui::apply_picker(state, app, entity, picker, value) { apply_picker(state, app, entity, picker, value); }
        return true;
    }
    if multiple { return false; }
    if matches!(name, "SpritePingAssetBtn" | "UiImgPingAssetBtn") {
        let reference = if name == "SpritePingAssetBtn" {
            app.world.get::<SpriteRenderer>(entity).map(|sprite| (sprite.sprite_guid, sprite.sprite_path.as_str(), sprite.sprite_slice_id))
        } else { app.world.get::<UiImage>(entity).map(|image| (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id)) };
        if let Some((guid, path, slice)) = reference && let Some(source) = crate::canvas_preview::resolve_sprite_source(state, guid, path)
            && let Some(dir) = source.parent() {
            state.open_folder(dir.to_owned());
            state.selected_asset = Some(source);
            state.project_sprite_slice = slice;
            state.focus_panel = FocusPanel::Project;
        }
        return true;
    }
    if name == "FixOrphanUiBtn" {
        if object_locked(state, &app.world, entity) { return true; }
        state.attach_orphan_to_canvas(app, entity);
        return true;
    }
    if name == "CamPixelPerfectToggle" {
        if object_locked(state, &app.world, entity) { return true; }
        camera::toggle_pixel(state, app, entity);
        return true;
    }
    if let Some(edit) = toggle(&app.world, entity, name) {
        if object_locked(state, &app.world, entity) { return true; }
        edit_components(state, app, entity, "Edit 2D Component", [edit]);
        return true;
    }
    false
}

#[cfg(test)]
pub(crate) fn button_add_reason(state: &EditorState, app: &App, entity: Option<Entity>) -> &'static str {
    let Some(entity) = entity else { return "Select a GameObject"; };
    let reason = crate::inspector_actions::components::blocked(state, app, entity);
    if !reason.is_empty() { return reason; }
    if app.world.get::<UiButton>(entity).is_some() { return "Already added"; }
    if app.world.get::<me_scene::UiRawImage>(entity).is_some() { return "Button requires Image and conflicts with Raw Image"; }
    crate::canvas_ops::scrollbar::mount_blocker(state, &app.world, entity, "Add2D_Button").unwrap_or("")
}

pub(crate) fn add_component(state: &mut EditorState, app: &mut App, entity: Entity, kind: &str) {
    if object_locked(state, &app.world, entity) { return; }
    if matches!(kind, "Sprite" | "Image" | "RawImage" | "Text" | "Button" | "Canvas" | "CanvasScaler" | "CanvasGroup") {
        crate::inspector_actions::multi_components::add(state, app, vec![entity], &format!("Add2D_{kind}"));
        if kind != "Sprite" { state.set_rect_tool(true); }
    } else if kind == "Navigation" { crate::canvas_nav_actions::add(state, app, entity); }
}

fn toggle(world: &World, entity: Entity, name: &str) -> Option<Edit> {
    Some(match name {
        "SpriteEnableToggle" | "SpriteFlipXToggle" | "SpriteFlipYToggle" | "OrderDecBtn" | "OrderIncBtn" => {
            let mut v = world.get::<SpriteRenderer>(entity)?.clone();
            match name {
                "SpriteEnableToggle" => v.enabled = !v.enabled,
                "SpriteFlipXToggle" => v.flip_x = !v.flip_x,
                "SpriteFlipYToggle" => v.flip_y = !v.flip_y,
                "OrderDecBtn" => v.order_in_layer = v.order_in_layer.saturating_sub(1),
                _ => v.order_in_layer = v.order_in_layer.saturating_add(1),
            }
            Edit::Sprite(Some(v))
        }
        "SpriteSizeNaturalBtn" => {
            let mut sprite = world.get::<SpriteRenderer>(entity)?.clone();
            sprite.size.take()?;
            Edit::Sprite(Some(sprite))
        }
        "CanvasPixelPerfectToggle" => {
            let mut v = *world.get::<UiCanvas>(entity)?;
            if v.render_mode == me_scene::CanvasRenderMode::WorldSpace { return None; }
            v.pixel_perfect = !v.pixel_perfect;
            Edit::Canvas(Some(v))
        }
        "UiImgPreserveAspectToggle" | "UiImgRaycastToggle" | "UiImgClipToggle" | "UiImgFlipXToggle" | "UiImgFlipYToggle" => {
            let mut v = world.get::<UiImage>(entity)?.clone();
            match name {
                "UiImgPreserveAspectToggle" => v.preserve_aspect = !v.preserve_aspect,
                "UiImgRaycastToggle" => v.raycast_target = !v.raycast_target,
                "UiImgFlipXToggle" => v.flip_x = !v.flip_x,
                "UiImgFlipYToggle" => v.flip_y = !v.flip_y,
                _ => v.clip_children = !v.clip_children,
            }
            Edit::Image(Some(v))
        }
        text_overflow::WRAP | text_overflow::RAYCAST => {
            let mut v = world.get::<UiText>(entity)?.clone();
            if name == text_overflow::WRAP { v.wrap = !v.wrap; } else { v.raycast_target = !v.raycast_target; }
            Edit::Text(Some(v))
        }
        "UiBtnInteractableToggle" => {
            let mut v = world.get::<UiButton>(entity)?.clone();
            v.interactable = !v.interactable;
            Edit::Button(Some(v))
        }
        _ => return None,
    })
}

fn apply_picker(state: &mut EditorState, app: &mut App, entity: Entity, picker: &str, value: &str) {
    if object_locked(state, &app.world, entity) { return; }
    let index = value.parse::<usize>().ok();
    let world = &app.world;
    let edit = match picker {
        "RectAnchorPresetBtn" => {
            if state.inspected_entities().len() > 1 {
                if let Some(index) = index { selection::preset(state, app, index); }
                return;
            }
            use crate::canvas_layout_actions::{allows_rect_field, driven_parent};
            if driven_parent(app, entity).is_some() || !allows_rect_field(app, entity, "RectAnchorPresetBtn") { return; }
            let Some(original) = world.get::<RectTransform>(entity).copied() else { return };
            let Some(&(_, min, max)) = index.and_then(|i| ANCHORS.get(i)) else { return };
            let [set_pivot, align] = state.canvas_pick_modifiers;
            let mut rect = RectTransform { anchor_min: min, anchor_max: max, ..original };
            if set_pivot { rect.pivot = std::array::from_fn(|i| (min[i] + max[i]) * 0.5); }
            if align {
                rect.anchored_position = [0.0; 2];
                for (axis, field) in ["RectWidth", "RectHeight"].into_iter().enumerate() {
                    if min[axis] != max[axis] && allows_rect_field(app, entity, field) { rect.size_delta[axis] = 0.0; }
                }
            } else if rect != original {
                let Some(rebased) = rebase_anchor_preset(app, entity, original, rect) else { return };
                rect = rebased;
            }
            if rect == original { return; }
            Edit::Rect(Some(rect))
        }
        "SortingLayerPickBtn" => {
            let Some(layer) = index.and_then(|i| SORTING_LAYERS.get(i)) else { return; };
            if state.inspected_entities().len() > 1 {
                return edit_selection(state, app, Kind::Sprite, |v| if let Value::Sprite(sprite) = v { sprite.sorting_layer = (*layer).into(); });
            }
            let Some(mut sprite) = world.get::<SpriteRenderer>(entity).cloned() else { return; };
            sprite.sorting_layer = (*layer).into();
            Edit::Sprite(Some(sprite))
        }
        "CamProjPickBtn" | "CamClearFlagsPickBtn" => {
            if !matches!(index, Some(0 | 1)) || state.canvas_picker.as_deref() != Some(picker)
                || crate::inspector_actions::components::current_owner(state, app) != Some(entity) { return; }
            if state.inspected_entities().len() > 1 {
                crate::inspector_actions::fields::edit_selection(state, app, Kind::Camera, |v| {
                    let Value::Camera(camera) = v else { return; };
                    if picker == "CamProjPickBtn" {
                        camera.projection = if index == Some(1) { CameraProjection::Orthographic } else { CameraProjection::Perspective };
                    } else {
                        camera.clear_flags = if index == Some(1) { CameraClearFlags::SolidColor } else { CameraClearFlags::Skybox };
                    }
                });
                return;
            }
            let Some(mut camera) = world.get::<Camera3D>(entity).copied() else { return };
            if picker == "CamProjPickBtn" {
                if index == Some(0) && world.get::<me_render::VirtualCameraRig2D>(entity).is_some() {
                    state.log("WARN", "A Virtual Camera Rig 2D requires orthographic projection.");
                    return;
                }
                camera.projection = if index == Some(1) { CameraProjection::Orthographic } else { CameraProjection::Perspective };
            } else {
                camera.clear_flags = if index == Some(1) { CameraClearFlags::SolidColor } else { CameraClearFlags::Skybox };
            }
            if world.get::<Camera3D>(entity) == Some(&camera) { return; }
            Edit::Camera(Some(camera))
        }
        screen_match::SCALE | screen_match::MATCH => {
            let Some(scaler) = screen_match::choose(state, app, entity, picker, value) else { return };
            Edit::Scaler(Some(scaler))
        }
        "UiAlignHPickBtn" | "UiAlignVPickBtn" => {
            let Some(index @ 0..=2) = index else { return; };
            let set = |text: &mut UiText| {
                if picker == "UiAlignHPickBtn" { text.h_align = [UiTextAlignH::Left, UiTextAlignH::Center, UiTextAlignH::Right][index]; }
                else { text.v_align = [UiTextAlignV::Top, UiTextAlignV::Middle, UiTextAlignV::Bottom][index]; }
            };
            if state.inspected_entities().len() > 1 {
                return edit_selection(state, app, Kind::UiText, |v| if let Value::Text(text, _) = v { set(text); });
            }
            let Some(mut text) = world.get::<UiText>(entity).cloned() else { return; };
            set(&mut text);
            Edit::Text(Some(text))
        }
        button::PICK => return button::select(state, app, entity, index),
        "SpriteAssetPickBtn" | "UiImgSpritePickBtn" => {
            crate::inspector_2d::sprite_browser::command(state, app, picker, value);
            return;
        }
        _ => return,
    };
    edit_components(state, app, entity, "Edit 2D Component", [edit]);
}

pub(crate) fn rebase_anchor_preset(app: &App, entity: Entity, original: RectTransform, mut rect: RectTransform) -> Option<RectTransform> {
    use crate::canvas_layout_actions::{allows_rect_field, frame, rect_for_slot};
    use me_ui::rect_layout::CanvasViewport;

    let frame = frame(&app.world);
    let parent = frame.and_then(|frame| frame.node(entity)).map(|node| node.parent_local_rect).or_else(|| {
        let viewport = frame.and_then(|frame| frame.view()).map_or_else(|| CanvasViewport::from_target(1920, 1080, 1.0), |view| view.viewport);
        crate::inspector_2d::inspector_parent_rect(&app.world, entity, viewport)
    });
    let Some(parent) = parent else { return Some(rect) };
    let bounds = frame.and_then(|frame| frame.unscrolled_layout_rect(entity))
        .unwrap_or_else(|| me_ui_bridge::rect_spec(&original).solve(parent));
    let rebased = rect_for_slot(rect, bounds, parent);
    for (axis, (position, size)) in [("RectPosX", "RectWidth"), ("RectPosY", "RectHeight")].into_iter().enumerate() {
        if (rect.anchor_min[axis], rect.anchor_max[axis]) == (original.anchor_min[axis], original.anchor_max[axis]) { continue; }
        if allows_rect_field(app, entity, position) { rect.anchored_position[axis] = rebased.anchored_position[axis]; }
        if allows_rect_field(app, entity, size) { rect.size_delta[axis] = rebased.size_delta[axis]; }
    }
    rect.anchored_position.into_iter().chain(rect.size_delta).all(f32::is_finite).then_some(rect)
}

pub(crate) fn bind_asset(state: &mut EditorState, app: &mut App, picker: &str, path: &Path, slice: u32) {
    let Some(entity) = state.active_inspected_entity() else { return };
    if object_locked(state, &app.world, entity) || state.inspected_entities().len() > 1 && !selection::asset_editable(state, app, picker) { return; }
    if let Some(reference) = load_sprite_reference(state, path, slice) {
        edit_asset_reference(state, app, entity, picker, (reference.guid, reference.path, reference.slice_id));
    }
}

pub(crate) fn sprite_choice(state: &EditorState, value: &str) -> Option<(std::path::PathBuf, u32)> {
    let (index, slice) = value.split_once('-').unwrap_or((value, "0"));
    Some((state.asset_index.get(index.parse::<usize>().ok()?)?.path.clone(), slice.parse().ok()?))
}

pub(crate) fn load_sprite_reference(state: &mut EditorState, path: &Path, slice: u32) -> Option<me_scene::InlineSpriteRef> {
    let relative = state.rel_path(path);
    let metadata = (|| -> std::io::Result<AssetMeta> {
        let _pins = crate::asset_db::creation::pin_folder(state, path.parent().ok_or_else(|| std::io::Error::other("Missing Sprite folder"))?)?;
        let _source = me_project::open_plain_file(path, false, false)?;
        let sidecar = AssetMeta::sidecar_path(path);
        match me_project::open_plain_file(&sidecar, false, false) {
            Ok(_sidecar) => AssetMeta::read(path, &relative, ImporterKind::Sprite).map_err(std::io::Error::other),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && slice == 0 => {
                let meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
                me_project::atomic_ron(&sidecar, &meta, false).map_err(std::io::Error::other)?;
                Ok(meta)
            }
            Err(error) => Err(error),
        }
    })();
    match metadata {
        Ok(meta) if meta.importer == ImporterKind::Sprite && (slice == 0 || meta.sprite.slices.iter().any(|region| region.id == slice)) => {
            return Some(me_scene::InlineSpriteRef { guid: Some(meta.guid), path: relative, slice_id: slice });
        }
        Ok(_) => state.log("ERR", format!("Invalid Sprite reference: {relative} #{slice}")),
        Err(err) => state.log("ERR", format!("Sprite metadata: {err}")),
    }
    None
}

pub(crate) fn edit_asset_reference(state: &mut EditorState, app: &mut App, entity: Entity, picker: &str, reference: (Option<me_base::AssetGuid>, String, u32)) {
    if state.inspected_entities().len() > 1 {
        if state.active_inspected_entity() != Some(entity) || !selection::asset_editable(state, app, picker) { return; }
        let kind = if picker == "SpriteAssetPickBtn" { Kind::Sprite } else { Kind::UiImage };
        return edit_selection(state, app, kind, |value| match value {
            Value::Sprite(s) => (s.sprite_guid, s.sprite_path, s.sprite_slice_id) = reference.clone(),
            Value::Image(i) => (i.sprite_guid, i.sprite_path, i.sprite_slice_id) = reference.clone(),
            _ => {}
        });
    }
    if state.inspected_entity() != Some(entity) || object_locked(state, &app.world, entity) { return; }
    if let Some(guid) = reference.0 {
        use me_anim::anim2d::{SpriteFrameRef, TrackProperty2D, TrackValue2D};
        let property = if picker == "SpriteAssetPickBtn" { TrackProperty2D::SpriteFrame } else { TrackProperty2D::ImageFrame };
        let frame = SpriteFrameRef { sprite_guid: guid, sprite_path: reference.1.clone(), sprite_slice_id: reference.2 };
        if crate::timeline_2d_actions::auto_record(state, &app.world, entity, [(property, TrackValue2D::SpriteFrame(frame))]) { return; }
    }
    let edit = if picker == "SpriteAssetPickBtn" {
        let Some(mut sprite) = app.world.get::<SpriteRenderer>(entity).cloned() else { return };
        (sprite.sprite_guid, sprite.sprite_path, sprite.sprite_slice_id) = reference;
        Edit::Sprite(Some(sprite))
    } else {
        let Some(mut image) = app.world.get::<UiImage>(entity).cloned() else { return };
        (image.sprite_guid, image.sprite_path, image.sprite_slice_id) = reference;
        Edit::Image(Some(image))
    };
    edit_components(state, app, entity, "Edit 2D Component", [edit]);
}

pub(crate) fn tab_field(state: &mut EditorState, app: &mut App, reverse: bool) -> bool {
    let sprite_neighbor = adaptive::tab_neighbor(state, app, reverse);
    let (field, layout) = if let Some(field) = sprite_neighbor { (field.to_owned(), None) } else {
        let order = state.canvas_tab_order.borrow();
        let (body, fields) = &*order;
        let count = fields.len();
        if count == 0 { return false; }
        let current = fields.iter().position(|(name, _)| {
            if state.focused_input == FocusedInput::InspectorNumber {
                return crate::insp_widgets::number_control(name).is_some_and(|field| state.numeric_field.as_deref() == Some(field));
            }
            let focus = if state.focused_input == FocusedInput::InspectorCanvas { state.numeric_field.as_deref() } else { state.canvas_controls.focus.as_deref() };
            focus == Some(name.as_str()) || focus == Some(aspect::FIELD) && name == aspect::RATIO
                || focus == Some("CanvasEdit_OrderInLayer") && name == "OrderInLayer"
        });
        let index = match current {
            Some(i) if reverse => (i + count - 1) % count,
            Some(i) => (i + 1) % count,
            None if reverse => count - 1,
            None => 0,
        };
        let (field, rect) = &fields[index];
        (field.clone(), Some((*body, *rect)))
    };
    if state.focused_input == FocusedInput::InspectorNumber {
        crate::inspector_actions::commit_inspector_number(state, app);
        if state.focused_input == FocusedInput::InspectorNumber { return true; }
    }
    use crate::inspector_canvas_control_actions as controls;
    let graphic_effect = crate::inspector_graphic_effects::tab_control(state, &field);
    let scrollbar_control = crate::inspector_standard_control_actions::is_scrollbar_control(&field);
    let trail_control = crate::inspector_panel::trail::tab_control(state, &field);
    if graphic_effect || trail_control { crate::keyboard::finish_text_focus(state, app); }
    let text_control = text_overflow::tab_control(&field);
    let grid_control = crate::inspector_tilemap::tab_control(&field);
    let swap_control = crate::inspector_skin2d::swap::tab_control(&field);
    let sprite_swap = crate::inspector_canvas_sprite_swap::tab_control(&field);
    let gradient_control = crate::inspector_image_fill::gradient::tab_control(&field);
    let event_trigger = crate::inspector_event_trigger::tab_control(&field);
    let raw_control = crate::inspector_raw_image::tab_control(&field);
    let canvas_control = crate::canvas_binding_ui::tab_control(&field);
    let sprite_control = adaptive::control(&field);
    let direct = sprite_control || canvas_control || raw_control || event_trigger || gradient_control || sprite_swap || grid_control || swap_control || field == aspect::PICK || text_control || graphic_effect || trail_control || scrollbar_control || controls::is_field(&field) || controls::is_check(&field) || fills::is_control(&field) || crate::inspector_virtual_list::input::is_field(&field);
    let command = if direct { field.clone() } else { format!("CanvasEdit_{field}") };
    if state.focused_input == FocusedInput::InspectorCanvas && !crate::physics_2d::same_draft_group(state, &command) && !crate::inspector_raw_image::same_group(state, &command) {
        if !adaptive::finish_text(state, app, false) && !aspect::cancel_ratio(state) && !controls::cancel_softness_draft(state) && !fills::finish_draft(state, app, false) { commit_field(state, app); }
        if state.focused_input == FocusedInput::InspectorCanvas { return true; }
    }
    if let Some((body, rect)) = layout {
        let offset = if rect.y < body.y { rect.y - body.y } else { (rect.y + rect.height - body.y - body.height).max(0.0) };
        if field.starts_with("P2_Gravity_") { state.physics_ui.settings_scroll = (state.physics_ui.settings_scroll + offset).max(0.0); }
        else {
            let scroll = state.prefab_ui.reveal_scroll.take().or(state.script_ui.reveal_scroll.take()).unwrap_or(state.insp_scroll);
            state.insp_scroll = (scroll + offset).max(0.0);
        }
    } else if let Some(field) = sprite_neighbor { adaptive::reveal_tab(state, field); }
    if crate::insp_widgets::shared_tab_control(&field) {
        state.canvas_controls.focus = Some(field.clone());
        if let Some(id) = crate::insp_widgets::number_control(&field) {
            crate::inspector_actions::begin_number_edit(state, app, id);
        } else if field == "Particle2DFoldComponent" {
            crate::inspector_particle_2d::focus_component(state);
        }
        return true;
    }
    if sprite_control { adaptive::set_tab(state, app, &field); return true; }
    state.canvas_controls.focus = (canvas_control || raw_control || event_trigger || gradient_control || sprite_swap || grid_control || swap_control || command == aspect::PICK || text_control || graphic_effect || trail_control || scrollbar_control || controls::is_check(&command) || fills::is_control(&command)).then_some(command.clone());
    if state.canvas_controls.focus.is_none() && !crate::inspector_tilemap::command(&command, state, app) && !crate::physics_2d::begin_field(&command, state, app) { handle_command(&command, state, app); }
    if field == "OrderInLayer" { state.canvas_controls.focus = Some(command); }
    true
}

pub(crate) const PIXEL_CAMERA_FIELDS: [&str; 3] = ["CamPixelRefX", "CamPixelRefY", "CamPixelPpu"];
pub(crate) const PIXEL_CAMERA_FIELD_ERROR: &str = "Enter an integer from 1 to 4096.";

pub(crate) fn pixel_camera_value(input: &str) -> Option<u32> {
    input.trim().parse::<u32>().ok().filter(|value| (1..=4096).contains(value))
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App) {
    if crate::rig_3d::finish_field(state, app, false) { return; }
    if crate::inspector_2d::text_edit::finish(state, app) { return; }
    if rect_scale::finish(state, app) { return; }
    if crate::inspector_2d::shared_order_invalid(state)
        && state.active_inspected_entity().is_some_and(|entity| !object_locked(state, &app.world, entity)) { return; }
    if adaptive::finish_text(state, app, true) { return; }
    if crate::inspector_raw_image::finish(state, app) { return; }
    use crate::inspector_canvas_control_actions as controls;
    if aspect::finish_ratio(state, app) { return; }
    if crate::inspector_camera_follow_2d::actions::finish_field(state, app).is_some() { return; }
    if fills::finish_draft(state, app, true) { return; }
    if crate::inspector_tilemap::commit_field(state, app) { return; }
    if crate::inspector_components::physics_3d::commit_field(state, app, true) { return; }
    if crate::physics_2d::commit_field(state, app, true) { return; }
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    if crate::inspector_sorting_group::actions::commit_field(state, app, &field) { return; }
    if crate::inspector_ik2d::input::commit_field(state, app, &field) { return; }
    let replace = std::mem::take(&mut state.canvas_replace_draft);
    if crate::inspector_2d::raycast_padding::commit(&field, state, app) { return; }
    if crate::inspector_2d::progress_bar::commit(state, app, &field) { return; }
    if crate::inspector_2d::button_extra::commit(state, app, &field) { return; }
    if crate::inspector_2d::text_tmp::commit(state, app, &field) { return; }
    if field == "LayoutPriority" && let Some(owner) = state.inspected_entity() {
        if !state.is_playing && !state.is_paused && !object_locked(state, &app.world, owner)
            && let Ok(priority) = state.numeric_draft.trim().parse::<i32>()
            && let Some(mut elem) = app.world.get::<me_scene::UiLayoutElement>(owner).copied()
            && elem.layout_priority != priority
        {
            elem.layout_priority = priority;
            edit_components(state, app, owner, "Edit Layout Priority", [Edit::LayoutElement(Some(elem))]);
        }
        return;
    }
    if crate::inspector_standard_control_actions::selection::finish(state, app, &field, replace) { return; }
    if controls::selection::finish(state, app, &field, replace) { return; }
    if selection::finish(state, app, &field, replace) { return; }
    if field.starts_with("Layout") && let Some(owner) = state.active_inspected_entity() {
        crate::canvas_layout_actions::commit_field(state, app, owner, &field, replace);
        return;
    }
    if controls::SOFTNESS.contains(&field.as_str()) || controls::NORM.contains(&field.as_str()) {
        state.ime_preedit.clear();
        if replace && let Some(owner) = state.inspected_entity()
            && controls::value(&app.world, owner, &field).as_deref() == Some(state.numeric_draft.as_str()) { return; }
    }
    if crate::render_texture_actions::commit_field(state, &field) { return; }
    if crate::inspector_2d::inspector_sprite_shape_2d::fields::commit(state, app, &field) || crate::inspector_sprite_mask::commit_field(state, app, &field) { return; }
    if inline_sprites::commit_field(state, app, &field) || crate::inspector_2d::text_style::commit(state, app, &field) { return; }
    if crate::sprite_authoring_ui::unchanged_input(state, &field) { return; }
    if crate::inspector_skin2d::commit_field(state, &field) { return; }
    if crate::lighting_2d_actions::commit_field(state, app, &field) { return; }
    if crate::animator_layers_3d::commit_field(state, app, &field) { return; }
    if crate::animator_sub_state_machine_3d::commit_field(state, app, &field) { return; }
    if crate::animator_skin3d_ext::authoring::commit_field(state, app, &field) { return; }
    if crate::inspector_components::animator::graph::commit_field(state, app, &field)
        || crate::animator_override_layers::commit_field(state, app, &field)
        || crate::animator_sub_state_machine::commit_field(state, app, &field)
        || crate::inspector_anim2d::blend::commit_field(state, app, &field) { return; }
    if field == crate::animator_override_preview::WEIGHT {
        let text = state.numeric_draft.clone();
        crate::animator_override_preview::field(&field, &text, state, app);
        return;
    }
    if crate::timeline_2d_actions::commit_field(state, app, &field) || crate::sprite_importer::commit_field(state, &field) || crate::sprite_atlas_ui::commit_field(state, &field) { return; }
    let Some(entity) = state.inspected_entity() else { return };
    if crate::inspector_virtual_list::input::commit_field(state, app, entity, &field) { return; }
    if object_locked(state, &app.world, entity) { return; }
    if matches!(field.as_str(), "UiAutoSizeMin" | "UiAutoSizeMax") {
        if !auto_size_editable(state, &app.world, entity) { return; }
        let Some((_, Edit::Text(Some(text)))) = field_edit(&app.world, entity, &field, Some(&state.numeric_draft)) else {
            state.log("WARN", "Auto Size requires a number between 1 and 512, with Min no greater than Max.");
            return;
        };
        if app.world.get::<UiText>(entity) != Some(&text) {
            edit_components(state, app, entity, "Edit Text Auto Size", [Edit::Text(Some(text))]);
        }
        return;
    }
    if field == "UiText" && (matches!(text_overflow::input_role(&app.world, entity), Some(text_overflow::InputRole::Body(_)))
        || app.world.get::<UiText>(entity).is_some_and(|text| inline_sprites::source_read_only(state, text))) { return; }
    if crate::inspector_2d::inspector_ui_mask_actions::commit_field(state, app, entity, &field) { return; }
    if field == "CamOrthoSize" || PIXEL_CAMERA_FIELDS.contains(&field.as_str()) {
        if !camera::editable(state, app, entity) { return; }
        if let Some((owner, before)) = state.camera_field_owner
            && (owner != entity || app.world.get::<Camera3D>(owner) != Some(&before)) {
            state.camera_field_owner = None;
            return;
        }
    }
    if PIXEL_CAMERA_FIELDS.contains(&field.as_str()) {
        if let Some((_, Edit::Camera(Some(camera)))) = field_edit(&app.world, entity, &field, Some(&state.numeric_draft)) {
            state.camera_field_owner = None;
            if app.world.get::<Camera3D>(entity).and_then(|original| original.pixel_perfect_2d) != camera.pixel_perfect_2d {
                edit_components(state, app, entity, "Edit Pixel Perfect 2D", [Edit::Camera(Some(camera))]);
            }
        } else if app.world.get::<Camera3D>(entity).is_some_and(|camera| camera.pixel_perfect_2d.is_some()) {
            state.numeric_field = Some(field);
            state.focused_input = FocusedInput::InspectorCanvas;
        }
        return;
    }
    if field == "CamOrthoSize" { state.camera_field_owner = None; }
    if button::field(&field) && state.locked_entities.contains(&entity.to_bits()) { return; }
    let draft = state.numeric_draft.clone();
    if groups::commit_field(state, app, entity, &field, &draft) || groups::edit_action_field(state, app, entity, &field, &draft) { return; }
    if controls::edit_field(state, app, entity, &field, &draft) { return; }
    if !crate::canvas_layout_actions::allows_rect_field(app, entity, &field) { return; }
    if let Some((old, edit)) = field_edit(&app.world, entity, &field, Some(&state.numeric_draft)) {
        if matches!(field.as_str(), "RectPosX" | "RectPosY") && let Edit::Rect(Some(rect)) = &edit {
            use me_anim::anim2d::{TrackProperty2D, TrackValue2D};
            if crate::timeline_2d_actions::auto_record(state, &app.world, entity, [(TrackProperty2D::AnchoredPosition, TrackValue2D::AnchoredPosition(rect.anchored_position))]) { return; }
        }
        if old != state.numeric_draft { edit_components(state, app, entity, "Edit 2D Component", [edit]); }
    } else if field == "RectRotZ" {
        state.numeric_field = Some(field);
        state.focused_input = FocusedInput::InspectorCanvas;
    }
}

fn auto_size_editable(state: &EditorState, world: &World, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none() && !object_locked(state, world, entity)
        && !matches!(text_overflow::input_role(world, entity), Some(text_overflow::InputRole::Body(_)))
}

pub(crate) fn field_edit(world: &World, entity: Entity, field: &str, draft: Option<&str>) -> Option<(String, Edit)> {
    fn float(value: &mut f32, draft: Option<&str>, range: std::ops::RangeInclusive<f32>) -> Option<String> {
        let before = value.to_string();
        if let Some(input) = draft {
            let parsed: f32 = input.trim().parse().ok()?;
            if !parsed.is_finite() { return None; }
            *value = parsed.clamp(*range.start(), *range.end());
        }
        Some(before)
    }
    fn integer(value: &mut i32, draft: Option<&str>) -> Option<String> {
        let before = value.to_string();
        if let Some(input) = draft { *value = input.trim().parse().ok()?; }
        Some(before)
    }
    fn text(value: &mut String, draft: Option<&str>) -> String {
        if let Some(input) = draft { std::mem::replace(value, input.into()) } else { value.clone() }
    }
    let wide = -1_000_000.0..=1_000_000.0;
    let axis = usize::from(matches!(field, "RectPosY" | "RectHeight" | "RectTop" | "RectBottom") || field.ends_with('Y'));
    Some(match field {
        "OrderInLayer" => {
            let mut v = world.get::<SpriteRenderer>(entity)?.clone();
            (integer(&mut v.order_in_layer, draft)?, Edit::Sprite(Some(v)))
        }
        "PlaneDistance" | "WorldPpu" => {
            let mut v = *world.get::<UiCanvas>(entity)?;
            let old = if field == "PlaneDistance" {
                float(&mut v.plane_distance, draft, f32::MIN..=f32::MAX)?
            } else {
                if draft.is_some_and(|input| input.trim().parse::<f32>().ok().is_none_or(|value| value <= 0.0)) { return None; }
                float(&mut v.world_pixels_per_unit, draft, f32::MIN..=f32::MAX)?
            };
            (old, Edit::Canvas(Some(v)))
        }
        "CanvasSortOrder" => {
            let mut v = *world.get::<UiCanvas>(entity)?;
            (integer(&mut v.sorting_order, draft)?, Edit::Canvas(Some(v)))
        }
        "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor" | "CanvasFallbackDpi" | "CanvasSpriteDpi" | "CanvasRefPpu" => {
            let mut v = *world.get::<CanvasScaler>(entity)?;
            let old = match field {
                "CanvasMatch" => float(&mut v.match_width_or_height, draft, 0.0..=1.0),
                "CanvasFactor" => float(&mut v.scale_factor, draft, 0.01..=100.0),
                "CanvasFallbackDpi" => float(&mut v.fallback_screen_dpi, draft, 1.0..=1000.0),
                "CanvasSpriteDpi" => float(&mut v.default_sprite_dpi, draft, 1.0..=1000.0),
                "CanvasRefPpu" => float(&mut v.reference_pixels_per_unit, draft, 0.01..=10000.0),
                _ => float(&mut v.reference_resolution[axis], draft, 1.0..=16384.0),
            }?;
            (old, Edit::Scaler(Some(v)))
        }
        "CamOrthoSize" => {
            let mut v = *world.get::<Camera3D>(entity)?;
            (float(&mut v.orthographic_size, draft, 0.01..=10000.0)?, Edit::Camera(Some(v)))
        }
        "CamPixelRefX" | "CamPixelRefY" | "CamPixelPpu" => {
            let mut camera = *world.get::<Camera3D>(entity)?;
            let settings = camera.pixel_perfect_2d.as_mut()?;
            let value = if field == "CamPixelPpu" { &mut settings.assets_pixels_per_unit } else { &mut settings.reference_resolution[axis] };
            let old = value.to_string();
            if let Some(input) = draft { *value = pixel_camera_value(input)?; }
            (old, Edit::Camera(Some(camera)))
        }
        "SpriteSizeX" | "SpriteSizeY" => {
            let mut sprite = world.get::<SpriteRenderer>(entity)?.clone();
            let old = sprite.size.map_or(String::new(), |size| size[axis].to_string());
            if let Some(input) = draft {
                if input.trim().is_empty() { sprite.size = None; }
                else {
                    let value = input.trim().parse::<f32>().ok().filter(|value| value.is_finite() && *value >= 0.0)?;
                    sprite.size.get_or_insert([1.0; 2])[axis] = value;
                }
            }
            (old, Edit::Sprite(Some(sprite)))
        }
        "UiImageRadius" => {
            let mut v = world.get::<UiImage>(entity)?.clone();
            (float(&mut v.corner_radius, draft, 0.0..=64.0)?, Edit::Image(Some(v)))
        }
        "UiAutoSizeMin" | "UiAutoSizeMax" => {
            let mut text = world.get::<UiText>(entity)?.clone();
            if !text.auto_size.enabled { return None; }
            let [mut min, mut max] = text.auto_size.bounds();
            let value = if field == "UiAutoSizeMin" { &mut min } else { &mut max };
            let old = value.to_string();
            if let Some(draft) = draft {
                *value = draft.trim().parse::<f32>().ok()?;
                if !(1.0..=max).contains(&min) || !(min..=512.0).contains(&max) { return None; }
                text.auto_size.min = min;
                text.auto_size.max = max;
            }
            (old, Edit::Text(Some(text)))
        }
        "UiText" | "UiFontSize" | "UiLineHeight" => {
            let mut v = world.get::<UiText>(entity)?.clone();
            let old = match field {
                "UiText" => text(&mut v.text, draft),
                "UiLineHeight" => float(&mut v.line_height_scale, draft, 0.8..=2.5)?,
                _ => float(&mut v.font_size, draft, 1.0..=512.0)?,
            };
            (old, Edit::Text(Some(v)))
        }
        id if button::field(id) => {
            let mut v = world.get::<UiButton>(entity)?.clone();
            let old = match (&mut v.on_click, field) {
                (Binding::SetText { target_name, .. } | Binding::ToggleEntityActive { target_name } | Binding::SetButtonInteractable { target_name, .. } | Binding::SetCanvasGroupState { target_name, .. }, "ActionTarget") => text(target_name, draft),
                (Binding::SetText { template, .. }, "ActionTemplate") => text(template, draft),
                (Binding::SetCanvasGroupState { alpha: Some(alpha), .. }, groups::ACTION_ALPHA) => {
                    let old = alpha.to_string();
                    if let Some(draft) = draft { *alpha = groups::alpha_draft(draft)?; }
                    old
                }
                (Binding::DemoCounterAndSwapSpriteOrder { counter_text_name, .. }, "ActionCounter") => text(counter_text_name, draft),
                (Binding::DemoCounterAndSwapSpriteOrder { sprite_entity_name, .. }, "ActionSprite") => text(sprite_entity_name, draft),
                (Binding::DemoCounterAndSwapSpriteOrder { alt_order, .. }, "ActionOrder") => integer(alt_order, draft)?,
                (Binding::ScriptCallback { fn_name }, "ActionScript") => text(fn_name, draft),
                _ => return None,
            };
            (old, Edit::Button(Some(v)))
        }
        _ => {
            let mut r = *world.get::<RectTransform>(entity)?;
            let p = r.pivot[axis];
            let old = match field {
                "RectRotZ" => float(&mut r.rotation_degrees, draft, f32::MIN..=f32::MAX)?,
                "RectPosX" | "RectPosY" => float(&mut r.anchored_position[axis], draft, wide)?,
                "RectDeltaX" | "RectDeltaY" if r.anchor_min[axis] < r.anchor_max[axis] => float(&mut r.size_delta[axis], draft, wide)?,
                "RectWidth" | "RectHeight" | "RectDeltaX" | "RectDeltaY" => float(&mut r.size_delta[axis], draft, 0.0..=1_000_000.0)?,
                "AnchorMinX" | "AnchorMinY" => float(&mut r.anchor_min[axis], draft, 0.0..=r.anchor_max[axis])?,
                "AnchorMaxX" | "AnchorMaxY" => float(&mut r.anchor_max[axis], draft, r.anchor_min[axis]..=1.0)?,
                "PivotX" | "PivotY" => float(&mut r.pivot[axis], draft, 0.0..=1.0)?,
                "RectLeft" | "RectRight" | "RectBottom" | "RectTop" => {
                    let mut low = r.anchored_position[axis] - p * r.size_delta[axis];
                    let mut high = -r.anchored_position[axis] - (1.0 - p) * r.size_delta[axis];
                    let old = float(if matches!(field, "RectLeft" | "RectBottom") { &mut low } else { &mut high }, draft, wide)?;
                    r.size_delta[axis] = -(low + high);
                    r.anchored_position[axis] = low + p * r.size_delta[axis];
                    old
                }
                _ => return None,
            };
            (old, Edit::Rect(Some(r)))
        }
    })
}
