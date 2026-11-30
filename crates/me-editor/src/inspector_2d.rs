//! Canvas Inspector controls built from the native editor's existing form widgets.

use crate::canvas_ops::canvas_ancestor;
use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, field_box, fmt_num, picker_field, prop_row, section_body};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_base::SpriteDrawMode;
use me_ecs::Entity;
use me_render::{Camera3D, CameraProjection, SpriteRenderer};
use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const FOLDS: [&str; 8] = ["Fold_Rect", "Fold_Sprite", "Fold_Canvas", "Fold_CanvasScaler", "Fold_UiImage", "Fold_UiText", "Fold_UiButton", "Fold_PixelPerfect2D"];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let world = &app.world;
    if let Some(rect) = world.get::<RectTransform>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[0], "Rect Transform", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        if let Some(canvas) = world.get::<CanvasScaler>(entity).filter(|_| world.get::<UiCanvas>(entity).is_some()) {
            label(tree, body, "RectDriven", "Driven by Canvas & Canvas Scaler", pk::MUTED);
            label(tree, body, "RectReference", &format!("{} × {}", canvas.reference_resolution[0], canvas.reference_resolution[1]), pk::HI);
        } else {
            if canvas_ancestor(world, entity).is_none() {
                label(tree, body, "RectNoCanvas", "UI element has no parent Canvas", pk::WARN);
                action(tree, state, body, "FixOrphanUiBtn", "Move Under Canvas");
            }
            picker(tree, state, body, "RectAnchorPresetBtn", "Anchor Preset", crate::inspector_2d_actions::anchor_name(rect));
            for axis in 0..2 {
                let stretch = rect.anchor_max[axis] > rect.anchor_min[axis];
                let position = rect.anchored_position[axis];
                let size = rect.size_delta[axis];
                let pivot = rect.pivot[axis];
                if stretch {
                    let low = position - pivot * size;
                    let high = -position - (1.0 - pivot) * size;
                    number(tree, state, body, ["RectLeft", "RectBottom"][axis], ["Left", "Bottom"][axis], low);
                    number(tree, state, body, ["RectRight", "RectTop"][axis], ["Right", "Top"][axis], high);
                } else {
                    number(tree, state, body, ["RectPosX", "RectPosY"][axis], ["Pos X", "Pos Y"][axis], position);
                    number(tree, state, body, ["RectWidth", "RectHeight"][axis], ["Width", "Height"][axis], size);
                }
            }
            pair(tree, state, body, ["AnchorMinX", "AnchorMinY"], "Anchor Min", rect.anchor_min);
            pair(tree, state, body, ["AnchorMaxX", "AnchorMaxY"], "Anchor Max", rect.anchor_max);
            pair(tree, state, body, ["PivotX", "PivotY"], "Pivot", rect.pivot);
        }
    }
    if let Some(sprite) = world.get::<SpriteRenderer>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[1], "Sprite Renderer", ic::IMAGE, pk::IC_IMAGE)
    {
        checkbox_row(tree, body, "SpriteEnableToggle", "Enabled", sprite.enabled);
        let row = sprite_picker(tree, state, body, "SpriteAssetPickBtn", "Sprite", (sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id));
        action(tree, state, row, "SpritePingAssetBtn", "Locate");
        swatch(tree, state, body, "OpenColor_Sprite", "Color", sprite.color);
        checkbox_row(tree, body, "SpriteFlipXToggle", "Flip X", sprite.flip_x);
        checkbox_row(tree, body, "SpriteFlipYToggle", "Flip Y", sprite.flip_y);
        picker(tree, state, body, "SortingLayerPickBtn", "Sorting Layer", &sprite.sorting_layer);
        let row = field(tree, state, body, "OrderInLayer", "Order in Layer", &sprite.order_in_layer.to_string(), 24.0);
        action(tree, state, row, "OrderDecBtn", "−");
        action(tree, state, row, "OrderIncBtn", "+");
        picker(tree, state, body, "SpriteDrawModePickBtn", "Draw Mode", &format!("{:?}", sprite.draw_mode));
        if sprite.draw_mode != SpriteDrawMode::Simple {
            let [x, y] = sprite.size.map_or([String::new(), String::new()], |size| size.map(fmt_num));
            field(tree, state, body, "SpriteSizeX", "Size X (u)", &x, 24.0);
            field(tree, state, body, "SpriteSizeY", "Size Y (u)", &y, 24.0);
            action(tree, state, body, "SpriteSizeNaturalBtn", "Use Natural Size");
        }
    }
    if let Some(canvas) = world.get::<UiCanvas>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[2], "Canvas", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        label(tree, body, "CanvasMode", "Screen Space - Overlay", pk::HI);
        checkbox_row(tree, body, "CanvasPixelPerfectToggle", "Pixel Perfect", canvas.pixel_perfect);
        field(tree, state, body, "CanvasSortOrder", "Sort Order", &canvas.sorting_order.to_string(), 24.0);
    }
    if let Some(scaler) = world.get::<CanvasScaler>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[3], "Canvas Scaler", ic::SCALING, pk::IC_CANVAS)
    {
        let mode = if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize { "Scale With Screen Size" } else { "Constant Pixel Size" };
        picker(tree, state, body, "CanvasScaleModePickBtn", "UI Scale Mode", mode);
        if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize {
            pair(tree, state, body, ["RefResX", "RefResY"], "Ref Resolution", scaler.reference_resolution);
            number(tree, state, body, "CanvasMatch", "Match W ↔ H", scaler.match_width_or_height);
        } else {
            number(tree, state, body, "CanvasFactor", "Scale Factor", scaler.scale_factor);
        }
    }
    if let Some(image) = world.get::<UiImage>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[4], "UI Image", ic::IMAGE, pk::IC_UI_WIDGET)
    {
        let row = sprite_picker(tree, state, body, "UiImgSpritePickBtn", "Source Image", (image.sprite_guid, &image.sprite_path, image.sprite_slice_id));
        action(tree, state, row, "UiImgPingAssetBtn", "Locate");
        picker(tree, state, body, "UiImgDrawModePickBtn", "Draw Mode", &format!("{:?}", image.draw_mode));
        swatch(tree, state, body, "OpenColor_UiImage", "Color", image.color);
        number(tree, state, body, "UiImageRadius", "Corner Radius", image.corner_radius);
        if image.draw_mode == SpriteDrawMode::Simple && (image.sprite_guid.is_some() || !image.sprite_path.is_empty()) {
            checkbox_row(tree, body, "UiImgPreserveAspectToggle", "Preserve Aspect", image.preserve_aspect);
        }
        checkbox_row(tree, body, "UiImgRaycastToggle", "Raycast Target", image.raycast_target);
        checkbox_row(tree, body, "UiImgClipToggle", "Clip Children", image.clip_children);
    }
    if let Some(value) = world.get::<UiText>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[5], "UI Text", ic::FILE_TEXT, pk::IC_UI_WIDGET)
    {
        field(tree, state, body, "UiText", "Text", &value.text, 54.0);
        number(tree, state, body, "UiFontSize", "Font Size", value.font_size);
        number(tree, state, body, "UiLineHeight", "Line Height", value.line_height_scale);
        swatch(tree, state, body, "OpenColor_UiText", "Color", value.color);
        picker(tree, state, body, "UiAlignHPickBtn", "Horizontal", &format!("{:?}", value.h_align));
        picker(tree, state, body, "UiAlignVPickBtn", "Vertical", &format!("{:?}", value.v_align));
        checkbox_row(tree, body, "UiTextWrapToggle", "Word Wrap", value.wrap);
        checkbox_row(tree, body, "UiTextRaycastToggle", "Raycast Target", value.raycast_target);
    }
    if let Some(button) = world.get::<UiButton>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[6], "UI Button", ic::MOUSE_POINTER_2, pk::PINK)
    {
        checkbox_row(tree, body, "UiBtnInteractableToggle", "Interactable", button.interactable);
        for (id, name, rgba) in [
            ("OpenColor_BtnNormal", "Normal", button.normal_color), ("OpenColor_BtnHover", "Hovered", button.hovered_color),
            ("OpenColor_BtnPress", "Pressed", button.pressed_color), ("OpenColor_BtnDisabled", "Disabled", button.disabled_color),
        ] { swatch(tree, state, body, id, name, rgba); }
        let name = crate::inspector_2d_actions::binding_name(&button.on_click);
        picker(tree, state, body, "UiBtnActionPickBtn", "On Click ()", name);
        match &button.on_click {
            ButtonClickBinding::SetText { target_name, template } => {
                field(tree, state, body, "ActionTarget", "Target Entity", target_name, 24.0);
                field(tree, state, body, "ActionTemplate", "Text Template", template, 24.0);
            }
            ButtonClickBinding::ToggleEntityActive { target_name } => { field(tree, state, body, "ActionTarget", "Target Entity", target_name, 24.0); }
            ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } => {
                field(tree, state, body, "ActionCounter", "Counter Text", counter_text_name, 24.0);
                field(tree, state, body, "ActionSprite", "Target Sprite", sprite_entity_name, 24.0);
                field(tree, state, body, "ActionOrder", "Alt Order", &alt_order.to_string(), 24.0);
            }
            ButtonClickBinding::ScriptCallback { fn_name } => { field(tree, state, body, "ActionScript", "JS Function", fn_name, 24.0); }
            ButtonClickBinding::None => {}
        }
    }
}

pub(crate) fn camera_fields(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, camera: &Camera3D, entity: Entity) {
    picker(tree, state, body, "CamProjPickBtn", "Projection", &format!("{:?}", camera.projection));
    let clear = match camera.clear_flags { me_render::CameraClearFlags::SolidColor => "Solid Color", _ => "Skybox" };
    picker(tree, state, body, "CamClearFlagsPickBtn", "Clear Flags", clear);
    if camera.projection == CameraProjection::Orthographic {
        number(tree, state, body, "CamOrthoSize", "Size", camera.orthographic_size);
    }
    if camera.projection == CameraProjection::Orthographic || camera.pixel_perfect_2d.is_some() {
        let open = !state.canvas_fields_folded.contains(FOLDS[7]);
        let header = kit::text_btn(tree, state, FOLDS[7], Some(if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), "Pixel Perfect 2D", false, 24.0, true, false, pk::HI);
        tree.add_child(body, header);
        if !open { return; }
        checkbox_row(tree, body, "CamPixelPerfectToggle", "Enable", camera.pixel_perfect_2d.is_some());
        if let Some(settings) = camera.pixel_perfect_2d {
            for (id, title, value) in [
                ("CamPixelRefX", "Ref Width (px)", settings.reference_resolution[0]),
                ("CamPixelRefY", "Ref Height (px)", settings.reference_resolution[1]),
                ("CamPixelPpu", "Assets PPU", settings.assets_pixels_per_unit),
            ] { field(tree, state, body, id, title, &value.to_string(), 24.0); }
            let scene = app.world.resource::<me_render::ExtractedScene>();
            let status = if scene.active_camera != Some(entity) { "Selected camera is not the active Game camera" } else {
                match scene.pixel_perfect_layout(settings.reference_resolution, 4096) {
                    Ok(Some(_)) => "Active · orthographic size follows reference resolution",
                    Ok(None) => "Waiting for active Game viewport",
                    Err(reason) => reason,
                }
            };
            label(tree, body, "CamPixelStatus", status, pk::MUTED);
            let [w, h] = settings.reference_resolution.map(|n| n as f32 / settings.assets_pixels_per_unit.max(1) as f32);
            label(tree, body, "CamPixelSize", &format!("View size {} × {} u", fmt_num(w), fmt_num(h)), pk::MUTED);
        }
    }
}

fn section(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &'static str, title: &str, icon: char, color: [f32; 4]) -> Option<UiNodeId> {
    let open = !state.canvas_fields_folded.contains(id);
    component_header(tree, state, parent, id, Some((icon, color)), title, open, None);
    open.then(|| {
        let body = section_body(tree, &format!("{id}Body"));
        tree.add_child(parent, body);
        body
    })
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let node = kit::text(tree, id, value, 11.0, color, FontKind::Sans, None);
    tree.add_child(parent, node);
}

pub(crate) fn action(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str) {
    let field = kit::text_btn(tree, state, id, None, value, false, 24.0, false, false, pk::TEXT);
    tree.add_child(parent, field);
}

fn swatch(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, color: [f32; 4]) {
    let row = prop_row(tree, parent, &format!("{id}Row"), title);
    let field = color_swatch_btn(tree, state, id, color);
    tree.add_child(row, field);
}

pub(crate) fn picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str) -> UiNodeId {
    let row = prop_row(tree, parent, &format!("{id}Row"), title);
    let field = picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id));
    tree.add_child(row, field);
    row
}

pub(crate) fn number(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, v: f32) {
    field(tree, state, parent, id, title, &fmt_num(v), 24.0);
}

pub(crate) fn pair(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ids: [&str; 2], title: &str, values: [f32; 2]) {
    let row = prop_row(tree, parent, &format!("{}Row", ids[0]), title);
    for (id, value) in ids.into_iter().zip(values) { field_in_row(tree, state, row, id, &fmt_num(value), 24.0); }
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str, height: f32) -> UiNodeId {
    let row = prop_row(tree, parent, &format!("{id}Row"), title);
    if height > 24.0 { tree.set_style(row, UiStyle { height: Some(height), ..tree.get(row).unwrap().style }); }
    field_in_row(tree, state, row, id, value, height);
    row
}

fn field_in_row(tree: &mut UiTree, state: &EditorState, row: UiNodeId, field: &str, value: &str, height: f32) {
    let id = format!("CanvasEdit_{field}");
    let button = field_box(tree, &id, state.hovered == id);
    let style = UiStyle { height: Some(height), ..tree.get(button).unwrap().style };
    tree.set_style(button, style);
    let node = if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) {
        tree.set_style(button, UiStyle { border_color: pk::PINK, ..style });
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput {
            value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone(),
        }, UiStyle { flex_grow: 1.0, height: Some(height), text_color: pk::HI, font_size: 12.0, ..Default::default() })
    } else {
        kit::text_grow(tree, format!("{id}::value"), value, 12.0, pk::HI, FontKind::Sans)
    };
    tree.add_child(button, node);
    tree.add_child(row, button);
}

fn sprite_picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, (guid, path, slice_id): (Option<me_base::AssetGuid>, &str, u32)) -> UiNodeId {
    if guid.is_none() && path.is_empty() { return picker(tree, state, parent, id, title, "None (Solid Quad)"); }
    if let Some(source) = crate::canvas_preview::sprite_preview_source_slice(state, guid, path, slice_id) {
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        if slice_id == 0 { return picker(tree, state, parent, id, title, &name); }
        if let Some(slice) = crate::canvas_preview::asset_meta(&source).and_then(|meta| meta.sprite.slices.into_iter().find(|slice| slice.id == slice_id)) {
            return picker(tree, state, parent, id, title, &format!("{name} / {} #{}", slice.name, slice.id));
        }
    }
    let row = prop_row(tree, parent, &format!("{id}Row"), title);
    let reference = crate::canvas_preview::sprite_reference_label(guid, path);
    let name = std::path::Path::new(&reference).file_name().unwrap_or_default().to_string_lossy();
    let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let error = if slice_id == 0 { format!("Missing ({name})") } else { format!("Missing Slice #{slice_id} ({name})") };
    let field = picker_field(tree, state, id, Some((ic::CIRCLE_X, pk::ERR)), &error, open);
    let style = tree.get(field).unwrap().style;
    tree.set_style(field, UiStyle { border_color: pk::ERR, ..style });
    tree.add_child(row, field);
    row
}
