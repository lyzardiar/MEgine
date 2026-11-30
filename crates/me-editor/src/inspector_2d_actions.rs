//! Typed Inspector modifications for authored Canvas and Sprite components.

use crate::canvas_ops::{SORTING_LAYERS, edit_components};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{Entity, World};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, SpriteRenderer};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{ButtonClickBinding as Binding, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText, UiTextAlignH, UiTextAlignV};

const ANCHORS: [(&str, [f32; 2], [f32; 2]); 9] = [
    ("Top Left", [0.0, 1.0], [0.0, 1.0]), ("Top Center", [0.5, 1.0], [0.5, 1.0]), ("Top Right", [1.0, 1.0], [1.0, 1.0]),
    ("Middle Center", [0.5; 2], [0.5; 2]),
    ("Bottom Left", [0.0; 2], [0.0; 2]), ("Bottom Center", [0.5, 0.0], [0.5, 0.0]), ("Bottom Right", [1.0, 0.0], [1.0, 0.0]),
    ("Stretch Horizontal Top", [0.0, 1.0], [1.0, 1.0]), ("Stretch All", [0.0; 2], [1.0; 2]),
];

pub(crate) fn anchor_name(rect: &RectTransform) -> &'static str {
    ANCHORS.iter().find(|(_, min, max)| rect.anchor_min == *min && rect.anchor_max == *max).map_or("Custom", |entry| entry.0)
}

pub(crate) fn binding_name(binding: &Binding) -> &'static str {
    match binding {
        Binding::None => "None",
        Binding::SetText { .. } => "Set Text",
        Binding::ToggleEntityActive { .. } => "Toggle Entity Active",
        Binding::DemoCounterAndSwapSpriteOrder { .. } => "Swap Sprite Order & Counter",
        Binding::ScriptCallback { .. } => "Script Callback",
    }
}

pub(crate) fn picker_entries(state: &EditorState) -> Vec<MenuEntry> {
    let Some(picker) = state.canvas_picker.as_deref() else { return Vec::new() };
    if let Some(entries) = crate::sprite_importer::picker_entries(picker) { return entries; }
    let values: &[&str] = match picker {
        "RectAnchorPresetBtn" => return ANCHORS.iter().enumerate().map(|(i, entry)| item(format!("CanvasPick_{picker}_{i}"), None, entry.0, "")).collect(),
        "SortingLayerPickBtn" => &SORTING_LAYERS,
        "CamProjPickBtn" => &["Perspective", "Orthographic"],
        "CamClearFlagsPickBtn" => &["Skybox", "Solid Color"],
        "CanvasScaleModePickBtn" => &["Scale With Screen Size", "Constant Pixel Size"],
        "UiAlignHPickBtn" => &["Left", "Center", "Right"],
        "UiAlignVPickBtn" => &["Top", "Middle", "Bottom"],
        "UiBtnActionPickBtn" => &["None", "Set Text", "Toggle Entity Active", "Swap Sprite Order & Counter", "Script Callback"],
        "SpriteAssetPickBtn" | "UiImgSpritePickBtn" => {
            let mut entries = vec![item(format!("CanvasPick_{picker}_none"), None, "None (Solid Quad)", "")];
            let mut images: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, e)| !e.is_dir && crate::canvas_ops::image_asset(&e.path)).collect();
            images.sort_by_key(|(_, entry)| (entry.path.parent() != Some(&state.current_dir), &entry.path));
            const PAGE_SIZE: usize = 16;
            let page = state.canvas_picker_page.min(images.len().saturating_sub(1) / PAGE_SIZE);
            for (index, entry) in images.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
                entries.push(item(format!("CanvasPick_{picker}_{index}"), None, &entry.name, ""));
            }
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if (page + 1) * PAGE_SIZE < images.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            return entries;
        }
        _ => return Vec::new(),
    };
    values.iter().enumerate().map(|(i, name)| item(format!("CanvasPick_{picker}_{i}"), None, *name, "")).collect()
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(&id) = crate::inspector_2d::FOLDS.iter().find(|&&id| id == name) {
        if !state.canvas_fields_folded.remove(id) { state.canvas_fields_folded.insert(id); }
        return true;
    }
    if matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious") {
        state.canvas_picker_page = if name == "CanvasPickerNext" { state.canvas_picker_page + 1 } else { state.canvas_picker_page.saturating_sub(1) };
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false };
    if let Some(kind) = name.strip_prefix("Add2D_") {
        add_component(state, app, entity, kind);
        return true;
    }
    if let Some(field) = name.strip_prefix("CanvasEdit_") {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
        if let Some((value, _)) = field_edit(&app.world, entity, field, None) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.focus_panel = FocusPanel::Inspector;
            state.numeric_field = Some(field.into());
            state.numeric_draft = value;
            state.canvas_replace_draft = !matches!(field, "UiText" | "ActionTarget" | "ActionTemplate" | "ActionCounter" | "ActionSprite" | "ActionScript");
        }
        return true;
    }
    if matches!(name, "RectAnchorPresetBtn" | "SortingLayerPickBtn" | "CamProjPickBtn" | "CamClearFlagsPickBtn" | "CanvasScaleModePickBtn"
        | "UiAlignHPickBtn" | "UiAlignVPickBtn" | "UiBtnActionPickBtn" | "SpriteAssetPickBtn" | "UiImgSpritePickBtn") {
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if let Some((picker, value)) = name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')) {
        apply_picker(state, app, entity, picker, value);
        return true;
    }
    if name == "SpritePingAssetBtn" {
        if let Some(sprite) = app.world.get::<SpriteRenderer>(entity) {
            let path = state.project_root.join(&sprite.sprite_path);
            if path.is_file() && let Some(dir) = path.parent() { state.open_folder(dir.to_owned()); state.selected_asset = Some(path); }
        }
        return true;
    }
    if name == "FixOrphanUiBtn" {
        state.attach_orphan_to_canvas(app, entity);
        return true;
    }
    if let Some(edit) = toggle(&app.world, entity, name) {
        edit_components(state, app, entity, "Edit 2D Component", [edit]);
        return true;
    }
    false
}

fn add_component(state: &mut EditorState, app: &mut App, entity: Entity, kind: &str) {
    let world = &app.world;
    let mut edits = Vec::new();
    if kind != "Sprite" && world.get::<RectTransform>(entity).is_none() {
        let rect = if kind == "Canvas" { crate::canvas_ops::stretch_rect() } else { RectTransform::default() };
        edits.push(Edit::Rect(Some(rect)));
    }
    match kind {
        "Sprite" if world.get::<SpriteRenderer>(entity).is_none() => edits.push(Edit::Sprite(Some(SpriteRenderer::default()))),
        "Canvas" if world.get::<UiCanvas>(entity).is_none() => {
            if world.get::<CanvasScaler>(entity).is_none() { edits.push(Edit::Scaler(Some(CanvasScaler::default()))); }
            edits.push(Edit::Canvas(Some(UiCanvas::default())));
        }
        "Image" if world.get::<UiImage>(entity).is_none() => edits.push(Edit::Image(Some(UiImage::default()))),
        "Text" if world.get::<UiText>(entity).is_none() => edits.push(Edit::Text(Some(UiText::default()))),
        "Button" if world.get::<UiButton>(entity).is_none() => {
            if world.get::<UiImage>(entity).is_none() { edits.push(Edit::Image(Some(UiImage::default()))); }
            edits.push(Edit::Button(Some(UiButton::default())));
        }
        _ => return,
    }
    edit_components(state, app, entity, "Add 2D Component", edits);
    if kind != "Sprite" { state.set_rect_tool(true); }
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
        "CanvasPixelPerfectToggle" => {
            let mut v = *world.get::<UiCanvas>(entity)?;
            v.pixel_perfect = !v.pixel_perfect;
            Edit::Canvas(Some(v))
        }
        "UiImgPreserveAspectToggle" | "UiImgRaycastToggle" | "UiImgClipToggle" => {
            let mut v = world.get::<UiImage>(entity)?.clone();
            match name {
                "UiImgPreserveAspectToggle" => v.preserve_aspect = !v.preserve_aspect,
                "UiImgRaycastToggle" => v.raycast_target = !v.raycast_target,
                _ => v.clip_children = !v.clip_children,
            }
            Edit::Image(Some(v))
        }
        "UiTextWrapToggle" | "UiTextRaycastToggle" => {
            let mut v = world.get::<UiText>(entity)?.clone();
            if name == "UiTextWrapToggle" { v.wrap = !v.wrap; } else { v.raycast_target = !v.raycast_target; }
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
    let index = value.parse::<usize>().ok();
    let world = &app.world;
    let edit = match picker {
        "RectAnchorPresetBtn" => {
            let Some(mut rect) = world.get::<RectTransform>(entity).copied() else { return };
            let Some(&(_, min, max)) = index.and_then(|i| ANCHORS.get(i)) else { return };
            rect.anchor_min = min;
            rect.anchor_max = max;
            if state.canvas_pick_modifiers[0] { rect.pivot = std::array::from_fn(|i| (min[i] + max[i]) * 0.5); }
            if state.canvas_pick_modifiers[1] {
                rect.anchored_position = [0.0; 2];
                for axis in 0..2 { if min[axis] != max[axis] { rect.size_delta[axis] = 0.0; } }
            }
            Edit::Rect(Some(rect))
        }
        "SortingLayerPickBtn" => {
            let (Some(mut sprite), Some(layer)) = (world.get::<SpriteRenderer>(entity).cloned(), index.and_then(|i| SORTING_LAYERS.get(i))) else { return };
            sprite.sorting_layer = (*layer).into();
            Edit::Sprite(Some(sprite))
        }
        "CamProjPickBtn" | "CamClearFlagsPickBtn" => {
            let Some(mut camera) = world.get::<Camera3D>(entity).copied() else { return };
            if picker == "CamProjPickBtn" {
                camera.projection = if index == Some(1) { CameraProjection::Orthographic } else { CameraProjection::Perspective };
            } else {
                camera.clear_flags = if index == Some(1) { CameraClearFlags::SolidColor } else { CameraClearFlags::Skybox };
            }
            Edit::Camera(Some(camera))
        }
        "CanvasScaleModePickBtn" => {
            let Some(mut scaler) = world.get::<CanvasScaler>(entity).copied() else { return };
            scaler.scale_mode = if index == Some(1) { CanvasScaleMode::ConstantPixelSize } else { CanvasScaleMode::ScaleWithScreenSize };
            Edit::Scaler(Some(scaler))
        }
        "UiAlignHPickBtn" | "UiAlignVPickBtn" => {
            let Some(mut text) = world.get::<UiText>(entity).cloned() else { return };
            if picker == "UiAlignHPickBtn" {
                text.h_align = [UiTextAlignH::Left, UiTextAlignH::Center, UiTextAlignH::Right][index.unwrap_or(0).min(2)];
            } else {
                text.v_align = [UiTextAlignV::Top, UiTextAlignV::Middle, UiTextAlignV::Bottom][index.unwrap_or(0).min(2)];
            }
            Edit::Text(Some(text))
        }
        "UiBtnActionPickBtn" => {
            let Some(mut button) = world.get::<UiButton>(entity).cloned() else { return };
            button.on_click = match index {
                Some(1) => Binding::SetText { target_name: String::new(), template: "{clicks}".into() },
                Some(2) => Binding::ToggleEntityActive { target_name: String::new() },
                Some(3) => Binding::DemoCounterAndSwapSpriteOrder { counter_text_name: String::new(), sprite_entity_name: String::new(), alt_order: 10 },
                Some(4) => Binding::ScriptCallback { fn_name: String::new() },
                _ => Binding::None,
            };
            Edit::Button(Some(button))
        }
        "SpriteAssetPickBtn" | "UiImgSpritePickBtn" => {
            let (guid, path) = if let Some(entry) = index.and_then(|i| state.asset_index.get(i)) {
                let path = state.rel_path(&entry.path);
                match AssetMeta::load_or_create(&entry.path, &path, ImporterKind::Sprite) {
                    Ok(meta) => (Some(meta.guid), path),
                    Err(err) => { state.log("ERR", format!("Sprite metadata: {err}")); return; }
                }
            } else { (None, String::new()) };
            if picker == "SpriteAssetPickBtn" {
                let Some(mut sprite) = world.get::<SpriteRenderer>(entity).cloned() else { return };
                (sprite.sprite_guid, sprite.sprite_path) = (guid, path);
                Edit::Sprite(Some(sprite))
            } else {
                let Some(mut image) = world.get::<UiImage>(entity).cloned() else { return };
                (image.sprite_guid, image.sprite_path) = (guid, path);
                Edit::Image(Some(image))
            }
        }
        _ => return,
    };
    edit_components(state, app, entity, "Edit 2D Component", [edit]);
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App) {
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    state.canvas_replace_draft = false;
    if crate::sprite_importer::commit_field(state, &field) { return; }
    let Some(entity) = state.inspected_entity() else { return };
    if let Some((old, edit)) = field_edit(&app.world, entity, &field, Some(&state.numeric_draft))
        && old != state.numeric_draft
    {
        edit_components(state, app, entity, "Edit 2D Component", [edit]);
    }
}

fn field_edit(world: &World, entity: Entity, field: &str, draft: Option<&str>) -> Option<(String, Edit)> {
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
        "CanvasSortOrder" => {
            let mut v = *world.get::<UiCanvas>(entity)?;
            (integer(&mut v.sorting_order, draft)?, Edit::Canvas(Some(v)))
        }
        "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor" => {
            let mut v = *world.get::<CanvasScaler>(entity)?;
            let old = match field {
                "CanvasMatch" => float(&mut v.match_width_or_height, draft, 0.0..=1.0),
                "CanvasFactor" => float(&mut v.scale_factor, draft, 0.01..=100.0),
                _ => float(&mut v.reference_resolution[axis], draft, 1.0..=16384.0),
            }?;
            (old, Edit::Scaler(Some(v)))
        }
        "CamOrthoSize" => {
            let mut v = *world.get::<Camera3D>(entity)?;
            (float(&mut v.orthographic_size, draft, 0.01..=10000.0)?, Edit::Camera(Some(v)))
        }
        "UiImageRadius" => {
            let mut v = world.get::<UiImage>(entity)?.clone();
            (float(&mut v.corner_radius, draft, 0.0..=64.0)?, Edit::Image(Some(v)))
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
        "ActionTarget" | "ActionTemplate" | "ActionCounter" | "ActionSprite" | "ActionOrder" | "ActionScript" => {
            let mut v = world.get::<UiButton>(entity)?.clone();
            let old = match (&mut v.on_click, field) {
                (Binding::SetText { target_name, .. } | Binding::ToggleEntityActive { target_name }, "ActionTarget") => text(target_name, draft),
                (Binding::SetText { template, .. }, "ActionTemplate") => text(template, draft),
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
                "RectPosX" | "RectPosY" => float(&mut r.anchored_position[axis], draft, wide)?,
                "RectWidth" | "RectHeight" => float(&mut r.size_delta[axis], draft, 0.0..=1_000_000.0)?,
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
