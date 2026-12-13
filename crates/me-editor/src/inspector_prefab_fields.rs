//! Bind authored Prefab keys to the Inspector's existing controls.

use super::{base_record, button, label, linked, origin_label, registered_source, resolved, source_record, strip};
use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{EntityRecord, PrefabInstanceNode, prefab_diff::{PrefabFieldId, read_prefab_field}, prefab_instance::RegisteredPrefabVariant, prefab_variant::PrefabVariantOp};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree};
use me_ui::icons::lucide as ic;

use crate::inspector_image_fill::gradient::text as text_gradient;

const COMPONENTS: &[(&str, &str)] = &[
    ("transform", "Transform"), ("rect_transform", "Rect"), ("sprite", "Sprite"), ("ui_canvas", "Canvas"),
    ("ui_shadow", "UiShadow"), ("ui_outline", "UiOutline"),
    ("canvas_renderer", "CanvasRenderer"),
    ("canvas_scaler", "CanvasScaler"), ("ui_image", "UiImage"), ("ui_text", "UiText"), ("ui_button", "UiButton"),
    ("mesh", "Mesh"), ("dir_light", "DirLight"), ("point_light", "PointLight"),
    ("spot_light", "SpotLight"), ("camera", "Camera"),
    ("audio_source", "Audio"), ("audio_listener", "AudioLst"),
    ("light_2d", "Light2D"), ("shadow_caster_2d", "ShadowCaster2D"), ("tilemap", "Tilemap"),
    ("grid_2d", "Grid2D"), ("sprite_shape_2d", "SpriteShape2D"),
    ("tilemap_collider_2d", "TilemapCollider2D"), ("layout_group", "LayoutGroup"), ("layout_element", "LayoutElement"),
    ("content_size_fitter", "ContentSizeFitter"), ("ui_toggle_group", "UiToggleGroup"), ("animation_player_2d", "Animation2D"), ("particle_system_2d", "Particle2D"),
    ("ui_navigation", "UiNavigation"), ("canvas_group", "CanvasGroup"), ("ui_slider", "UiSlider"),
    ("ui_toggle", "UiToggle"), ("ui_dropdown", "UiDropdown"), ("ui_input_field", "UiInputField"), ("ui_scroll_rect", "ScrollRect"), ("ui_rect_mask_2d", "RectMask2D"),
    ("navmesh_surface_3d", "NavSurface3D"), ("navmesh_link_3d", "NavLink3D"),
];

// The first control in each binding is the keyboard focus destination.
// Audio rows stack or share a parent depending on the available width. Decorate
// the controls directly so adjacent fields never share a context action.
const AUDIO_FIELDS: &[(&str, &[&str])] = &[
    ("audio_source.clip", &["AudioClipPickBtn"]),
    ("audio_source.routing", &["AudioOutputGroupPickBtn"]),
    ("audio_source.play_on_awake", &["AudioPlayOnAwakeToggle"]),
    ("audio_source.looping", &["AudioLoopToggle"]),
    ("audio_source.loop_region", &["AudioLoopRegionCustomToggle", "AudioEdit_LoopStart", "AudioEdit_LoopEnd"]),
    ("audio_source.priority", &["AudioEdit_Priority", "Slider_AudioPriority"]),
    ("audio_source.volume", &["AudioEdit_Volume", "Slider_AudioVol"]),
    ("audio_source.pitch", &["AudioEdit_Pitch", "Slider_AudioPitch"]),
    ("audio_source.spatial", &["AudioSpatialToggle"]),
    ("audio_source.min_distance", &["AudioEdit_MinDist"]),
    ("audio_source.max_distance", &["AudioEdit_MaxDist"]),
    ("audio_listener.enabled", &["AudioLstEnabledToggle"]),
];

const FIELDS: &[(&str, &[&str])] = &[
    ("lod_group.local_center", &["LodGroup_Center_0", "LodGroup_Center_1", "LodGroup_Center_2"]),
    ("lod_group.local_diameter", &["LodGroup_Diameter"]),
    ("lod_group.levels", &["LodGroup_Threshold_0", "LodGroup_AddLevel"]),
    ("active", &["InspActiveToggle"]), ("name", &["InspEntityName"]), ("is_static", &["InspStaticToggle"]),
    ("tag", &["InspTagPick"]), ("layer", &["InspLayerPick"]),
    ("transform.translation", &["Scrub_Pos_X"]), ("transform.rotation", &["Scrub_Rot_X"]), ("transform.scale", &["Scrub_Scale_X", "CanvasEdit_RectScaleX", "CanvasEdit_RectScaleY"]),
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
    ("canvas_renderer.cull_transparent_mesh", &[crate::inspector_2d::canvas_renderer::CULL_ROW]),
    ("canvas_renderer.maskable", &[crate::inspector_2d::canvas_renderer::MASK_ROW]),
    ("canvas_scaler.scale_mode", &["CanvasScaleModePickBtn", "CanvasScreenMatchPickBtn"]), ("canvas_scaler.reference_resolution", &["CanvasEdit_RefResX"]),
    ("ui_text.text", &["CanvasEdit_UiText"]), ("ui_text.font_size", &["CanvasEdit_UiFontSize"]), ("ui_text.line_height_scale", &["CanvasEdit_UiLineHeight"]),
    (text_gradient::KEY, &[text_gradient::ENABLE]), (text_gradient::TAGS_KEY, &[text_gradient::TAGS]),
    ("ui_text.color", &["OpenColor_UiText"]), ("ui_text.h_align", &["UiAlignHPickBtn"]), ("ui_text.v_align", &["UiAlignVPickBtn"]),
    ("ui_input_field.on_value_changed", &["List_InputOnValueChanged", "Input_InputEventChanged_Target", "Input_InputEventChanged_Prefix", "Input_InputEventChanged_Function"]),
    ("ui_input_field.on_submit", &["List_InputOnSubmit", "Input_InputEventSubmit_Target", "Input_InputEventSubmit_Prefix", "Input_InputEventSubmit_Function"]),
    ("ui_input_field.on_end_edit", &["List_InputOnEndEdit", "Input_InputEventEndEdit_Target", "Input_InputEventEndEdit_Prefix", "Input_InputEventEndEdit_Function"]),
    ("ui_text.auto_size", &["UiTextAutoSizeToggle", "CanvasEdit_UiAutoSizeMin", "CanvasEdit_UiAutoSizeMax"]),
    ("ui_text.wrap", &["UiTextWrapToggle"]), ("ui_text.raycast_target", &["UiTextRaycastToggle"]),
    ("ui_button.interactable", &["UiBtnInteractableToggle"]), ("ui_button.on_click", &["UiBtnActionPickBtn"]),
    ("mesh.enabled", &["MrEnabledToggle"]), ("mesh.receive_shadows", &["MrRecvShadowsToggle"]), ("mesh.dynamic_occlusion", &["MrDynOccToggle"]),
    ("mesh.mesh_id", &["InspMeshField"]), ("mesh.metallic", &["Slider_Metallic"]), ("mesh.roughness", &["Slider_Roughness"]),
    ("mesh.normal_scale", &["Slider_NormalScale"]), ("mesh.albedo_tex", &["AlbedoTexPickBtn"]), ("mesh.normal_tex", &["NormalTexPickBtn"]),
    ("mesh.shading_model", &["CycleShaderBtn"]), ("mesh.cast_shadows", &["ShadowModePickBtn"]),
    ("mesh.base_color", &["OpenColor_Base"]), ("mesh.transparent", &["MaterialTransparent"]), ("mesh.emissive", &["OpenColor_Emissive"]),
    ("mesh.uv_tiling", &["Scrub_UvTile_X", "Scrub_UvTile_Y"]), ("mesh.uv_offset", &["Scrub_UvOff_X", "Scrub_UvOff_Y"]),
    ("dir_light.cast_shadows", &["DirLightShadowsToggle"]), ("dir_light.intensity", &["Slider_DirLightIntensity"]),
    ("dir_light.color", &["OpenColor_DirLight"]), ("point_light.color", &["OpenColor_PointLight"]),
    ("point_light.intensity", &["Slider_PointLightIntensity"]), ("point_light.range", &["Slider_LightRange"]),
    ("spot_light.enabled", &["SpotEnabledToggle"]), ("spot_light.cast_shadows", &["SpotShadowsToggle"]),
    ("spot_light.intensity", &["Slider_SpotIntensity"]), ("spot_light.range", &["Slider_SpotRange"]),
    ("spot_light.inner_angle_deg", &["Slider_SpotInnerAngle"]), ("spot_light.outer_angle_deg", &["Slider_SpotOuterAngle"]),
    ("spot_light.color", &["Slider_SpotRed", "Slider_SpotGreen", "Slider_SpotBlue"]),
    ("spot_light.shadow_bias", &["Slider_SpotShadowBias"]), ("spot_light.shadow_near", &["Slider_SpotShadowNear"]),
    ("camera_target_texture.target", &[crate::render_texture_actions::CAMERA]),
    ("camera.clear_color", &["OpenColor_Camera"]), ("camera.clear_flags", &["CamClearFlagsPickBtn"]),
    ("camera.projection", &["CamProjPickBtn"]), ("camera.orthographic_size", &["CanvasEdit_CamOrthoSize"]),
    ("camera.pixel_perfect_2d", &["CamPixelPerfectToggle", "CanvasEdit_CamPixelRefX", "CanvasEdit_CamPixelRefY", "CanvasEdit_CamPixelPpu"]),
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
    (crate::inspector_image_fill_actions::slicing::CENTER_KEY, &[crate::inspector_image_fill_actions::slicing::CENTER]),
    (crate::inspector_image_fill_actions::slicing::MULTIPLIER_KEY, &[crate::inspector_image_fill_actions::slicing::NUMBER]),
    (crate::inspector_image_fill_actions::alpha::OVERRIDE, &[crate::inspector_image_fill_actions::alpha::PICK, crate::inspector_image_fill_actions::alpha::NUMBER]),
    (crate::inspector_image_fill::gradient::KEY, &[crate::inspector_image_fill::gradient::ENABLE]),
    ("ui_raw_image.texture", &["RawImageTexturePick"]), ("ui_raw_image.uv_rect", &["RawImageResetUv"]),
    ("ui_raw_image.tint", &["OpenColor_UiRawImage"]), ("ui_raw_image.raycast_target", &["RawImageRaycast"]),
    ("ui_image.raycast_padding", &["Fold_ImageRaycastPadding", "CanvasEdit_ImageRayLeft", "CanvasEdit_ImageRayBottom", "CanvasEdit_ImageRayRight", "CanvasEdit_ImageRayTop"]),
    ("ui_text.raycast_padding", &["Fold_TextRaycastPadding", "CanvasEdit_TextRayLeft", "CanvasEdit_TextRayBottom", "CanvasEdit_TextRayRight", "CanvasEdit_TextRayTop"]),
    ("ui_image.preserve_aspect", &[crate::inspector_image_fill::ASPECT]), ("ui_image.raycast_target", &["UiImgRaycastToggle"]),
    ("ui_navigation.select_on_up", &["UiNavUpPickBtn"]), ("ui_navigation.select_on_down", &["UiNavDownPickBtn"]),
    ("ui_navigation.select_on_left", &["UiNavLeftPickBtn"]), ("ui_navigation.select_on_right", &["UiNavRightPickBtn"]),
    ("ui_slider.target_graphic", &["Slot_SliderTargetGraphic"]),
    ("collider_2d.material", &["P2ColliderMatPick"]),
    ("tilemap_collider_2d.material", &["P2TilemapMatPick"]),
    ("tilemap_collider_2d.enabled", &["P2TileEnabled"]),
    ("tilemap_collider_2d.geometry_mode", &["P2TileRects", "P2TileOutlines"]),
    ("tilemap_collider_2d.is_sensor", &["P2TileTrigger"]),
    ("tilemap_collider_2d.collision_mask", &["P2TileMask"]),
    ("tilemap_collider_2d.offset", &["CanvasEdit_P2_TileOffset_0", "CanvasEdit_P2_TileOffset_1"]),
    ("tilemap_collider_2d.friction", &["CanvasEdit_P2_TileFriction_0"]),
    ("tilemap_collider_2d.restitution", &["CanvasEdit_P2_TileRestitution_0"]),
    ("rigid_body_2d.enabled", &["P2BodyEnabled"]), ("collider_2d.enabled", &["P2ColliderEnabled"]),
    ("buoyancy_effector_2d.enabled", &[crate::physics_2d::buoyancy_effector::ENABLE]),
    ("buoyancy_effector_2d.surface_offset", &["CanvasEdit_P2_BuoyancyOffset_0"]),
    ("buoyancy_effector_2d.density", &["CanvasEdit_P2_BuoyancyDensity_0"]),
    ("buoyancy_effector_2d.linear_drag", &["CanvasEdit_P2_BuoyancyLinearDrag_0"]),
    ("buoyancy_effector_2d.angular_drag", &["CanvasEdit_P2_BuoyancyAngularDrag_0"]),
    ("buoyancy_effector_2d.affected_layers", &[crate::physics_2d::buoyancy_effector::MASK]),
    ("sprite_shape_2d.enabled", &["Chk_SpriteShapeEnabled"]),
    ("sprite_shape_2d.control_points", &["Btn_SpriteShapeEditSpline"]),
    ("sprite_shape_2d.spline_detail_tolerance", &["Input_ShapeDetailTol"]),
    ("sprite_shape_2d.fill_enabled", &["Chk_ShapeFillEnabled"]),
    ("sprite_shape_2d.fill_sprite", &["ShapeFillSpritePickBtn"]),
    ("sprite_shape_2d.fill_color", &["OpenColor_ShapeFill"]),
    ("sprite_shape_2d.fill_pixels_per_unit_scale", &["Input_ShapeFillPpuScale"]),
    ("sprite_shape_2d.fill_uv_offset", &["Input_ShapeFillUvOffX", "Input_ShapeFillUvOffY"]),
    ("sprite_shape_2d.edge_enabled", &["Chk_ShapeEdgeEnabled"]),
    ("sprite_shape_2d.edge_sprite", &["ShapeEdgeSpritePickBtn"]),
    ("sprite_shape_2d.edge_color", &["OpenColor_ShapeEdge"]),
    ("sprite_shape_2d.edge_width", &["Input_ShapeEdgeWidth"]),
    ("sprite_shape_2d.edge_offset", &["Input_ShapeEdgeOffset"]),
    ("sprite_shape_2d.edge_uv_mode", &["Pick_ShapeEdgeUvMode"]),
    ("sprite_shape_2d.miter_limit", &["Input_ShapeMiterLimit"]),
    ("sprite_shape_2d.sorting_layer", &["ShapeSortingLayerPickBtn"]),
    ("sprite_shape_2d.order_in_layer", &["Input_ShapeOrderInLayer"]),
    ("sprite_shape_2d.light_mode", &["Pick_ShapeLightMode"]),
    ("tilemap.enabled", &["TilemapEnabledToggle"]), ("tilemap.cells", &["TilemapCellsOverrideRow"]),
];

pub(super) fn component_menu_id(key: &str, suffix: &str) -> String {
    if let Some(slot) = suffix.strip_prefix("Script_") { format!("ScriptMenu_{slot}") }
    else if key == "audio_source" { "CompMenu_AudioSrc".to_owned() }
    else { format!("CompMenu_{suffix}") }
}

pub(super) fn component_fold(key: &str) -> Option<String> {
    if key == "lod_group" { return Some(crate::inspector_lod_group::HEADER.into()); }
    if key == "rigid_body_2d" { return Some("P2FoldBody".into()); }
    if key == "collider_2d" { return Some("P2FoldCollider".into()); }
    if key == "buoyancy_effector_2d" { return Some(crate::physics_2d::buoyancy_effector::FOLD.into()); }
    if let Some(slot) = key.strip_prefix("scripts.") { return Some(format!("Fold_Script_{slot}")); }
    COMPONENTS.iter().find(|(component, _)| *component == key).map(|(_, fold)| format!("Fold_{fold}"))
}

const MESH_FOLDS: [(&str, super::PrefabMeshSection); 3] = [
    ("Fold_MeshFilter", super::PrefabMeshSection::Filter),
    ("Fold_Mesh", super::PrefabMeshSection::Renderer),
    ("Fold_Material", super::PrefabMeshSection::Material),
];

pub(super) fn destination_fold(key: &str) -> Option<String> {
    if let Some((fold, _)) = MESH_FOLDS.into_iter().find(|(_, section)| section.fields().contains(&key)) {
        return Some(fold.into());
    }
    if matches!(key, "camera_target_texture" | "camera_target_texture.target") { return Some("Fold_Camera".into()); }
    key.parse::<PrefabFieldId>().ok()?.component_key().and_then(component_fold)
}

// The standard horizontal slider uses a panel as its input surface.
pub(super) fn slider_target(name: &str) -> bool {
    name.starts_with("Slider_") && FIELDS.iter().chain(AUDIO_FIELDS).any(|(_, controls)| controls.contains(&name))
}

pub(super) fn field_controls(key: &str) -> Vec<String> {
    if let Some((_, controls)) = FIELDS.iter().chain(AUDIO_FIELDS).find(|(field, _)| *field == key) { return controls.iter().map(ToString::to_string).collect(); }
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
        "PrefabSelectBaseBtn" => super::base_path(app, state, node).is_some(),
        "PrefabSelectNestedChildBtn" => super::scene_position(&app.world, entity).is_some_and(|position| super::prefab_ops::nested_child_path(state, &position).is_some()),
        "PrefabRevertNestedPositionBtn" => super::scene_position(&app.world, entity)
            .is_some_and(|position| super::prefab_ops::can_revert_position(state, app, node, &position)),
        "PrefabUnpackBtn" => super::prefab_ops::can_unpack(state, app, node),
        "PrefabRescanSourceBtn" => !state.is_playing,
        "PrefabRevertAllBtn" | "PrefabRevertMenuBtn" => super::prefab_ops::can_revert_instance(state, app, node),
        _ if name.starts_with("Revert") => super::prefab_ops::can_revert_member(state, entity, node)
            && name.strip_prefix("RevertField_").is_none_or(|key| can_revert_row(state, app, entity, key)),
        _ => true,
    }
}

fn can_revert_row(state: &EditorState, app: &App, entity: Entity, key: &str) -> bool {
    use crate::inspector_image_fill_actions::slicing;
    text_gradient::field_editable(key, state, &app.world, entity)
        && (!matches!(key, slicing::CENTER_KEY | slicing::MULTIPLIER_KEY) || slicing::editable(state, app, entity).is_some())
}

fn locate(tree: &UiTree, name: &str) -> Option<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id)
}

pub(super) fn is_whole(key: &str) -> bool {
    key.parse::<PrefabFieldId>().is_ok_and(|field| field.component_key() == Some(key))
}

fn row_toggle(key: &str) -> bool {
    key.ends_with(".@enabled") || matches!(key, "mesh.enabled" | "rigid_body_2d.enabled" | "collider_2d.enabled" | "buoyancy_effector_2d.enabled" | "sprite_shape_2d.enabled")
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

fn field_row(tree: &UiTree, control: UiNodeId, key: &str, header: bool) -> UiNodeId {
    let mut row = tree.get(control).unwrap().parent.unwrap_or(control);
    if matches!(key, "tilemap.cells" | "canvas_renderer.cull_transparent_mesh" | "canvas_renderer.maskable") { row = control; }
    // property_rows puts a stacked control in a child row and its caption in a sibling heading.
    let stacked = tree.get(row).is_some_and(|controls| {
        controls.name.strip_suffix("::controls").is_some_and(|name| {
            controls.parent.and_then(|id| tree.get(id)).is_some_and(|group| group.name == name)
        })
    });
    if !header && (stacked || tree.get(row).is_some_and(|row| row.name.ends_with("::axes"))) {
        row = tree.get(row).unwrap().parent.unwrap_or(row);
    } else if !header && tree.get(row).and_then(|row| row.parent).is_some_and(|parent| tree.get(parent).unwrap().name.ends_with("RowGroup")) {
        row = tree.get(row).unwrap().parent.unwrap();
    }
    row
}

fn header_field(key: &str) -> bool {
    matches!(key, "active" | "name" | "is_static" | "tag" | "layer") || row_toggle(key)
}

pub(super) fn decorate_field(tree: &mut UiTree, app: &App, state: &EditorState, node: &PrefabInstanceNode, entity: Entity, width: f32, key: &str) {
    if let Some((_, controls)) = AUDIO_FIELDS.iter().find(|(field, _)| *field == key) {
        if node.overridden_fields.contains(key) {
            for &id in *controls {
                let Some(control) = locate(tree, id) else { continue; };
                let height = tree.get(control).unwrap().style.height.unwrap_or(20.0);
                strip(tree, control, id, -2.0, height);
                state.prefab_ui.field_hits.borrow_mut().push((id.into(), key.into()));
            }
        }
        return;
    }
    // Siblings on the shared B/I/U/S row must not inherit each other's override or context menu.
    if let Some(id) = crate::inspector_2d::text_style::line_control(key, entity) {
        if node.overridden_fields.contains(key) && let Some(button) = locate(tree, &id) {
            strip(tree, button, &id, -2.0, 22.0);
            state.prefab_ui.field_hits.borrow_mut().push((id, key.into()));
        }
        return;
    }
    let controls = field_controls(key);
    let Some(control) = controls.iter().find_map(|name| locate(tree, name)) else { return; };
    let placement = me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key)
        && (entity == node.instance_root || super::prefab_ops::nested_placement_locked(app, entity, key));
    let covered = !placement && node.overridden_fields.contains(key);
    if !covered && !placement { return; }
    let header = header_field(key);
    let row = field_row(tree, control, key, header);
    let name = tree.get(row).unwrap().name.clone();
    let can_revert = super::prefab_ops::can_revert_member(state, entity, node) && can_revert_row(state, app, entity, key);
    // These records span separate rows. Mark the additional rows, but keep one revert action per record.
    if matches!(key, "spot_light.color" | "camera.pixel_perfect_2d") {
        for id in &controls {
            let Some(other) = locate(tree, id) else { continue; };
            let other_row = field_row(tree, other, key, false);
            if other_row == row { continue; }
            let row_name = tree.get(other_row).unwrap().name.clone();
            let title = tree.get(other_row).unwrap().children.iter().copied().find(|id| tree.get(*id).unwrap().name.ends_with("::title")).unwrap_or(other_row);
            let height = tree.get(title).unwrap().style.height.unwrap_or(24.0);
            strip(tree, title, &row_name, -6.0, height);
            mark_label(tree, title, width < 230.0);
            state.prefab_ui.field_hits.borrow_mut().push((row_name, key.into()));
        }
    }
    let mut hits = state.prefab_ui.field_hits.borrow_mut();
    if !header {
        hits.push((name.clone(), key.into()));
        if let Some((slot, field)) = key.strip_prefix("scripts.").and_then(|key| key.split_once('.')) {
            hits.push((format!("ScriptProperty_{slot}_{field}"), key.into()));
        }
    }
    let control_name = tree.get(control).unwrap().name.clone();
    hits.extend(controls.iter().cloned().map(|id| (id, key.into())));
    let mut children = vec![row];
    while let Some(id) = children.pop() {
        let node = tree.get(id).unwrap();
        if id == row || !header && node.name.contains("::") {
            children.extend(node.children.iter().copied());
        }
        if !header && !node.name.contains("::") && id != row && !controls.contains(&node.name) && !matches!(node.name.as_str(), "ShapeFillLocateBtn" | "ShapeFillClearBtn" | "ShapeEdgeLocateBtn" | "ShapeEdgeClearBtn") { hits.push((node.name.clone(), key.into())); }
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
    let bar = strip(tree, anchor, strip_id, if header { -3.0 } else { -6.0 }, height);
    if key.starts_with("sprite_shape_2d.") { tree.set_style(bar, UiStyle { width: Some(2.0), fill_color: pk::IC_CANVAS, ..tree.get(bar).unwrap().style }); }
    if header {
        mark_label(tree, control, false);
        let label_id = match key { "is_static" => "InspStaticToggle::lbl", "tag" => "InspTag::l", "layer" => "InspLayer::l", _ => "" };
        if let Some(label) = locate(tree, label_id) {
            let style = tree.get(label).unwrap().style;
            tree.set_style(label, UiStyle { text_color: pk::HI, font: FontKind::SansSemibold, ..style });
        }
    } else {
        let compact_label = width < 230.0 && !key.starts_with("canvas_renderer.") && !matches!(key, crate::inspector_image_fill::gradient::KEY | text_gradient::KEY | text_gradient::TAGS_KEY);
        mark_label(tree, title.unwrap_or(row), compact_label);
    }
    if matches!(key, "is_static" | "tag" | "layer" | crate::inspector_image_fill::gradient::KEY) || row_toggle(key) || key == "name" && state.focused_input == FocusedInput::InspectorName { return; }
    let revert = format!("RevertField_{key}");
    let (text, icon, button_width) = if key == "tilemap.cells" { ("Revert Cells", None, 82.0) } else { ("", Some(ic::ROTATE_CCW), if key.starts_with("sprite_shape_2d.") { 20.0 } else { 18.0 }) };
    let target = title.unwrap_or(row);
    let target_style = tree.get(target).unwrap().style;
    if width < 230.0 && target_style.direction == FlexDir::Row && !header {
        tree.set_style(target, UiStyle { gap: 4.0, ..target_style });
        if key == "sprite.order_in_layer" && title.is_none() {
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
    let source = registered_source(app, node);
    let variant = source.and_then(|source| source.variant.as_ref());
    let is_variant = variant.is_some() || source.is_some_and(|source| source.variant_issue.is_some());
    use super::PrefabMeshSection;
    for (fold, section) in MESH_FOLDS {
        let Some(header) = locate(tree, fold) else { continue };
        // Presence is shown once on the renderer. The three existing menus handle their own sections.
        let whole = node.overridden_fields.contains("mesh") && section == PrefabMeshSection::Renderer;
        let changed = section.fields().iter().any(|&field| node.overridden_fields.contains(field));
        if whole || changed { strip(tree, header, fold, 0.0, 28.0); }
        if whole && source_record(app, node).is_some_and(|record| record.mesh.is_none()) {
            let badge = kit::text(tree, "Fold_Mesh::added_badge", "+ Added", 10.0, pk::PREFAB_BLUE, FontKind::SansSemibold, Some(43.0));
            tree.add_child(header, badge);
        }
        if is_variant && section == PrefabMeshSection::Renderer {
            attach_origin(tree, state, header, "mesh", origin_label(app, entity, "mesh"), false, width);
        }
    }
    let headers = tree.iter().filter_map(|(id, item)| {
        let (suffix, physics_key) = match item.name.as_str() {
            "Fold_Mesh" => return None,
            crate::inspector_lod_group::HEADER => ("LodGroup", Some("lod_group")),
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
        let menu_id = component_menu_id(&key, &suffix);
        if covered && !suffix.is_empty() && locate(tree, &menu_id).is_none() && !suffix.starts_with("Script_") {
            state.prefab_ui.menu_hits.borrow_mut().push((menu_id.clone(), key.clone()));
            button(tree, state, header, &menu_id, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        }
        if key == "tilemap" && let Some(body) = locate(tree, "Fold_TilemapBody").or_else(|| locate(tree, "TilemapBody")) {
            let row = kit::row(tree, "TilemapCellsOverrideRow", 24.0, 4.0, [0.0; 2]);
            label(tree, row, "TilemapCellsOverrideRow::lbl", if node.overridden_fields.contains("tilemap.cells") { "Painted Cells: Overridden" } else { "Painted Cells: Matches Prefab" }, pk::MUTED);
            tree.add_child(body, row);
        }
        if is_variant { attach_origin(tree, state, header, &key, origin_label(app, entity, &key), false, width); }
    }
    for key in ["is_static", "tag", "layer", "transform.translation", "rect_transform.anchored_position"] {
        decorate_field(tree, app, state, node, entity, width, key);
    }
    for key in &node.overridden_fields {
        if matches!(key.as_str(), "active" | "name" | "is_static" | "tag" | "layer" | "transform.translation" | "rect_transform.anchored_position") || is_whole(key) { continue; }
        decorate_field(tree, app, state, node, entity, width, key);
    }
    append_removed(tree, app, state, content, entity, node, is_variant);
    if is_variant {
        decorate_origins(tree, app, state, entity, node, width);
    }
    if let Some(variant) = variant { append_variant_keys(tree, app, state, content, entity, node, variant); }
}

fn decorate_origins(tree: &mut UiTree, app: &App, state: &EditorState, entity: Entity, node: &PrefabInstanceNode, width: f32) {
    let live_scripts = app.world.get::<me_script::model::ScriptComponents>(entity);
    let script_keys = live_scripts.into_iter().flat_map(|scripts| scripts.slots.iter()).flat_map(|slot| {
        let id = slot.slot_id;
        [format!("scripts.{id}.@script"), format!("scripts.{id}.@enabled")]
            .into_iter().chain(slot.fields.iter().map(move |field| format!("scripts.{id}.{}", field.name)))
    }).collect::<Vec<_>>();
    let controls = tree.iter().filter(|(_, node)| !node.name.contains("::")).map(|(id, node)| (node.name.clone(), id)).collect::<std::collections::HashMap<_, _>>();
    let keys = FIELDS.iter().map(|(key, _)| *key).chain(script_keys.iter().map(String::as_str));
    let mut occupied = std::collections::HashSet::new();
    for key in keys {
        if entity == node.instance_root && me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key) { continue; }
        let Some(control) = field_controls(key).iter().find_map(|name| controls.get(name).copied()) else { continue; };
        if !occupied.insert(control) { continue; }
        let header = header_field(key);
        let row = field_row(tree, control, key, header);
        attach_origin(tree, state, row, key, origin_label(app, entity, key), header, width);
    }
}

fn attach_origin(tree: &mut UiTree, state: &EditorState, row: UiNodeId, key: &str, origin: &str, named: bool, width: f32) {
    let caption = if named { format!("{} · {origin}", title(key)) } else { origin.into() };
    let id = format!("PrefabOrigin_{key}");
    let color = if matches!(origin, "Instance" | "Variant") { pk::PREFAB_BLUE } else { pk::MUTED };
    let style = tree.get(row).unwrap().style;
    let max = (width - 24.0).min(style.width.unwrap_or(width) - 8.0).max(0.0);
    let badge_width = (kit::measure(&caption, 10.0, FontKind::Sans) + 2.0).min(max);
    let badge = kit::text(tree, &id, &caption, 10.0, color, FontKind::Sans, Some(badge_width));
    if let Some(height) = style.height {
        let [left, top, right, bottom] = style.padding_sides();
        let badge_style = tree.get(badge).unwrap().style;
        tree.set_style(row, UiStyle { height: Some(height + 15.0), pad: Some([left, top, right, bottom + 15.0]), ..style });
        tree.set_style(badge, UiStyle { absolute_pos: Some([left.max(4.0), height]), ..badge_style });
    }
    tree.add_child(row, badge);
    if !is_whole(key) { state.prefab_ui.field_hits.borrow_mut().push((id, key.into())); }
}

fn append_variant_keys(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, variant: &RegisteredPrefabVariant) {
    let member = &node.source_entity_id;
    for key in variant.effective_keys.get(member).into_iter().flatten() {
        if locate(tree, &format!("PrefabOrigin_{key}")).is_some() || !field_controls(key.as_str()).is_empty() { continue; }
        let origin = origin_label(app, entity, key.as_str());
        let caption = if is_whole(key.as_str()) && origin == "Variant" && field_value(source_record(app, node), key) == "Absent" {
            format!("Variant Removed · {}", title(key.as_str()))
        } else {
            format!("{} · {origin}", title(key.as_str()))
        };
        origin_row(tree, state, content, key.as_str(), &caption, false);
    }
    for key in variant.dormant_keys.get(member).into_iter().flatten() {
        origin_row(tree, state, content, key.as_str(), &format!("Variant Pending · {}", title(key.as_str())), true);
    }
}

fn origin_row(tree: &mut UiTree, state: &EditorState, content: UiNodeId, key: &str, text: &str, pending: bool) {
    let id = format!("PrefabOrigin_{}{key}", if pending { "pending_" } else { "" });
    let row = kit::row(tree, format!("{id}::row"), 20.0, 0.0, [8.0; 2]);
    label(tree, row, &id, text, if pending { pk::WARN } else { pk::PREFAB_BLUE });
    tree.add_child(content, row);
    if !pending && !is_whole(key) { state.prefab_ui.field_hits.borrow_mut().push((id, key.into())); }
}

fn field_value(record: Option<&EntityRecord>, key: &PrefabFieldId) -> String {
    let value = record.and_then(|record| read_prefab_field(record, key).ok()).flatten();
    if is_whole(key.as_str()) { return if value.is_some() { "Present" } else { "Absent" }.into(); }
    let Some(value) = value else { return "—".into(); };
    if (key.as_str().ends_with(".color") || key.as_str().ends_with("_color")) && let Ok(rgba) = value.decode::<[f32; 4]>() {
        let [r, g, b, a] = rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
        return if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") };
    }
    value.as_ron().chars().take(60).collect()
}

pub(super) fn origin_status(app: &App, entity: Entity, node: &PrefabInstanceNode, key: &str) -> Option<String> {
    let key = key.strip_prefix("pending_").unwrap_or(key);
    let field = key.parse::<PrefabFieldId>().ok()?;
    let origin = origin_label(app, entity, key);
    if !resolved(node) { return Some(format!("{} · {origin} · Stored scene value", title(key))); }
    let variant = registered_source(app, node)?.variant.as_ref()?;
    let base = field_value(base_record(variant, node), &field);
    let direct = field_value(source_record(app, node), &field);
    let pending = variant.dormant_keys.get(&node.source_entity_id).is_some_and(|keys| keys.contains(&field));
    let variant_value = if pending {
        let op = variant.document.patches.iter().find(|patch| patch.source_entity_id == node.source_entity_id)
            .and_then(|patch| patch.fields.iter().find(|field| field.key == key)).map(|field| &field.op);
        match op {
            Some(PrefabVariantOp::Set(value)) => format!("Pending ({})", value.get_ron().chars().take(60).collect::<String>()),
            Some(PrefabVariantOp::Remove) => "Pending (Remove)".into(),
            None => "Pending".into(),
        }
    } else { direct };
    Some(format!("{} · {origin} | Base: {base} → Variant: {variant_value}", title(key)))
}

fn append_removed(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, node: &PrefabInstanceNode, is_variant: bool) {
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
        let text = if is_variant { title(&key) } else { format!("{} (Removed from Prefab)", title(&key)) };
        label(tree, row, &format!("{id}::lbl"), &text, pk::MUTED);
        button(tree, state, row, &format!("RevertRemovedComp_{key}"), "Revert", None, [52.0, 20.0], super::prefab_ops::can_revert_member(state, entity, node), false);
        let menu = super::apply::ghost_menu(&key);
        state.prefab_ui.menu_hits.borrow_mut().push((menu.clone(), key.clone()));
        button(tree, state, row, &menu, "", Some(ic::MORE_VERTICAL), [22.0, 22.0], true, false);
        tree.add_child(content, row);
        if is_variant { origin_row(tree, state, content, &key, "Instance Removed", false); }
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
