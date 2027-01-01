//! Canvas Inspector controls built from the native editor's existing form widgets.

use crate::canvas_ops::canvas_ancestor;
use crate::game_input::{GamePixelStatus, live_game_pixel_status};
use crate::inspector_2d_actions::{PIXEL_CAMERA_FIELD_ERROR, PIXEL_CAMERA_FIELDS, pixel_camera_value};
use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, field_box, fmt_num, picker_field, prop_row, section_body};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_base::SpriteDrawMode;
use me_ecs::{Entity, ParentEntity, World};
use me_render::{Camera3D, CameraProjection, SpriteRenderer};
use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use me_ui::icons::lucide as ic;
use me_ui::rect_layout::{CanvasRect, CanvasViewport};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) mod inline_sprites;
pub(crate) mod overlays;
pub(crate) mod text_edit;
pub(crate) mod selection;
pub(crate) mod text_overflow;
pub(crate) mod text_style;
pub(crate) mod adaptive;
pub(crate) mod button_scripts;
pub(crate) mod canvas_form;
pub(crate) mod canvas_renderer;
pub(crate) mod raycast_padding;
pub(crate) mod rect_scale;
pub(crate) mod sprite_browser;
#[path = "inspector_sprite_shape_2d.rs"] pub(crate) mod inspector_sprite_shape_2d;

#[path = "inspector_ui_mask.rs"]
pub(crate) mod inspector_ui_mask;
#[path = "inspector_ui_mask_actions.rs"]
pub(crate) mod inspector_ui_mask_actions;
#[path = "inspector_ui_mask_diag.rs"]
pub(crate) mod inspector_ui_mask_diag;

pub(crate) const FOLDS: [&str; 17] = ["Fold_Rect", "Fold_Sprite", "Fold_Canvas", "Fold_CanvasScaler", "Fold_UiImage", "Fold_UiText", "Fold_UiButton", "Fold_PixelPerfect2D", crate::canvas_nav_actions::FOLD, crate::inspector_canvas_group_actions::FOLD, inspector_ui_mask_actions::FOLD, crate::inspector_sprite_mask::FOLD, crate::inspector_raw_image::FOLD, inspector_sprite_shape_2d::FOLD, crate::inspector_sorting_group::FOLD, "Fold_RectAnchors", canvas_renderer::FOLD];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let world = &app.world;
    if (world.get::<RectTransform>(entity).is_some() || world.get::<SpriteRenderer>(entity).is_some())
        && crate::inspector_2d_actions::object_locked(state, world, entity) {
        label(tree, parent, "CanvasHierarchyLock", "This object or its parent is locked in the Hierarchy.", pk::MUTED);
    }
    if crate::timeline_2d_actions::driven(state, world, entity, &crate::timeline_2d_actions::PROPERTIES)
        || crate::timeline_2d_actions::driven(state, world, entity, &[me_anim::anim2d::TrackProperty2D::Generic(me_anim::anim2d::GenericProperty::RectSizeDelta)])
    {
        label(tree, parent, "Anim2dDrivenPreview", "● Driven by Timeline Preview", crate::inspector_anim2d::CYAN);
    }
    if let Some(rect) = world.get::<RectTransform>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[0], "Rect Transform", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        if let Some(&canvas) = world.get::<UiCanvas>(entity) {
            crate::canvas_binding_ui::build_rect(tree, app, state, body, entity, canvas, *rect);
        } else {
            if canvas_ancestor(world, entity).is_none() && world.get::<me_scene::CanvasGroup>(entity).is_none() {
                label(tree, body, "RectNoCanvas", "UI element has no parent Canvas", pk::WARN);
                action(tree, state, body, "FixOrphanUiBtn", "Move Under Canvas");
            }
            if !crate::canvas_layout_ui::build_driven_rect(tree, app, state, body, entity, *rect) {
                build_authored_rect(tree, app, state, body, rect);
            }
            let continuous = rect.rotation_degrees.rem_euclid(90.0) != 0.0 && canvas_ancestor(world, entity).and_then(|root| world.get::<UiCanvas>(root))
                .is_some_and(|canvas| canvas.pixel_perfect && canvas.render_mode != me_scene::CanvasRenderMode::WorldSpace);
            crate::canvas_binding_ui::rotation(tree, state, body, *rect, continuous);
            rect_scale::build(tree, app, state, body, entity);
        }
        crate::canvas_layout_ui::content_fit::diagnostics(tree, app, state, body, entity, true);
    } else if let Some(root) = canvas_ancestor(world, entity) && root != entity && world.get::<RectTransform>(entity).is_none() {
        label(tree, parent, "CanvasPassThrough::label", "Pass-through UI container", pk::MUTED);
    }
    canvas_renderer::build(tree, state, parent, world, entity);
    crate::inspector_canvas_group::build(tree, state, parent, world, entity);
    crate::inspector_canvas_controls::build(tree, app, state, parent, entity);
    if app.world.get::<me_scene::ScrollRect>(entity).is_none() { crate::inspector_virtual_list::build(tree, app, state, parent, entity); }
    crate::inspector_standard_controls::build(tree, app, state, parent, entity);
    crate::inspector_drag_drop::build(tree, app, state, parent, entity);
    overlays::build(tree, app, state, parent, entity);
    crate::inspector_event_trigger::build(tree, app, state, parent, entity);
    crate::canvas_layout_ui::build(tree, app, state, parent, entity);
    if let Some(sprite) = world.get::<SpriteRenderer>(entity)
        && let Some(body) = sprite_section(tree, state, parent, sprite.enabled)
    {
        let row = sprite_picker(tree, state, body, "SpriteAssetPickBtn", "Sprite", (sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id));
        let width = crate::insp_widgets::inspector_available_width(tree, body);
        if width < 350.0 {
            let locate = kit::icon_btn(tree, state, "SpritePingAssetBtn", ic::CROSSHAIR, 24.0, 14.0, false, pk::TEXT);
            tree.get_mut(locate).unwrap().accessible_label = Some("Locate sprite in Project".into());
            tree.add_child(row, locate);
        } else { action(tree, state, row, "SpritePingAssetBtn", "Locate"); }
        swatch(tree, state, body, "OpenColor_Sprite", "Color", sprite.color);
        checkbox_row(tree, body, "SpriteFlipXToggle", "Flip X", sprite.flip_x);
        checkbox_row(tree, body, "SpriteFlipYToggle", "Flip Y", sprite.flip_y);
        let (layer, order) = crate::inspector_sorting_group::renderer_scope(tree, state, body, world, entity, (&sprite.sorting_layer, sprite.order_in_layer), width);
        picker(tree, state, body, "SortingLayerPickBtn", layer, &sprite.sorting_layer);
        let order_controls = 64.0 + kit::text_btn_width("−", false, false).max(20.0) + kit::text_btn_width("+", false, false).max(20.0) + 16.0;
        let (_, row) = crate::insp_widgets::property_rows(tree, body, "OrderInLayerRow", order, order_controls, 5.0);
        field_in_row(tree, state, row, "OrderInLayer", &sprite.order_in_layer.to_string(), 24.0);
        action(tree, state, row, "OrderDecBtn", "−");
        action(tree, state, row, "OrderIncBtn", "+");
        if shared_order_invalid(state) {
            crate::insp_widgets::property_message(tree, body, "OrderInLayerError", "Order in Layer: enter an integer from -2147483648 to 2147483647.", pk::ERR);
        }
        crate::inspector_sprite_mask::interaction(tree, state, body, entity, sprite.mask_interaction);
        crate::inspector_lighting_2d::renderer_mode(tree, app, state, body, entity, sprite);
        if let GamePixelStatus::Active(_) = live_game_pixel_status(world)
            && let Some(settings) = world.resource::<me_render::ExtractedScene>().camera.pixel_perfect_2d
            && let Some(model) = world.get::<me_ecs::WorldTransform>(entity).map(me_ecs::WorldTransform::to_mat4)
            && let Some(meta) = crate::canvas_preview::sprite_preview_source_slice(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)
                .as_deref().and_then(crate::canvas_preview::asset_meta)
            && let Some(reason) = me_render::sprite_pixel_grid_issue([model.x_axis.truncate(), model.y_axis.truncate()], meta.sprite.pixels_per_unit.max(1.0),
                meta.sprite.filter_mode == me_asset::SpriteFilterMode::Nearest, settings.assets_pixels_per_unit)
        {
            let wrap = (crate::insp_widgets::inspector_available_width(tree, body) - 16.0).max(100.0);
            crate::canvas_binding_ui::wrapped_label(tree, body, "SpritePixelGridStatus", reason, pk::WARN, wrap);
        }
        adaptive::build(tree, app, state, body, entity, sprite);
    }
    crate::inspector_sprite_mask::build(tree, app, state, parent, entity);
    inspector_sprite_shape_2d::build(tree, app, state, parent, entity);
    if let Some(canvas) = world.get::<UiCanvas>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[2], "Canvas", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        crate::canvas_binding_ui::build_canvas(tree, app, state, body, entity, *canvas);
        crate::canvas_binding_ui::pixel_perfect(tree, body, *canvas);
        field(tree, state, body, "CanvasSortOrder", "Sort Order", &canvas.sorting_order.to_string(), 24.0);
        crate::canvas_nav_ui::canvas(tree, state, app, body, entity, *canvas);
    }
    if let Some(scaler) = world.get::<CanvasScaler>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[3], "Canvas Scaler", ic::SCALING, pk::IC_CANVAS)
    {
        if world.get::<UiCanvas>(entity).is_some_and(|c| c.render_mode == me_scene::CanvasRenderMode::WorldSpace) {
            label(tree, body, "CanvasScalerIgnored::label", "Ignored in World Space", pk::MUTED);
        } else {
            use crate::inspector_2d_actions::screen_match::{SCALE, MATCH, label};
            picker(tree, state, body, SCALE, "UI Scale Mode", label(SCALE, scaler.scale_mode));
            if scaler.scale_mode == CanvasScaleMode::ConstantPixelSize {
                number(tree, state, body, "CanvasFactor", "Scale Factor", scaler.scale_factor);
            } else {
                pair(tree, state, body, ["RefResX", "RefResY"], "Ref Resolution", scaler.reference_resolution);
                picker(tree, state, body, MATCH, "Screen Match Mode", label(MATCH, scaler.scale_mode));
                if scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize {
                    number(tree, state, body, "CanvasMatch", "Match W ↔ H", scaler.match_width_or_height);
                }
            }
        }
    }
    if let Some(image) = world.get::<UiImage>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[4], "Image", ic::IMAGE, pk::IC_UI_WIDGET)
    {
        if image.has_render_texture() { crate::render_texture_ui::image(tree, app, state, body, entity, image); }
        let preview_amount = crate::timeline_2d_actions::image_fill_amount(state, app, entity);
        let tint = image.linear_gradient.and_then(|_| world.get_resource::<me_ui_bridge::CanvasRuntime>())
            .and_then(|runtime| runtime.effective_image_tint(world, entity)).unwrap_or(image.color);
        let alpha_unavailable = crate::inspector_image_fill::alpha::unavailable(world, entity, image);
        crate::inspector_image_fill::build(tree, app, state, body, entity, image, preview_amount, world.get::<me_scene::UiMask>(entity).is_some_and(|mask| mask.enabled), alpha_unavailable, tint);
        if image.clip_children { clip_hints(tree, body, world, entity); }
        if !image.has_render_texture() { crate::render_texture_ui::image(tree, app, state, body, entity, image); }
        canvas_form::layout_properties(tree, app, state, body, entity, None);
    }
    crate::inspector_raw_image::build(tree, app, state, parent, entity);
    inspector_ui_mask::build(tree, app, state, parent, entity);
    if let Some(value) = world.get::<UiText>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[5], "Text (UI)", ic::FILE_TEXT, pk::IC_UI_WIDGET)
    {
        let outer_width = crate::insp_widgets::inspector_available_width(tree, body);
        crate::insp_widgets::compact_inspector_section(tree, body, outer_width);
        canvas_form::heading(tree, body, "TextInputTitle", "Text Input");
        let role = text_overflow::input_role(world, entity);
        let input_body = matches!(role, Some(text_overflow::InputRole::Body(_)));
        if let Some(text_overflow::InputRole::Body(line)) = role {
            let wrap = if line == me_scene::InputLineType::SingleLine { "Single Line disables wrapping." } else { "Multi Line enables wrapping." };
            let width = crate::sprite_authoring_ui::inner_width(tree, body);
            crate::canvas_binding_ui::wrapped_label(tree, body, "UiTextInputSource",
                &format!("Edit the value and Line Type on Input Field. Text uses a fixed size and left alignment. {wrap}"), pk::MUTED, width);
        } else if crate::localization_ui::literal_visible(state, world, entity, value, tree, body) {
            let text_row = kit::row(tree, "UiTextRow", 72.0, 0.0, [0.0; 2]);
            tree.add_child(body, text_row);
            text_edit::field(tree, state, body, text_row, entity, &value.text, None, 72.0);
            inline_sprites::apply_source_read_only(tree, state, value, text_row);
        }
        canvas_form::heading(tree, body, "TextMainTitle", "Main Settings");
        crate::inspector_font_ui::primary(tree, body, app, state, entity);
        text_style::build(tree, state, world, body, entity, value);
        if !input_body {
            checkbox_row(tree, body, "UiTextAutoSizeToggle", "Auto Size", value.auto_size.enabled);
        }
        if value.auto_size.enabled && !input_body {
            let [min, max] = value.auto_size.bounds();
            number(tree, state, body, "UiAutoSizeMin", "Min Size", min);
            number(tree, state, body, "UiAutoSizeMax", "Max Size", max);
        } else {
            number(tree, state, body, "UiFontSize", "Font Size", value.font_size);
        }
        number(tree, state, body, "UiLineHeight", "Line Height", value.line_height_scale);
        swatch(tree, state, body, "OpenColor_UiText", "Vertex Color", value.color);
        crate::inspector_image_fill::gradient::text::build(tree, state, world, body, entity, value);
        canvas_form::alignment(tree, state, body, value, input_body);
        if !input_body { checkbox_row(tree, body, text_overflow::WRAP, "Word Wrap", value.wrap); }
        text_overflow::build(tree, state, world, body, entity, role);
        let row = crate::insp_widgets::property_rows(tree, body, "UiTextRaycastToggle_Row", "Raycast Target", 20.0, 4.0).1;
        let check = crate::insp_widgets::checkbox_box(tree, text_overflow::RAYCAST, value.raycast_target);
        tree.add_child(row, check);
        raycast_padding::build(tree, state, body, raycast_padding::TEXT, value.raycast_padding);
        if role.is_none() { checkbox_row(tree, body, "UiTextRichToggle", "Rich Text", value.rich_text); }
        let configured = value.inline_sprites_enabled || !value.inline_sprite_bindings.is_empty() || !value.fallback_fonts.is_empty()
            || world.get::<me_scene::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled)
            || crate::font_watcher::backend(app).is_some_and(|backend| !backend.missing_glyphs(app, entity).is_empty());
        let extra = if configured { "Fold_UiTextConfigured" } else { "Fold_UiTextExtra" };
        let open = !state.canvas_fields_folded.contains(extra);
        if canvas_form::fold(tree, state, body, extra, "Extra Settings", open) {
            if !input_body { crate::localization_ui::text_binding(tree, app, state, body, entity); }
            crate::inspector_font_ui::build(tree, body, app, state, entity, outer_width);
            if role.is_none() { inline_sprites::build(tree, app, state, body, entity, value); }
        }
        canvas_form::layout_properties(tree, app, state, body, entity, Some(value));
    }
    crate::inspector_graphic_effects::build(tree, app, state, parent, entity);
    if let Some(button) = world.get::<UiButton>(entity)
        && let Some(body) = section(tree, state, parent, FOLDS[6], "Button", ic::MOUSE_POINTER_2, pk::PINK)
    {
        checkbox_row(tree, body, "UiBtnInteractableToggle", "Interactable", button.interactable);
        let width = crate::insp_widgets::inspector_available_width(tree, parent);
        let form = &mut crate::inspector_canvas_controls::Form { tree, app, state, e: entity, body, width };
        if !crate::inspector_canvas_sprite_swap::build(form, crate::inspector_canvas_sprite_swap::Control::Button) {
            for (id, name, rgba) in [
                ("OpenColor_BtnNormal", "Normal Color", button.normal_color), ("OpenColor_BtnHover", "Highlighted Color", button.hovered_color),
                ("OpenColor_BtnPress", "Pressed Color", button.pressed_color),
                ("OpenColor_BtnFocus", "Selected Color", state.canvas_nav.focus_color.filter(|(owner, _)| *owner == entity).map_or(button.focused_color, |(_, color)| color)),
                ("OpenColor_BtnDisabled", "Disabled Color", button.disabled_color),
            ] { swatch(tree, state, body, id, name, rgba); }
        }
        let scripts = world.get::<me_script::ScriptComponents>(entity).filter(|scripts| !scripts.slots.is_empty());
        if world.get::<me_scene::UiInputField>(entity).is_none() { crate::canvas_nav_ui::implicit(tree, state, body, world, entity); }
        let body = button_event(tree, state, body, Some(&button.on_click), !crate::inspector_2d_actions::object_locked(state, world, entity));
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
            ButtonClickBinding::SetButtonInteractable { target_name, interactable } => {
                field(tree, state, body, "ActionTarget", "Target Entity", target_name, 24.0);
                crate::canvas_nav_ui::toggle(tree, body, "UiBtnActionInteractableToggle", "Set Interactable", *interactable);
            }
            binding @ ButtonClickBinding::SetCanvasGroupState { .. } => crate::inspector_canvas_group::button_binding(tree, state, body, world, entity, binding),
            ButtonClickBinding::ScriptCallback { fn_name } => { field(tree, state, body, "ActionScript", "JS Function", fn_name, 24.0); }
            ButtonClickBinding::None => {}
        }
        if let Some(scripts) = scripts { button_scripts::build(tree, state, body, entity, scripts); }
    }
    crate::inspector_font_ui::build_sources(tree, app, state, parent, entity);
    crate::canvas_nav_ui::navigation(tree, state, app, parent, entity);
}

fn build_authored_rect(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, rect: &RectTransform) {
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let grid = tree.spawn("RectGeometry", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 5.0, flex_shrink: 0.0, align_items: Some(Align::Center), ..Default::default() });
    tree.add_child(body, grid);
    let anchors = selection::shared_anchors(state, app);
    let pivot = selection::rect_value(state, app, |r| r.pivot);
    preset_button(tree, state, grid, anchors, pivot);
    if !selection::enabled(state, app, "RectAnchorPresetBtn") { selection::disable_last(tree, grid); }
    for axis in 0..2 { axis_fields(tree, state, grid, rect, axis, Some(app)); }
    let open = !state.canvas_fields_folded.contains(FOLDS[15]);
    let fold = tree.spawn(FOLDS[15], WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, align_items: Some(Align::Center), gap: 4.0, height: Some(20.0), flex_shrink: 0.0,
        fill_color: if state.hovered == FOLDS[15] { pk::HOVER } else { pk::CLEAR }, ..Default::default()
    });
    let arrow = kit::icon(tree, "Fold_RectAnchors::arrow", if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 11.0, pk::TEXT);
    let caption = kit::text(tree, "Fold_RectAnchors::label", "Anchors", 12.0, pk::TEXT, FontKind::Sans, None);
    let preset = kit::text_grow(tree, "RectAnchorPresetBtn::label", if anchors.is_some() { crate::inspector_2d_actions::anchor_name(rect) } else { "—" }, 11.0, pk::MUTED, FontKind::Sans);
    tree.get_mut(preset).unwrap().style.hit_test_transparent = true;
    for child in [arrow, caption, preset] { tree.add_child(fold, child); }
    tree.add_child(body, fold);
    if open {
        selection::pair(tree, app, state, body, ["AnchorMinX", "AnchorMinY"], "Min", |r| r.anchor_min);
        selection::pair(tree, app, state, body, ["AnchorMaxX", "AnchorMaxY"], "Max", |r| r.anchor_max);
    }
    selection::pair(tree, app, state, body, ["PivotX", "PivotY"], "Pivot", |r| r.pivot);
}
pub(crate) fn authored_axis(tree: &mut UiTree, state: &EditorState, body: UiNodeId, rect: &RectTransform, axis: usize) {
    axis_fields(tree, state, body, rect, axis, None);
}

fn axis_fields(tree: &mut UiTree, state: &EditorState, body: UiNodeId, rect: &RectTransform, axis: usize, grid: Option<&App>) {
    let mut style = UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() };
    if grid.is_some() { style.width = Some(0.0); style.flex_grow = 1.0; }
    let fields = tree.spawn(["RectHorizontalFields", "RectVerticalFields"][axis], WidgetKind::Panel, style);
    tree.add_child(body, fields);
    let mut cell = |id: &str, title: &str, read: fn(&RectTransform, usize) -> f32| {
        let Some(app) = grid else { return number(tree, state, fields, id, title, read(rect, axis)); };
        let row = tree.spawn(format!("{id}Row"), WidgetKind::Panel, UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(fields, row);
        let label = kit::text(tree, format!("{id}Row::lbl"), title, 11.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(row, label);
        let value = selection::rect_value(state, app, |r| read(r, axis)).map(fmt_num);
        field_in_row(tree, state, row, id, value.as_deref().unwrap_or("—"), 19.0);
        if !selection::enabled(state, app, id) { selection::disable_last(tree, row); }
    };
    let stretch = |r: &RectTransform| r.anchor_max[axis] > r.anchor_min[axis];
    match grid.map_or_else(|| Some(stretch(rect)), |app| selection::rect_value(state, app, stretch)) {
        Some(true) => {
            let low = |r: &RectTransform, i: usize| r.anchored_position[i] - r.pivot[i] * r.size_delta[i];
            let high = |r: &RectTransform, i: usize| -r.anchored_position[i] - (1.0 - r.pivot[i]) * r.size_delta[i];
            cell(["RectLeft", "RectTop"][axis], ["Left", "Top"][axis], if axis == 0 { low } else { high });
            cell(["RectRight", "RectBottom"][axis], ["Right", "Bottom"][axis], if axis == 0 { high } else { low });
        }
        mode => {
            cell(["RectPosX", "RectPosY"][axis], ["Pos X", "Pos Y"][axis], |r, i| r.anchored_position[i]);
            let (id, title) = if mode.is_some() { (["RectWidth", "RectHeight"][axis], ["Width", "Height"][axis]) }
                else { (["RectDeltaX", "RectDeltaY"][axis], ["Size Δ X", "Size Δ Y"][axis]) };
            cell(id, title, |r, i| r.size_delta[i]);
        }
    }
}

pub(crate) fn anchor_preset_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, rect: &RectTransform) {
    preset_button(tree, state, parent, Some([rect.anchor_min, rect.anchor_max]), Some(rect.pivot));
}

fn preset_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, anchors: Option<[[f32; 2]; 2]>, pivot: Option<[f32; 2]>) {
    let id = "RectAnchorPresetBtn";
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(50.0), height: Some(50.0), justify: Some(Align::Center), align_items: Some(Align::Center), flex_shrink: 0.0,
        fill_color: if state.hovered == id || state.open_menu == OpenMenu::AnchorPreset { pk::HOVER } else { pk::INPUT },
        border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 4.0, ..Default::default()
    });
    let preview = if let Some([min, max]) = anchors { anchor_preview(tree, id, min, max, pivot, [40.0, 36.0]) }
        else { kit::text(tree, "RectAnchorPresetBtn::mixed", "—", 18.0, pk::HI, FontKind::Sans, None) };
    tree.add_child(button, preview);
    tree.add_child(parent, button);
}

pub(crate) fn attach_anchor_presets(tree: &mut UiTree, root: UiNodeId, state: &EditorState, anchors: Option<[[f32; 2]; 2]>, anchor: UiRect, [win_w, win_h]: [f32; 2]) {
    const WIDTH: f32 = 274.0;
    const HEIGHT: f32 = 272.0;
    let x = (anchor.x + anchor.width - WIDTH).max(4.0).min((win_w - WIDTH - 4.0).max(4.0));
    let below = anchor.y + anchor.height + 3.0;
    let y = if below + HEIGHT <= win_h - 4.0 { below } else { (anchor.y - HEIGHT - 3.0).max(4.0) };
    let popover = tree.spawn("RectAnchorPresetPopover", WidgetKind::Panel, UiStyle {
        width: Some(WIDTH), height: Some(HEIGHT), padding: 8.0, gap: 4.0, clip_children: true, popup: true,
        absolute_pos: Some([x, y]), fill_color: pk::POPOVER, shadow_blur: 18.0, ..Default::default()
    });
    label(tree, popover, "RectAnchorPresetPopover::shift", "Shift  Set pivot to anchor", pk::HI);
    label(tree, popover, "RectAnchorPresetPopover::alt", "Alt  Align and reset offsets", pk::HI);
    let heading = kit::row(tree, "RectAnchorPresetPopover::columns", 16.0, 4.0, [0.0, 0.0]);
    for (column, text) in ["", "left", "center", "right", "stretch"].into_iter().enumerate() {
        let title = kit::text(tree, format!("RectAnchorPresetPopover::col_{column}"), text, 11.0, pk::TEXT, FontKind::Sans, Some(48.0));
        tree.get_mut(title).unwrap().style.text_align = TextAlign::Center;
        tree.add_child(heading, title);
    }
    tree.add_child(popover, heading);
    // Keep preset indices stable for keyboard and recorded pointer actions.
    for (row_index, indices) in crate::inspector_2d_actions::ANCHOR_ROWS.into_iter().enumerate() {
        let row = kit::row(tree, format!("RectAnchorPresetPopover::row_{row_index}"), 43.0, 4.0, [0.0, 0.0]);
        let axis = kit::text(tree, format!("RectAnchorPresetPopover::axis_{row_index}"), ["top", "middle", "bottom", "stretch"][row_index], 11.0, pk::TEXT, FontKind::Sans, Some(48.0));
        tree.add_child(row, axis);
        for index in indices {
            let (name, min, max) = crate::inspector_2d_actions::ANCHORS[index];
            let id = format!("CanvasPick_RectAnchorPresetBtn_{index}");
            let active = anchors == Some([min, max]);
            let tile = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                width: Some(48.0), height: Some(43.0), gap: 0.0, padding: 2.0, flex_shrink: 0.0,
                align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 4.0,
                fill_color: if active || state.hovered == id { pk::HOVER } else { pk::INPUT },
                border_width: 1.0, border_color: if active { pk::IC_CANVAS } else { pk::INPUT_BORDER }, ..Default::default()
            });
            tree.get_mut(tile).unwrap().accessible_label = Some(name.into());
            let preview = anchor_preview(tree, &id, min, max, None, [33.0, 31.0]);
            tree.add_child(tile, preview);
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
    for (offset, size, tint) in [
        ([width * 0.5, 0.0], [1.0, height], 0x55845D),
        ([0.0, height * 0.5], [width, 1.0], 0x995254),
    ] {
        let axis = tree.spawn(format!("{id}::axis"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some(offset), width: Some(size[0]), height: Some(size[1]), corner_radius: 0.0,
            fill_color: crate::theme_ext::hex(tint), hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(preview, axis);
    }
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
    if !state.active_inspected_entity().is_some_and(|e| app.world.get::<RectTransform>(e).is_some()) { return false; }
    let [Some(horizontal), Some(vertical)] = [node_named(tree, "RectHorizontalFields"), node_named(tree, "RectVerticalFields")] else { return false };

    let frame = app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    let viewport = frame.view().map_or(CanvasViewport::from_target(1280, 720, 1.0), |view| view.viewport);
    let mut clamped = [false; 2];
    for &entity in state.inspected_entities() {
        let Some(rect) = app.world.get::<RectTransform>(entity) else { continue };
        let parent = frame.node(entity).map(|node| node.parent_local_rect).or_else(|| inspector_parent_rect(&app.world, entity, viewport));
        let size = parent.map_or(rect.size_delta, |parent| me_ui_bridge::rect_spec(rect).unclamped_size(parent));
        for axis in 0..2 {
            clamped[axis] |= size[axis] <= 0.0 && (parent.is_some() || rect.anchor_max[axis] <= rect.anchor_min[axis]);
        }
    }
    let mut changed = false;
    for (axis, body) in [horizontal, vertical].into_iter().enumerate() {
        if !clamped[axis] { continue; }
        let fields = if axis == 0 { ["CanvasEdit_RectWidth", "CanvasEdit_RectDeltaX", "CanvasEdit_RectLeft", "CanvasEdit_RectRight"] }
            else { ["CanvasEdit_RectHeight", "CanvasEdit_RectDeltaY", "CanvasEdit_RectBottom", "CanvasEdit_RectTop"] };
        for name in fields {
            if let Some(field) = node_named(tree, name) {
                tree.set_style(field, UiStyle { border_color: pk::WARN, ..tree.get(field).unwrap().style });
            }
        }
        let parent = tree.get(body).and_then(|column| column.parent).and_then(|row| tree.get(row))
            .filter(|row| row.name == "RectGeometry").and_then(|row| row.parent).unwrap_or(body);
        label(tree, parent, ["RectClampedWidth", "RectClampedHeight"][axis], ["Width · Clamped to 0", "Height · Clamped to 0"][axis], pk::WARN);
        changed = true;
    }
    changed
}

fn node_named(tree: &UiTree, name: &str) -> Option<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id)
}

pub(crate) fn inspector_parent_rect(world: &World, entity: Entity, viewport: CanvasViewport) -> Option<CanvasRect> {
    let canvas = canvas_ancestor(world, entity)?;
    let mut ancestors = Vec::new();
    let mut current = world.get::<ParentEntity>(entity)?.0;
    while current != canvas {
        if let Some(rect) = world.get::<RectTransform>(current) { ancestors.push(rect); }
        current = world.get::<ParentEntity>(current)?.0;
    }
    let root = if world.get::<UiCanvas>(canvas)?.render_mode == me_scene::CanvasRenderMode::WorldSpace {
        let rect = world.get::<RectTransform>(canvas)?;
        let size = me_base::Vec2::from_array(rect.size_delta);
        let pivot = me_base::Vec2::from_array(rect.pivot);
        CanvasRect { min: (-pivot * size).to_array(), max: ((me_base::Vec2::ONE - pivot) * size).to_array() }
    } else { me_ui_bridge::canvas_layout(world, canvas, viewport).root() };
    Some(ancestors.into_iter().rev().fold(root, |parent, rect| me_ui_bridge::rect_spec(rect).solve(parent)))
}

fn clip_hints(tree: &mut UiTree, body: UiNodeId, world: &World, entity: Entity) {
    let world_root = world.get::<UiCanvas>(entity).is_some_and(|canvas| canvas.render_mode == me_scene::CanvasRenderMode::WorldSpace);
    let wrap = (crate::insp_widgets::inspector_available_width(tree, body) - 16.0).max(120.0);
    if world_root {
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiImageWorldRootClipHint", "World root boundary clipping enabled", pk::MUTED, wrap);
    }
    let Some(rect) = world.get::<RectTransform>(entity) else { return };
    let frame = world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    let size = frame.node(entity).map(|node| node.local_rect.size().to_array()).or_else(|| {
        if world_root { return Some(rect.size_delta); }
        let viewport = frame.view().map_or_else(|| CanvasViewport::from_target(1920, 1080, 1.0), |view| view.viewport);
        let parent = inspector_parent_rect(world, entity, viewport)?;
        Some(me_ui_bridge::rect_spec(rect).solve(parent).size().to_array())
    });
    if size.is_some_and(|size| size.into_iter().any(|side| !side.is_finite() || side <= 0.0)) {
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiImageZeroClipWarn", "⚠ Zero-size clip hides all descendants", pk::WARN, wrap);
    }
}

pub(crate) fn camera_fields(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, camera: &Camera3D, entity: Entity) {
    picker(tree, state, body, "CamProjPickBtn", "Projection", &format!("{:?}", camera.projection));
    let clear = match camera.clear_flags { me_render::CameraClearFlags::SolidColor => "Solid Color", _ => "Skybox" };
    picker(tree, state, body, "CamClearFlagsPickBtn", "Clear Flags", clear);
    let is_game_camera = app.world.resource::<me_render::ExtractedScene>().active_camera == Some(entity);
    let offscreen = app.world.get::<me_scene::CameraTargetTexture>(entity).is_some();
    let pixel = if offscreen { crate::render_texture_ui::pixel_status(app, state, camera, entity) } else if is_game_camera { live_game_pixel_status(&app.world) } else { GamePixelStatus::Disabled };
    let wrap = (crate::insp_widgets::inspector_available_width(tree, body) - 16.0).max(100.0);
    if camera.projection == CameraProjection::Orthographic {
        number(tree, state, body, "CamOrthoSize", "Size", camera.orthographic_size);
        if matches!(pixel, GamePixelStatus::Active(_)) {
            crate::canvas_binding_ui::wrapped_label(tree, body, "CamPixelOrthoHint", "Output size follows Pixel Perfect 2D", pk::MUTED, wrap);
        }
    }
    if camera.projection == CameraProjection::Orthographic || camera.pixel_perfect_2d.is_some() {
        let open = !state.canvas_fields_folded.contains(FOLDS[7]);
        let header = kit::text_btn(tree, state, FOLDS[7], Some(if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), "Pixel Perfect 2D", false, 24.0, true, false, pk::HI);
        tree.add_child(body, header);
        if !open { return; }
        checkbox_row(tree, body, "CamPixelPerfectToggle", "Enable", camera.pixel_perfect_2d.is_some());
        if let Some(settings) = camera.pixel_perfect_2d {
            for (id, title, value) in [
                (PIXEL_CAMERA_FIELDS[0], "Ref Width (px)", settings.reference_resolution[0]),
                (PIXEL_CAMERA_FIELDS[1], "Ref Height (px)", settings.reference_resolution[1]),
                (PIXEL_CAMERA_FIELDS[2], "Assets PPU", settings.assets_pixels_per_unit),
            ] { field(tree, state, body, id, title, &value.to_string(), 24.0); }
            if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(|field| PIXEL_CAMERA_FIELDS.contains(&field))
                && pixel_camera_value(&state.numeric_draft).is_none()
            {
                crate::canvas_binding_ui::wrapped_label(tree, body, "CamPixelFieldError", PIXEL_CAMERA_FIELD_ERROR, pk::ERR, wrap);
            }
            let (status, color) = match pixel {
                _ if !is_game_camera && !offscreen => ("Only the active Game camera can use Pixel Perfect", pk::WARN),
                GamePixelStatus::Unavailable(reason) => (reason, pk::WARN),
                GamePixelStatus::Active(_) => (pixel.label(), pk::IC_CANVAS),
                _ => (pixel.label(), pk::MUTED),
            };
            crate::canvas_binding_ui::wrapped_label(tree, body, "CamPixelStatus", status, color, wrap);
            if let GamePixelStatus::Active(layout) = pixel {
                let [rw, rh] = layout.reference_resolution;
                crate::canvas_binding_ui::wrapped_label(tree, body, "CamPixelTarget", &format!("Reference RT {rw} × {rh} px · {}×", layout.scale), pk::MUTED, wrap);
                let world_size = |pixels| {
                    let value = f64::from(pixels) / f64::from(settings.assets_pixels_per_unit);
                    format!("{value:.6}").trim_end_matches('0').trim_end_matches('.').to_owned()
                };
                label(tree, body, "CamPixelSize", &format!("View size {} × {} u", world_size(rw), world_size(rh)), pk::MUTED);
            }
        }
    }
}

fn sprite_section(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, enabled: bool) -> Option<UiNodeId> {
    let open = !state.canvas_fields_folded.contains(FOLDS[1]);
    crate::insp_widgets::component_header_checkable(tree, state, parent, FOLDS[1], "SpriteEnableToggle", enabled, Some((ic::IMAGE, pk::IC_IMAGE)), "Sprite Renderer", open, "CompMenu_Sprite");
    if !open { return None; }
    let body = section_body(tree, "Fold_SpriteBody");
    tree.add_child(parent, body);
    Some(body)
}

pub(crate) fn section(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &'static str, title: &str, icon: char, color: [f32; 4]) -> Option<UiNodeId> {
    let open = !state.canvas_fields_folded.contains(id);
    let menu = match id {
        "Fold_Canvas" => Some("CompMenu_Canvas"),
        "Fold_CanvasScaler" => Some("CompMenu_CanvasScaler"),
        "Fold_UiImage" => Some(crate::inspector_image_fill::gradient::MENU),
        "Fold_UiRawImage" => Some("CompMenu_UiRawImage"),
        "Fold_UiText" => Some("CompMenu_UiText"),
        "Fold_UiButton" => Some("CompMenu_UiButton"),
        _ => None,
    };
    component_header(tree, state, parent, id, Some((icon, color)), title, open, menu.map(|id| (id, ic::MORE_VERTICAL)));
    open.then(|| {
        let body = section_body(tree, &format!("{id}Body"));
        if matches!(id, "Fold_Rect" | "Fold_UiText") {
            tree.set_style(body, UiStyle { gap: 2.0, ..tree.get(body).unwrap().style });
        }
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
    if matches!(id, "OrderIncBtn" | "OrderDecBtn" | "SpritePingAssetBtn") {
        let style = tree.get(field).unwrap().style;
        tree.set_style(field, UiStyle { width: style.width.map(|width| width.max(20.0)), ..style });
    }
    tree.add_child(parent, field);
}

pub(crate) fn swatch(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, color: [f32; 4]) {
    let row = if id.starts_with("OpenColor_Btn") {
        crate::insp_widgets::property_rows(tree, parent, &format!("{id}Row"), title, 64.0, 4.0).1
    } else { prop_row(tree, parent, &format!("{id}Row"), title) };
    let field = color_swatch_btn(tree, state, id, color);
    tree.add_child(row, field);
}

pub(crate) fn button_event(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, binding: Option<&ButtonClickBinding>, enabled: bool) -> UiNodeId {
    use crate::inspector_2d_actions::button::{PICK, name};
    let body = crate::inspector_style::event(tree, parent, PICK, "On Click ()");
    let event = picker_field(tree, state, PICK, None, binding.map_or("—", name), state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK));
    tree.set_style(event, UiStyle { width: None, flex_grow: 0.0, ..tree.get(event).unwrap().style });
    tree.add_child(body, event);
    if !enabled { selection::disable_last(tree, body); }
    body
}

pub(crate) fn picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str) -> UiNodeId {
    let row = if matches!(id, "CanvasScaleModePickBtn" | "CanvasScreenMatchPickBtn" | "UiBtnActionPickBtn") || crate::inspector_image_fill_actions::is_picker(id) {
        crate::canvas_binding_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else if id.starts_with("Terrain") || id.starts_with("SpriteAtlas") || id.starts_with("SpriteSlice") || matches!(id, "SpriteTexTypePickBtn" | "SpriteModePickBtn" | "SpriteFilterPickBtn" | "SpritePivotPickBtn" | "CamProjPickBtn" | "CamClearFlagsPickBtn") {
        crate::sprite_authoring_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else if id == "SortingLayerPickBtn" {
        let min = kit::measure(value, 12.0, FontKind::Sans) + 34.0;
        crate::insp_widgets::property_rows(tree, parent, &format!("{id}Row"), title, min, 5.0).1
    } else { prop_row(tree, parent, &format!("{id}Row"), title) };
    let field = picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id));
    if tree.get(row).unwrap().style.direction == FlexDir::Column {
        let style = tree.get(field).unwrap().style;
        tree.set_style(field, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..style });
    }
    tree.add_child(row, field);
    row
}

pub(crate) fn number(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, v: f32) {
    field(tree, state, parent, id, title, &fmt_num(v), 24.0);
}

pub(crate) fn compact_pair(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ids: [&str; 2], title: &str, values: [Option<f32>; 2], enabled: [bool; 2]) {
    let row = prop_row(tree, parent, &format!("{}Row", ids[0]), title);
    if crate::insp_widgets::inspector_available_width(tree, parent) < 260.0 {
        let label = tree.get(row).unwrap().children[0];
        tree.set_style(label, UiStyle { width: Some(36.0), ..tree.get(label).unwrap().style });
        tree.set_style(row, UiStyle { gap: 4.0, ..tree.get(row).unwrap().style });
    }
    for (axis, (id, value)) in ids.into_iter().zip(values).enumerate() {
        field_in_row_with_prefix(tree, state, row, id, value.map(fmt_num).as_deref().unwrap_or("—"), 20.0, Some(["X", "Y"][axis]));
        let item = *tree.get(row).unwrap().children.last().unwrap();
        tree.set_style(item, UiStyle { width: Some(0.0), ..tree.get(item).unwrap().style });
        if !enabled[axis] { selection::disable_last(tree, row); }
    }
}

pub(crate) fn pair(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ids: [&str; 2], title: &str, values: [f32; 2]) {
    let name = format!("{}Row", ids[0]);
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    if matches!(ids[0], "AnchorMinX" | "AnchorMaxX" | "PivotX" | "RefResX") && title != "World Pivot" && (width >= 260.0 || ids[0] != "RefResX") {
        return compact_pair(tree, state, parent, ids, title, values.map(Some), [true; 2]);
    }
    if ids[0] == "ImportPivotX" && crate::sprite_authoring_ui::inner_width(tree, parent) < crate::sprite_authoring_ui::NARROW {
        for (i, (id, value)) in ids.into_iter().zip(values).enumerate() {
            number(tree, state, parent, id, ["Pivot X", "Pivot Y"][i], value);
        }
        return;
    }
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
    let row = if matches!(id, "RectRotZ" | "PlaneDistance" | "WorldPpu" | "RectWidth" | "RectHeight" | "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor" | "CanvasSortOrder" | "ActionTarget" | "UiImageRadius") {
        crate::canvas_binding_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else if id.starts_with("Slice") || id.starts_with("Import") || id.starts_with("CamPixel") || matches!(id, "AtlasPadding" | "CamOrthoSize") {
        crate::sprite_authoring_ui::property_row(tree, parent, &format!("{id}Row"), title)
    } else { prop_row(tree, parent, &format!("{id}Row"), title) };
    if height > 24.0 { tree.set_style(row, UiStyle { height: Some(height), ..tree.get(row).unwrap().style }); }
    field_in_row(tree, state, row, id, value, height);
    row
}

pub(crate) fn field_in_row(tree: &mut UiTree, state: &EditorState, row: UiNodeId, field: &str, value: &str, height: f32) {
    field_in_row_with_prefix(tree, state, row, field, value, height, None);
}

pub(crate) fn field_in_row_with_prefix(tree: &mut UiTree, state: &EditorState, row: UiNodeId, field: &str, value: &str, height: f32, prefix: Option<&str>) -> UiNodeId {
    let id = format!("CanvasEdit_{field}");
    let button = field_box(tree, &id, state.hovered == id);
    let style = tree.get(button).unwrap().style;
    let style = if tree.get(row).unwrap().style.direction == FlexDir::Column {
        UiStyle { width: None, height: Some(height), flex_grow: 0.0, flex_shrink: 0.0, ..style }
    } else { UiStyle { height: Some(height), ..style } };
    let style = if let Some(prefix) = prefix {
        let marker = kit::text(tree, format!("{id}::axis"), prefix, 10.5, pk::IC_CANVAS, FontKind::Sans, Some(9.0));
        tree.add_child(button, marker);
        UiStyle { width: Some(78.0), flex_shrink: 0.0, gap: 3.0, ..style }
    } else { style };
    let style = if state.script_ui.flashing(&id) { UiStyle { border_color: pk::ERR, ..style } } else { style };
    tree.set_style(button, style);
    let node = if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) {
        let invalid = raycast_padding::invalid(field, &state.numeric_draft)
            || (field == "RectRotZ" || field.starts_with("Layout") || state.inspected_entities().len() > 1 && selection::is_field(field))
                && !(state.canvas_replace_draft && state.numeric_draft == "—") && !selection::valid(field, &state.numeric_draft)
            || PIXEL_CAMERA_FIELDS.contains(&field) && pixel_camera_value(&state.numeric_draft).is_none()
            || matches!(field, "UiAutoSizeMin" | "UiAutoSizeMax")
                && !state.numeric_draft.trim().parse::<f32>().is_ok_and(|v| (1.0..=512.0).contains(&v))
            || text_style::spacing_field(field) && !text_style::sdf_field(field) && text_style::spacing(&state.numeric_draft).is_none()
            || text_style::sdf_field(field) && !text_style::sdf_valid(field, &state.numeric_draft)
            || field == "OrderInLayer" && shared_order_invalid(state);
        tree.set_style(button, UiStyle { border_color: if invalid { pk::ERR } else { pk::PINK }, ..style });
        let number = selection::is_field(field) && !matches!(field, "UiText" | "ActionTarget" | "ActionTemplate" | "ActionCounter" | "ActionSprite" | "ActionScript")
            || PIXEL_CAMERA_FIELDS.contains(&field) || text_style::spacing_field(field) || field.starts_with("Layout") || rect_scale::axis(field).is_some()
            || field.starts_with("ImageRay") || field.starts_with("TextRay")
            || matches!(field, "CamOrthoSize" | "UiAutoSizeMin" | "UiAutoSizeMax" | crate::canvas_layout_actions::aspect::RATIO);
        if number {
            crate::insp_widgets::number_display::canvas_line(tree, state, &id, "draft", height, 12.0)
        } else {
            tree.spawn(format!("{id}::draft"), WidgetKind::TextInput {
                value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone(),
            }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(height), text_color: pk::HI, text_align: TextAlign::Left, font_size: 12.0, ..Default::default() })
        }
    } else {
        kit::text_grow(tree, format!("{id}::value"), value, 12.0, pk::HI, FontKind::Sans)
    };
    tree.add_child(button, node);
    tree.add_child(row, button);
    button
}

pub(crate) fn shared_order_invalid(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some("OrderInLayer")
        && !(state.inspected_entities().len() > 1 && state.canvas_replace_draft && state.numeric_draft == "—")
        && !selection::valid("OrderInLayer", &state.numeric_draft)
}

fn sprite_picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, (guid, path, slice_id): (Option<me_base::AssetGuid>, &str, u32)) -> UiNodeId {
    let (value, problem) = sprite_picker_value(state, guid, path, slice_id);
    let min = 70.0 + kit::text_btn_width("Locate", false, false) + 8.0;
    let row = if id == "SpriteAssetPickBtn" { crate::insp_widgets::property_rows(tree, parent, &format!("{id}Row"), title, min, 5.0).1 }
        else { prop_row(tree, parent, &format!("{id}Row"), title) };
    let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let field = picker_field(tree, state, id, problem.map(|_| (ic::CIRCLE_X, pk::ERR)), &value, open);
    if let Some(problem) = problem {
        let style = tree.get(field).unwrap().style;
        tree.set_style(field, UiStyle { border_color: pk::ERR, ..style });
        if id == "SpriteAssetPickBtn" { crate::insp_widgets::property_message(tree, parent, "SpriteAssetError", problem, pk::ERR); }
    }
    tree.add_child(row, field);
    row
}

pub(crate) fn sprite_picker_value(state: &EditorState, guid: Option<me_base::AssetGuid>, path: &str, slice_id: u32) -> (String, Option<&'static str>) {
    if guid.is_none() && path.is_empty() { return ("None (Solid Quad)".into(), None); }
    if let Some(source) = crate::canvas_preview::sprite_preview_source_slice(state, guid, path, slice_id) {
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        if slice_id == 0 { return (name.into_owned(), None); }
        if let Some(slice) = crate::canvas_preview::asset_meta(&source).and_then(|meta| meta.sprite.slices.into_iter().find(|slice| slice.id == slice_id)) {
            return (format!("{name} / {} #{}", slice.name, slice.id), None);
        }
    }
    let reference = crate::canvas_preview::sprite_reference_label(guid, path);
    let name = std::path::Path::new(&reference).file_name().unwrap_or_default().to_string_lossy();
    if slice_id != 0 && crate::canvas_preview::sprite_preview_source_slice(state, guid, path, 0).is_some() {
        (format!("Missing Slice #{slice_id} ({name})"), Some("Sprite slice missing. Choose another slice or clear Sprite."))
    } else {
        let value = if slice_id == 0 { format!("Missing ({name})") } else { format!("Missing Slice #{slice_id} ({name})") };
        (value, Some("Sprite source or metadata missing. Choose another Sprite or clear it."))
    }
}

pub(crate) fn sprite_reference_tip(app: &App, state: &EditorState, id: &str) -> Option<String> {
    if id != "SpriteAssetPickBtn" { return None; }
    let sprite = app.world.get::<SpriteRenderer>(state.inspected_entity()?)?;
    Some(sprite_picker_value(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id).0)
}
