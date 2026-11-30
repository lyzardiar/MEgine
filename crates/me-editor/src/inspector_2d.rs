//! Canvas Inspector controls built from the native editor's existing form widgets.

use crate::canvas_ops::canvas_ancestor;
use crate::game_input::{GamePixelStatus, game_viewport_dimensions, game_view, pixel_crop};
use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, field_box, fmt_num, picker_field, prop_row, section_body};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_base::sprite_geometry::{MAX_SPRITE_QUADS, SpriteGeometryDiagnostics};
use me_base::{AssetGuid, SpriteDrawMode};
use me_ecs::{Entity, ParentEntity, World, WorldTransform};
use me_render::{Camera3D, CameraProjection, ExtractedScene, SpriteRenderer, SpriteTexture};
use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use me_ui::icons::lucide as ic;
use me_ui::rect_layout::{CanvasRect, CanvasViewport};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) const FOLDS: [&str; 8] = ["Fold_Rect", "Fold_Sprite", "Fold_Canvas", "Fold_CanvasScaler", "Fold_UiImage", "Fold_UiText", "Fold_UiButton", "Fold_PixelPerfect2D"];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let world = &app.world;
    if let Some(rect) = world.get::<RectTransform>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[0], "Rect Transform", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        if let Some(&canvas) = world.get::<UiCanvas>(entity) {
            crate::canvas_binding_ui::build_rect(tree, app, state, body, entity, canvas, *rect);
        } else {
            if canvas_ancestor(world, entity).is_none() {
                label(tree, body, "RectNoCanvas", "UI element has no parent Canvas", pk::WARN);
                action(tree, state, body, "FixOrphanUiBtn", "Move Under Canvas");
            }
            anchor_preset_button(tree, state, body, rect);
            for axis in 0..2 {
                let fields = tree.spawn(["RectHorizontalFields", "RectVerticalFields"][axis], WidgetKind::Panel, UiStyle { gap: 5.0, flex_shrink: 0.0, ..Default::default() });
                tree.add_child(body, fields);
                let stretch = rect.anchor_max[axis] > rect.anchor_min[axis];
                let position = rect.anchored_position[axis];
                let size = rect.size_delta[axis];
                let pivot = rect.pivot[axis];
                if stretch {
                    let low = position - pivot * size;
                    let high = -position - (1.0 - pivot) * size;
                    number(tree, state, fields, ["RectLeft", "RectBottom"][axis], ["Left", "Bottom"][axis], low);
                    number(tree, state, fields, ["RectRight", "RectTop"][axis], ["Right", "Top"][axis], high);
                } else {
                    number(tree, state, fields, ["RectPosX", "RectPosY"][axis], ["Pos X", "Pos Y"][axis], position);
                    number(tree, state, fields, ["RectWidth", "RectHeight"][axis], ["Width", "Height"][axis], size);
                }
            }
            pair(tree, state, body, ["AnchorMinX", "AnchorMinY"], "Anchor Min", rect.anchor_min);
            pair(tree, state, body, ["AnchorMaxX", "AnchorMaxY"], "Anchor Max", rect.anchor_max);
            pair(tree, state, body, ["PivotX", "PivotY"], "Pivot", rect.pivot);
            let continuous = rect.rotation_degrees.rem_euclid(90.0) != 0.0 && canvas_ancestor(world, entity).and_then(|root| world.get::<UiCanvas>(root))
                .is_some_and(|canvas| canvas.pixel_perfect && canvas.render_mode != me_scene::CanvasRenderMode::WorldSpace);
            crate::canvas_binding_ui::rotation(tree, state, body, *rect, continuous);
        }
    } else if let Some(root) = canvas_ancestor(world, entity) && root != entity && world.get::<RectTransform>(entity).is_none() {
        label(tree, parent, "CanvasPassThrough::label", "Pass-through UI container", pk::MUTED);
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
        crate::canvas_binding_ui::build_canvas(tree, app, state, body, entity, *canvas);
        if canvas.render_mode != me_scene::CanvasRenderMode::WorldSpace {
            checkbox_row(tree, body, "CanvasPixelPerfectToggle", "Pixel Perfect", canvas.pixel_perfect);
        }
        field(tree, state, body, "CanvasSortOrder", "Sort Order", &canvas.sorting_order.to_string(), 24.0);
    }
    if let Some(scaler) = world.get::<CanvasScaler>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[3], "Canvas Scaler", ic::SCALING, pk::IC_CANVAS)
    {
        if world.get::<UiCanvas>(entity).is_some_and(|c| c.render_mode == me_scene::CanvasRenderMode::WorldSpace) {
            label(tree, body, "CanvasScalerIgnored::label", "Ignored in World Space", pk::MUTED);
        } else {
        let mode = if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize { "Scale With Screen Size" } else { "Constant Pixel Size" };
        picker(tree, state, body, "CanvasScaleModePickBtn", "UI Scale Mode", mode);
        if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize {
            pair(tree, state, body, ["RefResX", "RefResY"], "Ref Resolution", scaler.reference_resolution);
            number(tree, state, body, "CanvasMatch", "Match W ↔ H", scaler.match_width_or_height);
        } else {
            number(tree, state, body, "CanvasFactor", "Scale Factor", scaler.scale_factor);
        }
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

fn anchor_preset_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, rect: &RectTransform) {
    let id = "RectAnchorPresetBtn";
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(54.0), padding: 7.0, gap: 8.0, align_items: Some(Align::Center), flex_shrink: 0.0,
        fill_color: if state.hovered == id || state.open_menu == OpenMenu::AnchorPreset { pk::HOVER } else { pk::INPUT },
        border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 4.0, ..Default::default()
    });
    let preview = anchor_preview(tree, id, rect.anchor_min, rect.anchor_max, Some(rect.pivot), [40.0, 36.0]);
    let text = kit::text_grow(tree, format!("{id}::label"), crate::inspector_2d_actions::anchor_name(rect), 12.0, pk::HI, FontKind::Sans);
    let arrow = kit::icon(tree, format!("{id}::chevron"), ic::CHEVRON_DOWN, 11.0, pk::MUTED);
    for child in [preview, text, arrow] { tree.add_child(button, child); }
    tree.add_child(parent, button);
}

pub(crate) fn attach_anchor_presets(tree: &mut UiTree, root: UiNodeId, state: &EditorState, rect: &RectTransform, anchor: UiRect, [win_w, win_h]: [f32; 2]) {
    const WIDTH: f32 = 258.0;
    const HEIGHT: f32 = 230.0;
    let x = (anchor.x + anchor.width - WIDTH).max(4.0).min((win_w - WIDTH - 4.0).max(4.0));
    let below = anchor.y + anchor.height + 3.0;
    let y = if below + HEIGHT <= win_h - 4.0 { below } else { (anchor.y - HEIGHT - 3.0).max(4.0) };
    let popover = tree.spawn("RectAnchorPresetPopover", WidgetKind::Panel, UiStyle {
        width: Some(WIDTH), height: Some(HEIGHT), padding: 8.0, gap: 4.0, clip_children: true, popup: true,
        absolute_pos: Some([x, y]), fill_color: pk::POPOVER, shadow_blur: 18.0, ..Default::default()
    });
    label(tree, popover, "RectAnchorPresetPopover::shift", "Shift  Set pivot to anchor", pk::HI);
    label(tree, popover, "RectAnchorPresetPopover::alt", "Alt  Align and reset offsets", pk::HI);
    // Stretch presets sit beside the center preset, leaving the top and bottom rows spatially aligned.
    for (row_index, indices) in [[0, 1, 2], [7, 3, 8], [4, 5, 6]].into_iter().enumerate() {
        let row = kit::row(tree, format!("RectAnchorPresetPopover::row_{row_index}"), 54.0, 4.0, [0.0, 0.0]);
        for index in indices {
            let (name, min, max) = crate::inspector_2d_actions::ANCHORS[index];
            let id = format!("CanvasPick_RectAnchorPresetBtn_{index}");
            let active = min == rect.anchor_min && max == rect.anchor_max;
            let tile = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                width: Some(76.0), height: Some(54.0), gap: 3.0, padding: 4.0, flex_shrink: 0.0,
                align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 4.0,
                fill_color: if active || state.hovered == id { pk::HOVER } else { pk::INPUT },
                border_width: 1.0, border_color: if active { pk::IC_CANVAS } else { pk::INPUT_BORDER }, ..Default::default()
            });
            let preview = anchor_preview(tree, &id, min, max, None, [30.0, 23.0]);
            let title = kit::text(tree, format!("{id}::label"), if index == 7 { "Stretch Top" } else { name }, 10.0, pk::HI, FontKind::Sans, Some(68.0));
            tree.set_style(title, UiStyle { text_align: TextAlign::Center, ..tree.get(title).unwrap().style });
            tree.add_child(tile, preview);
            tree.add_child(tile, title);
            tree.add_child(row, tile);
        }
        tree.add_child(popover, row);
    }
    tree.add_child(root, popover);
}

fn anchor_preview(tree: &mut UiTree, id: &str, min: [f32; 2], max: [f32; 2], pivot: Option<[f32; 2]>, [width, height]: [f32; 2]) -> UiNodeId {
    let preview = tree.spawn(format!("{id}::preview"), WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, border_width: 1.0, border_color: pk::INPUT_BORDER,
        corner_radius: 2.0, ..Default::default()
    });
    let pixel = |[x, y]: [f32; 2]| [4.0 + x.clamp(0.0, 1.0) * (width - 8.0), 4.0 + (1.0 - y.clamp(0.0, 1.0)) * (height - 8.0)];
    let [x0, y1] = pixel(min);
    let [x1, y0] = pixel(max);
    let [w, h] = [(x1 - x0).max(4.0), (y1 - y0).max(4.0)];
    let marker = tree.spawn(format!("{id}::anchors"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([(x0 + x1 - w) * 0.5, (y0 + y1 - h) * 0.5]), width: Some(w), height: Some(h), corner_radius: 1.0,
        border_width: 1.0, border_color: pk::IC_CANVAS,
        fill_color: if min == max { pk::IC_CANVAS } else { pk::CLEAR }, ..Default::default()
    });
    tree.add_child(preview, marker);
    if let Some(pivot) = pivot {
        let [x, y] = pixel(pivot);
        let point = tree.spawn(format!("{id}::pivot"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x - 1.5, y - 1.5]), width: Some(3.0), height: Some(3.0), corner_radius: 1.0, fill_color: pk::RECT_OUTLINE, ..Default::default()
        });
        tree.add_child(preview, point);
    }
    preview
}

pub(crate) fn finalize_rect_clamp(tree: &mut UiTree, app: &App, state: &EditorState) -> bool {
    let Some(entity) = state.inspected_entity() else { return false };
    let Some(rect) = app.world.get::<RectTransform>(entity).copied() else { return false };
    let [Some(horizontal), Some(vertical)] = [node_named(tree, "RectHorizontalFields"), node_named(tree, "RectVerticalFields")] else { return false };

    let find_rect = |id| crate::workspace::find_rect(tree, id);
    let viewport = if let Some(scene) = find_rect("scene_view").filter(|_| state.scene_is_2d) {
        crate::rect_tool::scene_canvas_viewport(state, scene, crate::viewport_dimensions(&app.world, [scene.width, scene.height])).1
    } else if let Some(game) = find_rect("game_view") {
        let size = [game.width, game.height];
        let target = crate::game_input::game_viewport_dimensions(&app.world, size);
        crate::game_input::game_canvas_viewport(&app.world, size, target)
    } else {
        CanvasViewport::from_target(1920, 1080, 1.0)
    };
    let parent = inspector_parent_rect(&app.world, entity, viewport);
    let raw_size = parent.map_or(rect.size_delta, |parent| me_ui_bridge::rect_spec(&rect).unclamped_size(parent));
    let mut changed = false;
    for (axis, body) in [horizontal, vertical].into_iter().enumerate() {
        let stretch = rect.anchor_max[axis] > rect.anchor_min[axis];
        if raw_size[axis] > 0.0 || (stretch && parent.is_none()) { continue; }
        let fields = match (axis, stretch) {
            (0, false) => [Some("CanvasEdit_RectWidth"), None], (1, false) => [Some("CanvasEdit_RectHeight"), None],
            (0, true) => [Some("CanvasEdit_RectLeft"), Some("CanvasEdit_RectRight")], _ => [Some("CanvasEdit_RectBottom"), Some("CanvasEdit_RectTop")],
        };
        for name in fields.into_iter().flatten() {
            if let Some(field) = node_named(tree, name) {
                tree.set_style(field, UiStyle { border_color: pk::WARN, ..tree.get(field).unwrap().style });
            }
        }
        label(tree, body, ["RectClampedWidth", "RectClampedHeight"][axis], ["Width · Clamped to 0", "Height · Clamped to 0"][axis], pk::WARN);
        changed = true;
    }
    changed
}

fn node_named(tree: &UiTree, name: &str) -> Option<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id)
}

fn inspector_parent_rect(world: &World, entity: Entity, viewport: CanvasViewport) -> Option<CanvasRect> {
    let canvas = canvas_ancestor(world, entity)?;
    let mut ancestors = Vec::new();
    let mut current = world.get::<ParentEntity>(entity)?.0;
    while current != canvas {
        if let Some(rect) = world.get::<RectTransform>(current) { ancestors.push(rect); }
        current = world.get::<ParentEntity>(current)?.0;
    }
    let root = me_ui_bridge::canvas_layout(world, canvas, viewport).root();
    Some(ancestors.into_iter().rev().fold(root, |parent, rect| me_ui_bridge::rect_spec(rect).solve(parent)))
}

pub(crate) fn camera_fields(tree: &mut UiTree, state: &EditorState, body: UiNodeId, camera: &Camera3D, logical_width: f32) {
    picker(tree, state, body, "CamProjPickBtn", "Projection", &format!("{:?}", camera.projection));
    let clear = match camera.clear_flags { me_render::CameraClearFlags::SolidColor => "Solid Color", _ => "Skybox" };
    picker(tree, state, body, "CamClearFlagsPickBtn", "Clear Flags", clear);
    if camera.projection == CameraProjection::Orthographic {
        let size = tree.spawn("CamSizeReadout", WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(body, size);
    }
    if camera.projection == CameraProjection::Orthographic || camera.pixel_perfect_2d.is_some() {
        let open = !state.canvas_fields_folded.contains(FOLDS[7]);
        let separator = kit::hline(tree, "CamPixelPerfect::line");
        tree.add_child(body, separator);
        let header = kit::text_btn(tree, state, FOLDS[7], Some(if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), "Pixel Perfect 2D", false, 28.0, true, false, pk::HI);
        tree.add_child(body, header);
        if !open { return; }
        checkbox_row(tree, body, "CamPixelPerfectToggle", "Enable", camera.pixel_perfect_2d.is_some());
        if let Some(settings) = camera.pixel_perfect_2d {
            label(tree, body, "CamPixelReference::label", "Reference Resolution", pk::TEXT);
            let axes = [("CamPixelRefX", "Width", settings.reference_resolution[0]), ("CamPixelRefY", "Height", settings.reference_resolution[1])];
            if logical_width < 260.0 {
                for (id, axis, value) in axes {
                    let title = format!("{axis} (px)");
                    label(tree, body, &format!("{id}::label"), &title, pk::TEXT);
                    let row = kit::row(tree, format!("{id}Row"), 24.0, 4.0, [0.0; 2]);
                    field_in_row(tree, state, row, id, &value.to_string(), 24.0);
                    tree.add_child(body, row);
                }
            } else {
                let row = kit::row(tree, "CamPixelReferenceRow", 24.0, 5.0, [0.0; 2]);
                for ((id, _, value), axis) in axes.into_iter().zip(["W", "H"]) {
                    label(tree, row, &format!("{id}::label"), axis, pk::TEXT);
                    field_in_row(tree, state, row, id, &value.to_string(), 24.0);
                }
                label(tree, row, "CamPixelReference::unit", "px", pk::MUTED);
                tree.add_child(body, row);
            }
            field(tree, state, body, "CamPixelPpu", "Assets PPU", &settings.assets_pixels_per_unit.to_string(), 24.0);
            let details = tree.spawn("CamPixelDetails", WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(body, details);
        }
    }
}

pub(crate) fn finalize_draw_status(tree: &mut UiTree, app: &mut App, state: &EditorState, slot: Option<UiRect>, pixel: GamePixelStatus) -> bool {
    let Some(entity) = state.inspected_entity() else { return false };
    let mut changed = false;
    if let Some(camera) = app.world.get::<Camera3D>(entity) {
        changed |= finalize_camera(tree, state, entity, camera, app.world.resource::<ExtractedScene>().active_camera, pixel);
    }
    if let Some(body) = node_named(tree, "Fold_SpriteBody")
        && let Some(sprite) = app.world.get::<SpriteRenderer>(entity)
        && (sprite.draw_mode != SpriteDrawMode::Simple || matches!(pixel, GamePixelStatus::Active(_)))
        && let Some(texture) = draw_texture(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)
    {
        let geometry = texture.world_geometry_diagnostics(sprite.draw_mode, sprite.size);
        changed |= draw_mode_hint(tree, body, "SpriteDrawHint", sprite.draw_mode, geometry);
        if matches!(pixel, GamePixelStatus::Active(_))
            && let Some(settings) = app.world.resource::<ExtractedScene>().camera.pixel_perfect_2d
            && let Some(model) = app.world.get::<WorldTransform>(entity)
        {
            let alignment = texture.pixel_alignment(model.to_mat4(), settings.assets_pixels_per_unit);
            if !alignment.ppu_matches {
                let reason = format!("Sprite PPU {} differs from Camera Assets PPU {}.", fmt_num(texture.pixels_per_unit), settings.assets_pixels_per_unit);
                status_line(tree, body, "SpritePixelPPU", &reason, pk::WARN);
                changed = true;
            }
            if !alignment.nearest {
                status_line(tree, body, "SpritePixelFilter", "Linear filtering prevents pixel alignment. Use Nearest.", pk::WARN);
                changed = true;
            }
            if !alignment.world_axes_aligned {
                status_line(tree, body, "SpritePixelTransform", "World XY axes need unit scale and alignment to +X/+Y for pixel snapping.", pk::WARN);
                changed = true;
            }
        }
    }
    if let Some(body) = node_named(tree, "Fold_UiImageBody")
        && let Some(image) = app.world.get::<UiImage>(entity)
        && image.draw_mode != SpriteDrawMode::Simple
        && let Some(texture) = draw_texture(state, image.sprite_guid, &image.sprite_path, image.sprite_slice_id)
    {
        let mode = image.draw_mode;
        let diagnostics = slot.and_then(|slot| {
            let size = game_viewport_dimensions(&app.world, [slot.width, slot.height]);
            if size.contains(&0) { return None; }
            let mut scene = crate::build_viewport_scene(app, state, false, slot.width / slot.height);
            if matches!(pixel, GamePixelStatus::Unavailable(_)) { scene.camera.pixel_perfect_2d = None; }
            let view = game_view(&app.world, slot, size, &scene);
            me_ui_bridge::layout_frame(&mut app.world, view).image_geometry_diagnostics(entity, mode, texture)
        }).unwrap_or(SpriteGeometryDiagnostics { zero_border: texture.border == [0.0; 4], tile_limit: false });
        changed |= draw_mode_hint(tree, body, "ImageDrawHint", mode, diagnostics);
    }
    changed
}

fn finalize_camera(tree: &mut UiTree, state: &EditorState, entity: Entity, camera: &Camera3D, main: Option<Entity>, pixel: GamePixelStatus) -> bool {
    let active = main == Some(entity);
    let layout = match pixel { GamePixelStatus::Active(layout) if active => Some(layout), _ => None };
    let view_size = layout.zip(camera.pixel_perfect_2d).map(|(layout, settings)| layout.reference_resolution.map(|n| n as f32 / settings.assets_pixels_per_unit as f32));
    let size = node_named(tree, "CamSizeReadout");
    if let Some(body) = size {
        if let Some([_, height]) = view_size {
            status_line(tree, body, "CamOrthoDriven", &format!("Size {half} u · Driven by Pixel Perfect 2D", half = height * 0.5), pk::HI);
        } else {
            number(tree, state, body, "CamOrthoSize", "Size", camera.orthographic_size);
        }
    }
    let Some(body) = node_named(tree, "CamPixelDetails") else { return size.is_some() };
    match (active, pixel) {
        (true, GamePixelStatus::Active(layout)) => {
            let [left, top, right, bottom] = pixel_crop(layout);
            let cropped = [left, top, right, bottom] != [0; 4];
            let status = if cropped { "Active · Cropped" } else { "Active" };
            status_line(tree, body, "CamPixelStatus", &format!("{status} · {}×", layout.scale), pk::IC_CANVAS);
            if let Some([w, h]) = view_size {
                status_line(tree, body, "CamPixelSize", &format!("View size {w} × {h} u"), pk::TEXT);
                if cropped {
                    let visible_w = w * layout.output_size()[0].min(layout.world_size[0]) as f32 / layout.world_size[0] as f32;
                    let visible_h = h * layout.output_size()[1].min(layout.world_size[1]) as f32 / layout.world_size[1] as f32;
                    status_line(tree, body, "CamPixelVisible", &format!("Visible in slot {} × {} u", fmt_num(visible_w), fmt_num(visible_h)), pk::TEXT);
                }
            }
        }
        (true, GamePixelStatus::Unavailable(reason)) => { status_line(tree, body, "CamPixelStatus", reason, pk::WARN); }
        (true, _) => { status_line(tree, body, "CamPixelStatus", "Paused · Waiting for a visible Game slot", pk::MUTED); }
        (false, GamePixelStatus::NoCamera) => { status_line(tree, body, "CamPixelStatus", "No active camera in Game", pk::WARN); }
        (false, _) => { status_line(tree, body, "CamPixelStatus", "Non-main camera · Game uses another camera", pk::WARN); }
    }
    true
}

fn draw_texture(state: &EditorState, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> Option<SpriteTexture> {
    let path = crate::canvas_preview::sprite_preview_source_slice(state, guid, path, slice_id)?;
    let (w, h) = image::image_dimensions(&path).ok()?;
    let region = crate::canvas_preview::asset_meta(&path)?.sprite_settings()?.region([w, h], slice_id).ok()?;
    Some(SpriteTexture {
        texture_size: [w, h], rect_px: region.rect_px, pixels_per_unit: region.pixels_per_unit, pivot: region.pivot,
        border: region.border, filter: me_render::sprite_assets::sprite_filter(region.filter_mode), ..Default::default()
    })
}

fn draw_mode_hint(tree: &mut UiTree, body: UiNodeId, id: &str, mode: SpriteDrawMode, geometry: SpriteGeometryDiagnostics) -> bool {
    if mode == SpriteDrawMode::Simple { return false; }
    if geometry.tile_limit {
        let border = if geometry.zero_border { "Zero Border · " } else { "" };
        status_line(tree, body, id, &format!("{border}Using Sliced · Tiled exceeds {MAX_SPRITE_QUADS} quads."), pk::WARN);
    } else if geometry.zero_border {
        let reason = if mode == SpriteDrawMode::Sliced { "Zero Border · Sliced stretches one quad." } else { "Zero Border · Tiled repeats the whole Sprite." };
        status_line(tree, body, id, reason, pk::WARN);
    } else { return false; }
    true
}

fn status_line(tree: &mut UiTree, parent: UiNodeId, name: &str, text: &str, color: [f32; 4]) {
    let node = tree.get(parent).unwrap();
    let [left, _, right, _] = node.style.padding_sides();
    let width = node.computed_rect.width - left - right;
    let warn = color == pk::WARN;
    let caption = kit::wrapped_text(tree, name, text, (width - if warn { 22.0 } else { 0.0 }).max(16.0), color);
    if warn {
        let height = tree.get(caption).unwrap().style.height.unwrap_or(22.0).max(22.0);
        let row = kit::row(tree, format!("{name}::row"), height, 4.0, [0.0; 2]);
        let icon = kit::icon(tree, format!("{name}::warning"), ic::TRIANGLE_ALERT, 12.0, color);
        tree.add_child(row, icon);
        tree.add_child(row, caption);
        tree.add_child(parent, row);
    } else {
        tree.add_child(parent, caption);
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

pub(crate) fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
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
    let row = if matches!(id, "CanvasRenderModePickBtn" | "CanvasScaleModePickBtn") {
        crate::canvas_binding_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else { prop_row(tree, parent, &format!("{id}Row"), title) };
    let field = picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id));
    tree.add_child(row, field);
    row
}

pub(crate) fn number(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, v: f32) {
    field(tree, state, parent, id, title, &fmt_num(v), 24.0);
}

pub(crate) fn pair(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ids: [&str; 2], title: &str, values: [f32; 2]) {
    let name = format!("{}Row", ids[0]);
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    if width < 220.0 && (matches!(ids[0], "RectWidth" | "RefResX") || ids[0] == "PivotX" && title == "World Pivot") {
        for (i, (id, value)) in ids.into_iter().zip(values).enumerate() {
            number(tree, state, parent, id, &format!("{title} {}", ["X", "Y"][i]), value);
        }
        return;
    }
    let row = if width < 226.0 {
        crate::insp_widgets::compact_inspector_section(tree, parent, width);
        let group = tree.spawn(format!("{name}Group"), WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
        let caption = kit::text(tree, format!("{name}::lbl"), title, 12.0, pk::TEXT, FontKind::Sans, None);
        let row = kit::row(tree, name, 24.0, 5.0, [0.0, 0.0]);
        tree.add_child(group, caption);
        tree.add_child(group, row);
        tree.add_child(parent, group);
        row
    } else { prop_row(tree, parent, &name, title) };
    for (id, value) in ids.into_iter().zip(values) { field_in_row(tree, state, row, id, &fmt_num(value), 24.0); }
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str, height: f32) -> UiNodeId {
    let row = if matches!(id, "RectRotZ" | "PlaneDistance" | "WorldPpu" | "RectWidth" | "RectHeight" | "RefResX" | "RefResY" | "CamPixelPpu") {
        crate::canvas_binding_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else { prop_row(tree, parent, &format!("{id}Row"), title) };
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
        let draft = state.numeric_draft.trim();
        let invalid = match field {
            "RectRotZ" => draft.parse::<f32>().ok().is_none_or(|angle| !angle.is_finite()),
            "CamPixelRefX" | "CamPixelRefY" | "CamPixelPpu" => draft.parse::<u32>().ok().is_none_or(|value| !(1..=4096).contains(&value)),
            _ => false,
        };
        tree.set_style(button, UiStyle { border_color: if invalid { pk::ERR } else { pk::PINK }, ..style });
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
