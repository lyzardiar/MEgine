//! Bind authored Prefab keys to the Inspector's existing controls.

use super::{button, label, linked, revertible, resolved, source_record, strip};
use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{PrefabInstanceNode, prefab_diff::{PrefabFieldId, read_prefab_field}};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree};
use me_ui::icons::lucide as ic;

const COMPONENTS: &[(&str, &str)] = &[
    ("transform", "Transform"), ("rect_transform", "Rect"), ("sprite", "Sprite"), ("ui_canvas", "Canvas"),
    ("ui_shadow", "UiShadow"), ("ui_outline", "UiOutline"),
    ("canvas_scaler", "CanvasScaler"), ("ui_image", "UiImage"), ("ui_text", "UiText"), ("ui_button", "UiButton"),
    ("mesh", "Mesh"), ("dir_light", "DirLight"), ("point_light", "PointLight"), ("camera", "Camera"),
    ("light_2d", "Light2D"), ("shadow_caster_2d", "ShadowCaster2D"), ("tilemap", "Tilemap"),
    ("grid_2d", "Grid2D"),
    ("tilemap_collider_2d", "TilemapCollider2D"), ("layout_group", "LayoutGroup"), ("layout_element", "LayoutElement"),
    ("content_size_fitter", "ContentSizeFitter"), ("ui_toggle_group", "UiToggleGroup"), ("animation_player_2d", "Animation2D"), ("particle_system_2d", "Particle2D"),
    ("ui_navigation", "UiNavigation"), ("canvas_group", "CanvasGroup"), ("ui_slider", "UiSlider"),
    ("ui_toggle", "UiToggle"), ("ui_dropdown", "UiDropdown"), ("ui_input_field", "UiInputField"), ("ui_scroll_rect", "ScrollRect"), ("ui_rect_mask_2d", "RectMask2D"),
];

// The first control in each binding is the keyboard focus destination.
const FIELDS: &[(&str, &[&str])] = &[
    ("active", &["InspActiveToggle"]), ("name", &["InspEntityName"]), ("is_static", &["InspStaticToggle"]),
    ("tag", &["InspTagPick"]), ("layer", &["InspLayerPick"]),
    ("transform.translation", &["Scrub_Pos_X"]), ("transform.rotation", &["Scrub_Rot_X"]), ("transform.scale", &["Scrub_Scale_X"]),
    ("sprite.enabled", &["SpriteEnableToggle"]), ("sprite.sprite", &["SpriteAssetPickBtn"]),
    ("sprite.color", &["OpenColor_Sprite"]), ("sprite.flip_x", &["SpriteFlipXToggle"]), ("sprite.flip_y", &["SpriteFlipYToggle"]),
    ("sprite.sorting_layer", &["SortingLayerPickBtn"]), ("sprite.order_in_layer", &["CanvasEdit_OrderInLayer"]),
    ("rect_transform.anchored_position", &["CanvasEdit_RectPosX", "CanvasEdit_RectPosY"]),
    ("rect_transform.anchor_min", &["CanvasEdit_AnchorMinX"]), ("rect_transform.anchor_max", &["CanvasEdit_AnchorMaxX"]),
    ("rect_transform.pivot", &["CanvasEdit_PivotX"]), ("rect_transform.size_delta", &["CanvasEdit_RectWidth", "CanvasEdit_RectHeight"]),
    ("rect_transform.rotation_degrees", &["CanvasEdit_RectRotZ"]),
    ("ui_canvas.render_mode", &["CanvasRenderModePickBtn"]), ("ui_canvas.sorting_order", &["CanvasEdit_CanvasSortOrder"]),
    ("ui_canvas.pixel_perfect", &["CanvasPixelPerfectToggle"]), ("ui_canvas.camera_binding", &["CanvasCameraPickBtn"]),
    ("ui_canvas.first_selected", &["CanvasFirstSelectedPickBtn"]), ("ui_canvas.world_pixels_per_unit", &["CanvasEdit_WorldPpu"]),
    ("canvas_scaler.scale_mode", &["CanvasScaleModePickBtn"]), ("canvas_scaler.reference_resolution", &["CanvasEdit_RefResX"]),
    ("ui_text.text", &["CanvasEdit_UiText"]), ("ui_text.font_size", &["CanvasEdit_UiFontSize"]), ("ui_text.line_height_scale", &["CanvasEdit_UiLineHeight"]),
    ("ui_text.color", &["OpenColor_UiText"]), ("ui_text.h_align", &["UiAlignHPickBtn"]), ("ui_text.v_align", &["UiAlignVPickBtn"]),
    ("ui_text.wrap", &["UiTextWrapToggle"]), ("ui_text.raycast_target", &["UiTextRaycastToggle"]),
    ("ui_button.interactable", &["UiBtnInteractableToggle"]), ("ui_button.on_click", &["UiBtnActionPickBtn"]),
    ("mesh.enabled", &["MrEnabledToggle"]), ("mesh.receive_shadows", &["MrRecvShadowsToggle"]), ("mesh.dynamic_occlusion", &["MrDynOccToggle"]),
    ("mesh.mesh_id", &["InspMeshField"]), ("mesh.metallic", &["Slider_Metallic"]), ("mesh.roughness", &["Slider_Roughness"]),
    ("mesh.normal_scale", &["Slider_NormalScale"]), ("mesh.albedo_tex", &["AlbedoTexPickBtn"]), ("mesh.normal_tex", &["NormalTexPickBtn"]),
    ("mesh.shading_model", &["CycleShaderBtn"]), ("mesh.cast_shadows", &["ShadowModePickBtn"]),
    ("dir_light.cast_shadows", &["DirLightShadowsToggle"]), ("dir_light.intensity", &["Slider_LightIntensity"]),
    ("point_light.intensity", &["Slider_LightIntensity"]), ("point_light.range", &["Slider_LightRange"]),
    ("camera.active", &["CamActiveToggle"]), ("camera.fov_y_degrees", &["Slider_CamFov"]), ("camera.near", &["Slider_CamNear"]), ("camera.far", &["Slider_CamFar"]),
    ("ui_button.normal_color", &["OpenColor_BtnNormal"]), ("ui_button.hovered_color", &["OpenColor_BtnHover"]),
    ("ui_button.focused_color", &["OpenColor_BtnFocus"]), ("ui_button.pressed_color", &["OpenColor_BtnPress"]),
    ("ui_button.disabled_color", &["OpenColor_BtnDisabled"]), ("ui_image.color", &["OpenColor_UiImage"]),
    ("ui_shadow.enabled", &["UiShadowEnabled"]), ("ui_shadow.color", &["OpenColor_UiShadow"]),
    ("ui_shadow.offset", &["CgeOffsetX", "CgeOffsetY"]),
    ("ui_outline.enabled", &["UiOutlineEnabled"]), ("ui_outline.color", &["OpenColor_UiOutline"]), ("ui_outline.width", &["CgeWidth"]),
    ("ui_image.fill.method", &[crate::inspector_image_fill_actions::METHOD]),
    ("ui_image.fill.origin", &[crate::inspector_image_fill_actions::ORIGIN]),
    ("ui_image.fill.amount", &[crate::inspector_image_fill_actions::NUMBER, crate::inspector_image_fill_actions::SLIDER]),
    ("ui_image.fill.clockwise", &[crate::inspector_image_fill_actions::CLOCKWISE]),
    ("ui_image.preserve_aspect", &["UiImgPreserveToggle"]), ("ui_image.raycast_target", &["UiImageRaycastToggle"]),
    ("ui_navigation.select_on_up", &["UiNavSelectUpBtn"]), ("ui_navigation.select_on_down", &["UiNavSelectDownBtn"]),
    ("ui_navigation.select_on_left", &["UiNavSelectLeftBtn"]), ("ui_navigation.select_on_right", &["UiNavSelectRightBtn"]),
    ("rigid_body_2d.enabled", &["P2BodyEnabled"]), ("collider_2d.enabled", &["P2ColliderEnabled"]),
    ("tilemap.enabled", &["TilemapEnabledToggle"]), ("tilemap.cells", &["TilemapCellsOverrideRow"]),
];

pub(super) fn component_fold(key: &str) -> Option<String> {
    if key == "rigid_body_2d" { return Some("P2FoldBody".into()); }
    if key == "collider_2d" { return Some("P2FoldCollider".into()); }
    if let Some(slot) = key.strip_prefix("scripts.") { return Some(format!("Fold_Script_{slot}")); }
    COMPONENTS.iter().find(|(component, _)| *component == key).map(|(_, fold)| format!("Fold_{fold}"))
}

pub(super) fn field_controls(key: &str) -> Vec<String> {
    if let Some((_, controls)) = FIELDS.iter().find(|(field, _)| *field == key) { return controls.iter().map(ToString::to_string).collect(); }
    let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) else { return Vec::new(); };
    match field {
        "@enabled" => vec![format!("ScriptEnable_{slot}")],
        "@script" => vec![format!("ScriptAssetPick_{slot}")],
        _ => vec![
            format!("ScriptField_{slot}_{field}"), format!("ScriptField_{slot}_{field}_X"),
            format!("ScriptField_Entity_{slot}_{field}"), format!("ScriptField_Asset_{slot}_{field}"),
        ],
    }
}

pub(super) fn enabled(name: &str, app: &App, state: &EditorState, entity: Entity) -> bool {
    let Some(node) = linked(app, entity) else { return false };
    match name {
        "PrefabSelectAssetBtn" => super::prefab_ops::source_path(state, node).is_some(),
        "PrefabUnpackBtn" | "PrefabRescanSourceBtn" => !state.is_playing,
        "PrefabRevertAllBtn" | "PrefabRevertMenuBtn" => revertible(state, node),
        _ if name.starts_with("Revert") => revertible(state, node),
        _ => true,
    }
}

fn locate(tree: &UiTree, name: &str) -> Option<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id)
}

pub(super) fn is_whole(key: &str) -> bool {
    key.parse::<PrefabFieldId>().is_ok_and(|field| field.component_key() == Some(key))
}

fn row_toggle(key: &str) -> bool {
    key.ends_with(".@enabled") || matches!(key, "rigid_body_2d.enabled" | "collider_2d.enabled")
}

fn mark_label(tree: &mut UiTree, row: UiNodeId, narrow: bool) {
    let nodes = tree.get(row).unwrap().children.clone();
    for id in nodes {
        let node = tree.get(id).unwrap();
        if !node.name.ends_with("::lbl") && !node.name.ends_with("::l") && !node.name.ends_with("::Label") { continue; }
        let width = if narrow && node.style.width.is_some_and(|w| w >= 68.0) { Some(56.0) } else { node.style.width };
        tree.set_style(id, UiStyle { width, text_color: pk::HI, font: FontKind::SansSemibold, ..node.style });
        break;
    }
}

pub(super) fn decorate_field(tree: &mut UiTree, state: &EditorState, node: &PrefabInstanceNode, entity: Entity, width: f32, key: &str) {
    let controls = field_controls(key);
    let Some((control, _)) = controls.iter().find_map(|name| locate(tree, name).map(|id| (id, name))) else { return; };
    let placement = entity == node.instance_root && me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key);
    let covered = !placement && node.overridden_fields.contains(key);
    if !covered && !placement { return; }
    let header = matches!(key, "active" | "name" | "is_static" | "tag" | "layer") || row_toggle(key);
    let mut row = tree.get(control).unwrap().parent.unwrap_or(control);
    if key == "tilemap.cells" { row = control; }
    if !header && tree.get(row).is_some_and(|row| row.name.ends_with("::axes")) {
        row = tree.get(row).unwrap().parent.unwrap_or(row);
    } else if !header && tree.get(row).and_then(|row| row.parent).is_some_and(|parent| tree.get(parent).unwrap().name.ends_with("RowGroup")) {
        row = tree.get(row).unwrap().parent.unwrap();
    }
    let name = tree.get(row).unwrap().name.clone();
    let can_revert = revertible(state, node);
    let mut hits = state.prefab_ui.field_hits.borrow_mut();
    if !header {
        hits.push((name.clone(), key.into()));
        if let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) {
            hits.push((format!("ScriptProperty_{slot}_{field}"), key.into()));
        }
    }
    let control_name = tree.get(control).unwrap().name.clone();
    hits.extend(controls.into_iter().map(|id| (id, key.into())));
    let mut children = vec![row];
    while let Some(id) = children.pop() {
        let node = tree.get(id).unwrap();
        if id == row || !header && node.name.contains("::") {
            children.extend(node.children.iter().copied());
        }
        if !header && !node.name.contains("::") && id != row { hits.push((node.name.clone(), key.into())); }
    }
    drop(hits);
    if placement {
        let title = tree.get(row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title")).unwrap_or(row);
        let pin = kit::icon(tree, format!("{name}::placement_pin"), ic::MAP_PIN, 11.0, pk::MUTED);
        let style = tree.get(pin).unwrap().style;
        tree.set_style(pin, UiStyle { absolute_pos: Some([50.0, 2.0]), hit_test_transparent: true, ..style });
        tree.add_child(title, pin);
        return;
    }
    let title = tree.get(row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title"));
    let anchor = if header { control } else { title.unwrap_or(row) };
    let strip_id = if header { &control_name } else { &name };
    let height = tree.get(anchor).unwrap().style.height.unwrap_or(24.0);
    strip(tree, anchor, strip_id, if header { -3.0 } else { -6.0 }, height);
    if header {
        mark_label(tree, control, false);
        let label_id = match key { "is_static" => "InspStaticToggle::lbl", "tag" => "InspTag::l", "layer" => "InspLayer::l", _ => "" };
        if let Some(label) = locate(tree, label_id) {
            let style = tree.get(label).unwrap().style;
            tree.set_style(label, UiStyle { text_color: pk::HI, font: FontKind::SansSemibold, ..style });
        }
    } else { mark_label(tree, title.unwrap_or(row), width < 230.0); }
    if matches!(key, "is_static" | "tag" | "layer") || row_toggle(key) || key == "name" && state.focused_input == FocusedInput::InspectorName { return; }
    let revert = format!("RevertField_{key}");
    let (text, icon, button_width) = if key == "tilemap.cells" { ("Revert Cells", None, 82.0) } else { ("", Some(ic::ROTATE_CCW), 18.0) };
    let target = title.unwrap_or(row);
    let target_style = tree.get(target).unwrap().style;
    if width < 230.0 && target_style.direction == FlexDir::Row && !header {
        tree.set_style(target, UiStyle { gap: 4.0, ..target_style });
        if key == "sprite.order_in_layer" {
            for id in ["OrderDecBtn", "OrderIncBtn"].into_iter().filter_map(|id| locate(tree, id)).collect::<Vec<_>>() {
                let style = tree.get(id).unwrap().style;
                tree.set_style(id, UiStyle { width: Some(20.0), flex_shrink: 0.0, ..style });
            }
        }
    }
    // In the entity header keep the name revert alongside its editor, before Static.
    button(tree, state, target, &revert, text, icon, [button_width, 20.0], can_revert, false);
}

pub(super) fn decorate(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let headers = tree.iter().filter_map(|(id, item)| {
        let (suffix, physics_key) = match item.name.as_str() {
            "P2FoldBody" => ("", Some("rigid_body_2d")),
            "P2FoldCollider" => ("", Some("collider_2d")),
            name => (name.strip_prefix("Fold_")?, None),
        };
        let key = if let Some(key) = physics_key { key.to_owned() }
            else if let Some(slot) = suffix.strip_prefix("Script_") { format!("scripts.{slot}") }
            else { COMPONENTS.iter().find(|(_, fold)| *fold == suffix)?.0.to_owned() };
        Some((id, item.name.clone(), suffix.to_owned(), key))
    }).collect::<Vec<_>>();
    for (header, header_id, suffix, key) in headers {
        let added = node.overridden_fields.contains(&key) && source_record(app, node).is_some_and(|source| {
            key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_none()))
        });
        let covered = node.overridden_fields.iter().any(|field| field == &key || field.strip_prefix(&key).is_some_and(|tail| tail.starts_with('.')));
        if covered {
            strip(tree, header, &header_id, 0.0, 28.0);
            if added {
                let badge = kit::text(tree, format!("{header_id}::added_badge"), "+ Added", 10.0, pk::PREFAB_BLUE, FontKind::SansSemibold, Some(43.0));
                tree.add_child(header, badge);
            }
        }
        let menu_id = format!("CompMenu_{suffix}");
        if covered && !suffix.is_empty() && locate(tree, &menu_id).is_none() && !suffix.starts_with("Script_") {
            state.prefab_ui.menu_hits.borrow_mut().push((menu_id.clone(), key.clone()));
            button(tree, state, header, &menu_id, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        }
        if key == "tilemap" && let Some(body) = locate(tree, "Fold_TilemapBody").or_else(|| locate(tree, "TilemapBody")) {
            let row = kit::row(tree, "TilemapCellsOverrideRow", 24.0, 4.0, [0.0; 2]);
            label(tree, row, "TilemapCellsOverrideRow::lbl", if node.overridden_fields.contains("tilemap.cells") { "Painted Cells: Overridden" } else { "Painted Cells: Matches Prefab" }, pk::MUTED);
            tree.add_child(body, row);
        }
    }
    for key in ["is_static", "tag", "layer", "transform.translation", "rect_transform.anchored_position"] {
        decorate_field(tree, state, node, entity, width, key);
    }
    for key in &node.overridden_fields {
        if matches!(key.as_str(), "active" | "name" | "is_static" | "tag" | "layer" | "transform.translation" | "rect_transform.anchored_position") || is_whole(key) { continue; }
        decorate_field(tree, state, node, entity, width, key);
    }
    append_removed(tree, app, state, content, node);
}

fn append_removed(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, node: &PrefabInstanceNode) {
    let source = source_record(app, node);
    let keys = source.map_or_else(|| node.overridden_fields.iter().cloned().collect::<Vec<_>>(), |source| {
        me_scene::prefab_diff::prefab_field_ids(source).into_iter().map(|field| field.to_string()).collect()
    });
    for key in keys {
        if !node.overridden_fields.contains(&key) || !is_whole(&key) || component_fold(&key).is_some_and(|fold| locate(tree, &fold).is_some()) { continue; }
        if let Some(source) = source
            && !key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_some())) { continue; }
        let id = format!("PrefabRemovedComp_{key}");
        let row = kit::row(tree, &id, 26.0, 4.0, [8.0; 2]);
        let style = tree.get(row).unwrap().style;
        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..style });
        strip(tree, row, &id, 2.0, 26.0);
        let icon = kit::icon(tree, format!("{id}::icon"), ic::PACKAGE, 12.0, pk::MUTED);
        tree.add_child(row, icon);
        label(tree, row, &format!("{id}::lbl"), &format!("{} (Removed from Prefab)", title(&key)), pk::MUTED);
        button(tree, state, row, &format!("RevertRemovedComp_{key}"), "Revert", None, [52.0, 20.0], !state.is_playing && resolved(node), false);
        let menu = super::apply::ghost_menu(&key);
        state.prefab_ui.menu_hits.borrow_mut().push((menu.clone(), key));
        button(tree, state, row, &menu, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        tree.add_child(content, row);
    }
}

pub(super) fn title(key: &str) -> String {
    if key == "sprite.order_in_layer" { return "Sprite · Order in Layer".into(); }
    key.split('.').map(|part| part.split('_').filter(|word| !word.is_empty()).map(|word| {
        let mut chars = word.trim_start_matches('@').chars();
        chars.next().map_or(String::new(), |first| first.to_uppercase().to_string() + chars.as_str())
    }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" · ")
}

pub(super) fn marked_component(app: &App, node: &PrefabInstanceNode, key: &str) -> Option<bool> {
    let whole = node.overridden_fields.contains(key);
    let covered = whole || node.overridden_fields.iter().any(|field| field.strip_prefix(key).is_some_and(|tail| tail.starts_with('.')));
    covered.then(|| whole && source_record(app, node).is_some_and(|source| key.parse::<PrefabFieldId>().is_ok_and(|field| read_prefab_field(source, &field).is_ok_and(|value| value.is_none()))))
}
