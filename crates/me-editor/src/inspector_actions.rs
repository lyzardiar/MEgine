//! Inspector interaction handlers: sliders, 3-part MeshFilter/MeshRenderer/Material controls,
//! Component `⋮` Context Menu (`Reset / Copy / Paste / Remove / Collapse / Expand`),
//! Dual-mode 3D Preview controls, Tag/Layer/Physics/Audio pickers, and numeric/name commits.

use crate::asset_db::{DiskAssetEntryMaterialExt, MaterialMapUi, material_inspector};
use crate::color_picker::{apply_color, current_color, SWATCHES};
use crate::state::{
    ColorTarget, CompKind, EditorState, FocusedInput,
    OpenMenu, PreviewMode, UNITY_LAYERS, UNITY_TAGS,
};
use crate::inspector_components::animator;
use header::Change;
use me_app::App;
use me_render::{Camera3D, SceneRenderer, ShadowCastingMode};
use me_scene::{SceneName, SceneOp, SceneStatic, SceneTag, TransactionBatch, transaction::CanvasComponentEdit};
use multi_components::Value;

pub(crate) mod components;
pub(crate) mod multi_components;
pub(crate) mod folds;
pub(crate) mod camera;
pub(crate) mod light3d;
pub(crate) mod mesh_renderer;
pub(crate) mod material;
pub(crate) mod fields;
pub(crate) mod field_ops;
pub(crate) mod header;
pub(crate) mod physics;
pub(crate) mod transforms;

#[cfg(test)]
mod header_tests;

pub fn comp_from_trigger(name: &str) -> Option<CompKind> {
    match name {
        "CompMenu_Transform" | "Fold_Transform" => Some(CompKind::Transform),
        "CompMenu_Sprite" | "Fold_Sprite" => Some(CompKind::Sprite),
        "CompMenu_UiImage" | "Fold_UiImage" => Some(CompKind::UiImage),
        "CompMenu_UiRawImage" | "Fold_UiRawImage" => Some(CompKind::UiRawImage),
        "CompMenu_UiText" | "Fold_UiText" => Some(CompKind::UiText),
        "CompMenu_UiButton" | "Fold_UiButton" => Some(CompKind::UiButton),
        "CompMenu_Canvas" | "Fold_Canvas" => Some(CompKind::UiCanvas),
        "CompMenu_CanvasScaler" | "Fold_CanvasScaler" => Some(CompKind::CanvasScaler),
        "CompMenu_CanvasGroup" | "Fold_CanvasGroup" => Some(CompKind::CanvasGroup),
        "CompMenu_UiMask" | "Fold_UiMask" => Some(CompKind::UiMask),
        crate::canvas_layout_actions::ELEMENT_MENU | crate::canvas_layout_actions::ELEMENT_FOLD => Some(CompKind::LayoutElement),
        crate::canvas_layout_actions::GROUP_MENU | crate::canvas_layout_actions::GROUP_FOLD => Some(CompKind::LayoutGroup),
        crate::canvas_layout_actions::content_fit::MENU | crate::canvas_layout_actions::content_fit::FOLD => Some(CompKind::ContentSizeFitter),
        crate::canvas_layout_actions::aspect::MENU | crate::canvas_layout_actions::aspect::FOLD => Some(CompKind::AspectRatioFitter),
        "CompMenu_MeshFilter" | "Fold_MeshFilter" => Some(CompKind::MeshFilter),
        "CompMenu_MeshRenderer" | "Fold_Mesh" => Some(CompKind::MeshRenderer),
        "CompMenu_Material" | "Fold_Material" => Some(CompKind::Material),
        "CompMenu_DirLight" | "Fold_DirLight" | "Fold_Light" => Some(CompKind::DirectionalLight),
        "CompMenu_PointLight" | "Fold_PointLight" => Some(CompKind::PointLight),
        "CompMenu_SpotLight" | "Fold_SpotLight" => Some(CompKind::SpotLight),
        "CompMenu_Light2D" | "Fold_Light2D" => Some(CompKind::Light2D),
        "CompMenu_UiShadow" | "Fold_UiShadow" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Shadow)),
        "CompMenu_UiOutline" | "Fold_UiOutline" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Outline)),
        "CompMenu_ShadowCaster2D" | "Fold_ShadowCaster2D" => Some(CompKind::ShadowCaster2D),
        "CompMenu_Camera" | "Fold_Camera" => Some(CompKind::Camera),
        "CompMenu_RigidBody" | "Fold_RigidBody" => Some(CompKind::RigidBody),
        "CompMenu_Collider" | "Fold_Collider" => Some(CompKind::Collider),
        crate::inspector_components::physics_3d::advanced::MENU | crate::inspector_components::physics_3d::advanced::FOLD => Some(CompKind::CharacterController3D),
        "P2BodyMenu" | "P2FoldBody" => Some(CompKind::RigidBody2D),
        "P2ColliderMenu" | "P2FoldCollider" => Some(CompKind::Collider2D),
        "CompMenu_AudioSrc" | "Fold_Audio" => Some(CompKind::AudioSource),
        "CompMenu_AudioLst" | "Fold_AudioLst" => Some(CompKind::AudioListener),
        "CompMenu_Timeline" | "Fold_Timeline" => Some(CompKind::Timeline),
        "CompMenu_Animator" | "Fold_Animator" => Some(CompKind::Animator),
        "CompMenu_NavSurface3D" | "Fold_NavSurface3D" => Some(CompKind::NavSurface3D),
        "CompMenu_NavAgent3D" | "Fold_NavAgent3D" => Some(CompKind::NavAgent3D),
        "CompMenu_NavLink3D" | "Fold_NavLink3D" => Some(CompKind::NavLink3D),
        "CompMenu_NavObstacle3D" | "Fold_NavObstacle3D" => Some(CompKind::NavObstacle3D),
        _ => crate::inspector_pro::extended_menu::comp_from_trigger(name)
            .or_else(|| crate::inspector_standard_control_actions::Kind::ALL.into_iter().find(|k| name == k.header().0 || name == k.header().3).map(CompKind::Standard))
            .or_else(|| crate::inspector_canvas_control_actions::Control::ALL.into_iter().find(|k| name == k.fold_id() || name == k.menu_id()).map(CompKind::CanvasControl)),
    }
}

pub fn apply_inspector_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if crate::color_picker::hdr::slider(id, t, state, app) {
        return true;
    }
    if matches!(id, "Slider_ColorR" | "Slider_ColorG" | "Slider_ColorB" | "Slider_ColorA") {
        let mut c = current_color(app, state);
        let channel = match id { "Slider_ColorR" => 0, "Slider_ColorG" => 1, "Slider_ColorB" => 2, _ => 3 };
        let scale = if channel < 3 && crate::color_picker::hdr::is_hdr_target_in(state, app) {
            c[0].max(c[1]).max(c[2]).max(1.0)
        } else {
            1.0
        };
        c[channel] = if channel == 3 { t.clamp(0.0, 1.0) } else { t * scale };
        if !crate::color_picker::apply_selection(app, state, c, crate::color_picker::only_channel(channel)) { apply_color(app, state, c); }
        return true;
    }

    if crate::asset_db::typed_material::editor::slider(id, t, state) {
        return true;
    }
    if material_inspector::active(state) {
        if material_inspector::slider(id, t, state) { return true; }
        return fields::set(state, app, id, t, true);
    }
    if material_inspector::changed_target(state) { return true; }
    if crate::mesh_inspector::shader_props::slider(id, t, state, app) { return true; }

    let single = state.inspected_entities().len() == 1;
    if (id.starts_with("Slider_Sun") || single) && light3d::slider(id, t, state, app) { return true; }
    if single && let Some(e) = state.inspected_entity() {
        if let Some(field) = id.strip_prefix("Slider_Spot") {
            if !t.is_finite() { return true; }
            let t = t.clamp(0.0, 1.0);
            let Some(mut light) = light3d::spot_slider_origin(state, app, e) else { return false };
            match field {
                "Red" => light.color[0] = t,
                "Green" => light.color[1] = t,
                "Blue" => light.color[2] = t,
                "Intensity" => light.intensity = t * 100.0,
                "Range" => light.range = 0.05 + t * 59.95,
                "InnerAngle" => { light.inner_angle_deg = t * 179.0; light.outer_angle_deg = light.outer_angle_deg.max(light.inner_angle_deg); }
                "OuterAngle" => light.outer_angle_deg = 1.0 + t * 178.0,
                "ShadowBias" => light.shadow_bias = t * 0.05,
                "ShadowNear" => light.shadow_near = 0.05 + t * 1.95,
                _ => return false,
            }
            light3d::set_spot(state, app, e, light);
            return true;
        }
        if camera::slider(state, app, e, id, t) { return true; }
        if material::slider(state, app, e, id, t) { return true; }
    }
    if crate::inspector_environment_3d::slider(id, t, state, app) { return true; }
    if crate::inspector_terrain_3d::slider(id, t, state, app) { return true; }
    if crate::inspector_wave12_actions::slider(id, t, state, app) || crate::inspector_wave13::slider(id, t, state, app) { return true; }
    if crate::inspector_advanced_pbr::slider(id, t, state, app) { return true; }
    if crate::inspector_morph_targets::slider(id, t, state, app) { return true; }
    if crate::inspector_timeline_director::slider(id, t, state, app) { return true; }
    animator::slider(state, app, id, t) || fields::set(state, app, id, t, true)
}

pub fn handle_inspector_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> bool {
    let mut renderer = renderer;
    if crate::inspector_pro::actions::command(name, state, app) { return true; }
    if crate::inspector_2d::sprite_browser::texture_command(state, app, name, renderer.as_deref_mut()) { return true; }
    if components::paste_as_new::command(name, state, app) { return true; }
    if crate::inspector_environment_3d::command(name, state, app) { return true; }
    if crate::inspector_terrain_3d::command(name, state, app) { return true; }
    if crate::inspector_wave12_actions::command(name, state, app) || crate::inspector_wave13::command(name, state, app) { return true; }
    if crate::inspector_advanced_pbr::command(name, state, app) { return true; }
    if crate::inspector_morph_targets::command(name, state, app) { return true; }
    if crate::inspector_humanoid::command(name, state, app) { return true; }
    if crate::inspector_timeline_director::command(name, state, app) { return true; }
    if crate::mesh_import_inspector::command(name, state, app) { return true; }
    if crate::surface_preview::command(name, state, app) { return true; }
    if crate::asset_db::typed_material::command(name, state, app) { return true; }
    if material_inspector::command(state, app, name, renderer.as_deref_mut()) { return true; }
    if crate::color_picker::hdr::command(name, state, app) { return true; }
    if crate::mesh_inspector::shader_props::command(name, state, app) { return true; }
    if let Some(preset) = crate::asset_db::typed_material::editor::preset_from_id(name, "MatPreset_") {
        if let Some(e) = state.inspected_entity() && material::editable(state, app, e) {
            let mut next = *app.world.get::<me_render::MeshRenderer>(e).unwrap();
            let adv = crate::asset_db::typed_material::editor::apply_preset_to_mesh(preset, &mut next);
            fields::mesh(state, app, e, |m| {
                m.shading_model = next.shading_model;
                m.base_color = next.base_color;
                m.metallic = next.metallic;
                m.roughness = next.roughness;
                m.emissive = next.emissive;
                m.normal_scale = next.normal_scale;
                m.double_sided = next.double_sided;
                m.transparent = next.transparent;
                m.alpha_cutoff = next.alpha_cutoff;
            });
            if adv.is_some() || app.world.get::<me_render::AdvancedPbr3D>(e).is_some() {
                crate::inspector_advanced_pbr::set_advanced_pbr(state, app, e, adv, "Apply Material Preset");
            }
        }
        return true;
    }
    if let Some(fold) = ["MatSec_SurfaceOptions", "MatSec_SurfaceInputs", "MatSec_Tiling", "MatSec_Emission"].into_iter().find(|&id| id == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if name == "MatUvResetBtn" {
        if let Some(e) = state.inspected_entity() && material::editable(state, app, e) {
            fields::mesh(state, app, e, |m| {
                m.uv_tiling = [1.0, 1.0];
                m.uv_offset = [0.0, 0.0];
            });
        }
        return true;
    }
    if animator::command(state, app, name) { return true; }
    if light3d::clear_shadow(name, state, app) { return true; }
    if crate::inspector_raw_image::tint_command(name, state, app) { return true; }
    if crate::rig_3d::command(name, state, app) || crate::skinning_3d::command(name, state, app, renderer.as_deref_mut()) { return true; }
    if crate::inspector_ragdoll_3d::command(name, state, app) { return true; }
    if (name.starts_with("CompMenu_") || crate::inspector_canvas_control_actions::Control::ALL.iter().any(|k| k.menu_id() == name))
        && let Some(kind) = comp_from_trigger(name)
    {
        components::set_context(state, kind);
        state.context_anchor_id = name.to_owned();
        state.open_menu = OpenMenu::CompContext;
        return true;
    }

    if let Some(target) = crate::canvas_color::CanvasColor::from_trigger(name).filter(|target| target.inspector_owned()) {
        crate::color_picker::open_canvas_picker(app, state, target);
        return true;
    }
    if let Some(target) = match name {
        "OpenColor_Base" => Some(ColorTarget::BaseColor),
        "OpenColor_Emissive" => Some(ColorTarget::Emissive),
        "OpenColor_Light" | "OpenColor_DirLight" | "OpenColor_PointLight" => light3d::color_target(name, state, app),
        "OpenColor_Directional" => Some(ColorTarget::DirectionalColor),
        "OpenColor_Spot" => Some(ColorTarget::SpotColor),
        "OpenColor_Camera" => {
            let Some(e) = state.inspected_entity().filter(|&e| camera::editable(state, app, e)) else { return true; };
            Some(ColorTarget::CameraClear(e))
        }
        id => crate::canvas_color::CanvasColor::from_trigger(id).map(ColorTarget::Canvas),
    } {
        crate::color_picker::cancel_canvas_picker(app, state);
        if matches!(target, ColorTarget::BaseColor | ColorTarget::Emissive) && !material_inspector::active(state) {
            let Some(owner) = crate::color_picker::material_selection_owner(app, state) else { return true };
            state.skin_ui.mesh_menu_owner = Some((OpenMenu::ColorPicker, owner));
        }
        if matches!(target, ColorTarget::Canvas(crate::canvas_color::CanvasColor::DropZone(_)))
            && state.inspected_entity().is_none_or(|e| !crate::inspector_drag_drop_actions::editable(state, e) || app.world.get::<me_scene::UiDropZone>(e).is_none()) { return true; }
        if let ColorTarget::Canvas(crate::canvas_color::CanvasColor::Standard(color)) = target && !color.editable(state, app) { return true; }
        if state.open_menu == OpenMenu::ColorPicker && state.color_target.as_ref() == Some(&target) {
            state.open_menu = OpenMenu::None;
        } else {
            state.color_target = Some(target);
            state.open_menu = OpenMenu::ColorPicker;
        }
        return true;
    }

    if let Some(idx) = name.strip_prefix("ColorSwatch_").and_then(|s| s.parse::<usize>().ok())
        && let Some(&sw) = SWATCHES.get(idx)
    {
        if !crate::color_picker::cancel_stale_canvas_picker(app, state) && state.color_target.is_some() {
            apply_color(app, state, sw);
            state.open_menu = OpenMenu::ColorPicker;
        }
        return true;
    }

    match name {
        "InspLockBtn" => {
            let asset = match crate::inspector_panel::asset_lock::target(state) {
                Ok(asset) => asset,
                Err(reason) => {
                    state.status_message = reason.into();
                    return true;
                }
            };
            crate::inspector_2d::adaptive::cancel(state);
            if state.inspected_entities() != state.selected_entities() {
                crate::state::audio::input::leave_entity(state);
                crate::inspector_particle_2d::on_selection(state);
                crate::inspector_particle_3d::discard(state);
                state.particle_preview.reset_3d_context(app, state.inspected_entity());
                state.particle_preview.reset_3d_context(app, state.selected);
            }
            crate::color_picker::cancel_canvas_picker(app, state);
            state.inspector_locked = !state.inspector_locked;
            state.locked_entity = if state.inspector_locked && asset.is_none() { state.selected } else { None };
            state.locked_asset = asset;
            state.selections.locked = if state.inspector_locked { state.capture_selection() } else { Default::default() };
            state.render_target_layers_inspector.invalidate_changed_targets(state.inspected_entities());
            state.texture_inspector.invalidate_changed_target(state);
            state.close_menus();
            return true;
        }
        "InspUniformScaleBtn" => {
            state.uniform_scale_lock = !state.uniform_scale_lock;
            return true;
        }
        "ToggleMatPreviewBtn" | "PreviewHeaderBar" => {
            state.show_material_preview = !state.show_material_preview;
            if !state.show_material_preview { crate::inspector_skinned_3d::pause_preview(state); }
            return true;
        }
        "GlbExpandPreview" => {
            state.show_material_preview = true;
            return true;
        }
        "PreviewMode_Mesh" => { state.preview_mode = PreviewMode::Mesh; return true; }
        "PreviewMode_Mat" => {
            if crate::inspector_skinned_3d::preview_model(state).is_none() || crate::inspector_skinned_3d::show_material_mode_buttons(state) {
                state.preview_mode = PreviewMode::Material;
            }
            return true;
        }
        id if let Some(mode) = crate::mesh_inspector::preview_shading(id) => {
            state.preview_debug = mode;
            return true;
        }
        "PrevPrimBtn" => {
            state.preview_primitive = crate::mesh_inspector::next_preview_primitive(state.preview_primitive);
            return true;
        }
        "PrevLightBtn" => {
            state.preview_light_preset = crate::mesh_inspector::next_preview_light(state.preview_light_preset);
            return true;
        }
        "PrevResetOrbitBtn" => {
            [state.preview_yaw, state.preview_pitch, state.preview_zoom] = EditorState::PREVIEW_ORBIT;
            state.preview_light_yaw = 0.0;
            state.preview_light_pitch = 0.0;
            return true;
        }
        "Fold_Transform" => { state.fold_transform = !state.fold_transform; return true; }
        "Fold_MeshFilter" => { state.fold_mesh_filter = !state.fold_mesh_filter; return true; }
        "Fold_Mesh" => { state.fold_mesh = !state.fold_mesh; return true; }
        id if let Some(group) = crate::mesh_inspector::RENDERER_GROUPS.into_iter().find(|group| *group == id) => {
            if !state.fold_mesh && state.inspected_entity().is_some_and(|entity| app.world.get::<me_render::MeshRenderer>(entity).is_some())
                && !state.canvas_fields_folded.remove(group)
            {
                state.canvas_fields_folded.insert(group);
            }
            return true;
        }
        "Fold_Material" => { state.fold_material = !state.fold_material; return true; }
        "Fold_SpotLight" => { state.fold_light = !state.fold_light; return true; }
        "Fold_Light" | "Fold_DirLight" => { state.fold_directional_light = !state.fold_directional_light; return true; }
        "Fold_PointLight" => { state.fold_point_light = !state.fold_point_light; return true; }
        "DirLightType" | "PointLightType" | "SpotLightType" => {
            state.context_comp = Some(match name { "DirLightType" => CompKind::DirectionalLight, "PointLightType" => CompKind::PointLight, _ => CompKind::SpotLight });
            state.open_menu = OpenMenu::LightTypePick;
            return true;
        }
        "Fold_Camera" => { state.fold_camera = !state.fold_camera; return true; }
        "Fold_Timeline" => { state.fold_timeline = !state.fold_timeline; return true; }
        "Fold_Animator" => { state.fold_animator = !state.fold_animator; return true; }
        "AssetOpenSelectedBtn" => {
            if state.project_sprite_slice == 0 && let Some(p) = state.selected_asset.clone() {
                state.open_asset(&p, app, renderer);
            }
            return true;
        }
        "SaveMatAssetBtn" => {
            state.save_authored_material_from_entity(app);
            return true;
        }
        "InspEntityName" => {
            if state.focused_input == FocusedInput::InspectorName { return true; }
            if let &[e] = state.inspected_entities() && !state.locked_entities.contains(&e.to_bits()) {
                state.insp_name_draft = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_default();
                crate::name_edit::begin(state, FocusedInput::InspectorName);
                state.name_edit.inspector_target = Some(e);
            }
            return true;
        }
        _ => {}
    }

    if let Some(idx) = name.strip_prefix("PickAlbTex_Asset_").and_then(|s| s.parse::<usize>().ok())
        && state.skin_ui.mesh_menu_owner.is_some_and(|(m, _)| m == OpenMenu::AlbedoTexPick)
    {
        if mesh_renderer::accept_menu(state, OpenMenu::AlbedoTexPick) {
            state.assign_project_texture(idx, false, app, renderer);
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("PickNormTex_Asset_").and_then(|s| s.parse::<usize>().ok())
        && state.skin_ui.mesh_menu_owner.is_some_and(|(m, _)| m == OpenMenu::NormalTexPick)
    {
        if mesh_renderer::accept_menu(state, OpenMenu::NormalTexPick) {
            state.assign_project_texture(idx, true, app, renderer);
        }
        return true;
    }

    if material_inspector::active(state)
        && let Some(id) = name.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()).filter(|&id| me_asset::ShadingModel::is_valid_id(id))
    {
        material_inspector::edit_mesh(state, |m| m.shading_model = id);
        return true;
    }

    let multiple = state.inspected_entities().len() > 1;
    let Some(e) = state.inspected_entity().or_else(|| state.inspected_entities().last().copied()) else { return false };
    if let Some((prefix, suffix)) = name.split_once('_') {
        let index = suffix.strip_prefix("Asset_").and_then(|s| s.parse::<usize>().ok());
        if matches!(prefix, "PickTimeline" | "PickAnimator") {
            let kind = if prefix == "PickTimeline" { CompKind::Timeline } else { CompKind::Animator };
            if let Some(path) = index.and_then(|i| state.asset_index.get(i)).map(|a| a.path.clone())
                && let Err(err) = state.apply_animation(e, kind, &path, app, crate::asset_db::animation::Destination::Field)
            { state.log("ERR", format!("Apply {} failed: {err}", kind.label())); }
            return true;
        }
        if prefix == "PickMaterial" {
            if let Some(path) = index.and_then(|i| state.asset_index.get(i)).filter(|a| a.is_material()).map(|a| a.path.clone())
                && let Err(err) = state.apply_material(&path, app, renderer)
            {
                state.log("ERR", format!("Apply '{}' failed: {err}", state.asset_rel(&path)));
            }
            return true;
        }
        if let Some(map) = crate::asset_db::MaterialMap::ALL.into_iter().find(|map| prefix == map.prefix()) {
            if let Some(idx) = index { state.assign_project_texture(idx, map, app, renderer); return true; }
            if suffix == "None" {
                let legacy_menu = match map {
                    crate::asset_db::MaterialMap::Base => Some(OpenMenu::AlbedoTexPick),
                    crate::asset_db::MaterialMap::Normal => Some(OpenMenu::NormalTexPick),
                    _ => None,
                };
                let from_legacy = legacy_menu.is_some_and(|m| state.skin_ui.mesh_menu_owner.is_some_and(|(open, _)| open == m));
                let has_project_map = state.inspected_entities().iter().any(|&t| {
                    app.world.get::<me_scene::MaterialMaps>(t).is_some_and(|m| m.get_map(map).is_some())
                });
                if !from_legacy || has_project_map {
                    if let Some(m) = legacy_menu && from_legacy && !mesh_renderer::accept_menu(state, m) {
                        return true;
                    }
                    let targets = state.inspected_entities().to_vec();
                    if let Err(err) = fields::materials(state, app, &targets, |m, maps| { map.set(m, 0); maps.set_map(map, None); }) { state.log("ERR", err); }
                    return true;
                }
            }
        }
    }
    if name.starts_with("LightType_") { multi_components::change_light(name, state, app); return true; }
    if field_ops::handle_multi_command(name, state, app) { return true; }
    if state.context_comp == Some(CompKind::NavSurface3D) && matches!(name, "CompCtx_Reset" | "CompCtx_Remove") {
        if multiple {
            state.status_message = "Multi-object editing not supported for NavMesh Surface 3D.".into();
            return true;
        }
        if state.inspected_entity() == Some(e) && let Some(current) = app.world.get::<me_scene::NavMeshSurface3D>(e) {
            let (surface, label) = if name == "CompCtx_Remove" {
                (None, "Remove NavMesh Surface 3D")
            } else {
                let surface = me_scene::NavMeshSurface3D { settings: Default::default(), enabled: true, ..current.clone() };
                (Some(surface), "Reset NavMesh Surface 3D")
            };
            if let Err(reason) = crate::nav_actions::set_surface(state, app, e, surface, label) {
                state.status_message = reason.into();
            }
        }
        return true;
    }
    if !multiple && let Some(kind) = state.context_comp
        && crate::inspector_pro::extended_menu::context_action(name, state, app, e, kind)
    { return true; }
    if !multiple && components::context(state, app, e, name) { return true; }
    if !multiple && name == "CamActiveToggle" && !camera::editable(state, app, e) { return true; }
    if !multiple && (mesh_renderer::command(state, app, e, name) || material::command(state, app, e, name)) { return true; }
    if !multiple && crate::state::tag_layers::assign(state, app, e, name) { return true; }
    if !multiple && crate::prefab_input::command(state, app, e, name) { return true; }
    if !multiple && let Some(kind @ (CompKind::AudioSource | CompKind::AudioListener)) = state.context_comp
        && let Some(action) = name.strip_prefix("CompCtx_")
        && crate::state::audio::actions::edit_component(state, app, e, &action.to_ascii_lowercase(), kind == CompKind::AudioListener)
    {
        if action == "Copy" { components::paste_as_new::record_copy(state, app, e, kind); }
        return true;
    }
    if name.starts_with("CompCtx_") && multi_components::context(name, state, app, e) { return true; }
    let locked = state.locked_entities.contains(&e.to_bits());
    match name {
        "InspActiveToggle" => {
            if multiple { header::apply(state, app, Change::ToggleActive, false); }
            else { state.toggle_entity_active(app, e); }
            return true;
        }
        "InspStaticToggle" => {
            if multiple { header::apply(state, app, Change::ToggleStatic, false); }
            else {
                let next = !app.world.get::<SceneStatic>(e).is_some_and(|value| value.0);
                let edit = CanvasComponentEdit::Static(Some(SceneStatic(next)));
                crate::canvas_ops::edit_components(state, app, e, "Set GameObject Static", [edit]);
            }
            return true;
        }
        "MrEnabledToggle" => fields::mesh(state, app, e, |m| m.enabled = !m.enabled),
        "MrRecvShadowsToggle" => fields::mesh(state, app, e, |m| m.receive_shadows = !m.receive_shadows),
        "MrDynOccToggle" => fields::mesh(state, app, e, |m| m.dynamic_occlusion = !m.dynamic_occlusion),
        "MatTransparentToggle" => fields::mesh(state, app, e, |m| m.transparent = !m.transparent),
        "MatDoubleSidedToggle" => fields::mesh(state, app, e, |m| m.double_sided = !m.double_sided),
        "SpotEnabledToggle" | "SpotShadowsToggle" => {
            if multiple {
                fields::edit_selection(state, app, CompKind::SpotLight, |v| {
                    if let Value::Spot(light) = v {
                        if name == "SpotEnabledToggle" { light.enabled = !light.enabled; } else { light.cast_shadows = !light.cast_shadows; }
                    }
                });
            } else {
                let Some(mut light) = app.world.get::<me_render::SpotLight>(e).copied() else { return false };
                if name == "SpotEnabledToggle" { light.enabled = !light.enabled; } else { light.cast_shadows = !light.cast_shadows; }
                light3d::set_spot(state, app, e, light);
            }
            return true;
        }
        "DirLightShadowsToggle" => {
            if multiple {
                fields::edit_selection(state, app, CompKind::DirectionalLight, |v| if let Value::Directional(l) = v { l.cast_shadows = !l.cast_shadows; });
            } else {
                light3d::toggle_shadows(state, app, e);
            }
            return true;
        }
        "CamActiveToggle" if !locked => {
            let Some(mut camera) = app.world.get::<Camera3D>(e).copied() else { return false; };
            camera.active = !camera.active;
            if !crate::inspector_camera_stack_2d::replacement_allowed(&app.world, e, &camera) {
                state.status_message = "Camera Stack requires an active orthographic camera".into();
                return true;
            }
            let op = SceneOp::SetCameraActive { entity_bits: e.to_bits(), active: camera.active };
            state.commit_tx(app, TransactionBatch { label: "Set Camera Active".into(), ops: vec![op] });
            return true;
        }
        "TlPlayToggle" => { crate::legacy_animation::toggle_preview(state, app); return true; }
        "TlLoopToggle" => {
            crate::legacy_animation::edit_timeline(state, app, "Set Timeline looping", |tl| tl.looping = !tl.looping);
            return true;
        }
        "TlTransportLoop" => {
            fields::timeline(state, app, |tl| tl.looping = !tl.looping);
        }
        "CompCtx_Reset" | "CompCtx_Remove" if matches!(state.context_comp, Some(CompKind::NavAgent3D | CompKind::NavLink3D | CompKind::NavObstacle3D)) => {
            if components::current_owner(state, app) == Some(e) {
                if name == "CompCtx_Reset" { reset_component(state, app, e); } else { remove_component(state, app, e); }
            }
            return true;
        }
        "CompCtx_Reset" | "CompCtx_Remove" if matches!(state.context_comp, Some(CompKind::Timeline | CompKind::Animator)) => {
            if name == "CompCtx_Reset" { reset_component(state, app, e); } else { remove_component(state, app, e); }
            return true;
        }
        "CompCtx_Reset" | "CompCtx_Remove" if crate::inspector_graphic_effects::context(name, state, app, e) => return true,
        "CompCtx_Reset" | "CompCtx_Remove" if crate::lighting_2d_actions::component_context(name, state, app, e) => return true,
        "CompCtx_Reset" => reset_component(state, app, e),
        "CompCtx_Copy" | "CompCtx_Paste" => return true,
        "CompCtx_Remove" => remove_component(state, app, e),
        other => {
            if locked { return false; }
            if let Some(id) = other.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()).filter(|&id| me_asset::ShadingModel::is_valid_id(id)) {
                fields::edit_selection(state, app, CompKind::Material, |v| if let Value::Mesh(m, _) = v { m.shading_model = id; });
            } else if let Some(mode) = other.strip_prefix("ShadowMode_").and_then(|s| s.parse::<u8>().ok()).filter(|mode| *mode <= 3) {
                fields::edit_selection(state, app, CompKind::MeshRenderer, |v| if let Value::Mesh(m, _) = v { m.cast_shadows = ShadowCastingMode::from_u8(mode); });
            } else if let Some(i) = other.strip_prefix("SetTag_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&tag) = UNITY_TAGS.get(i)
            {
                if multiple {
                    header::apply(state, app, Change::Tag(tag), false);
                } else {
                    let current = app.world.get::<SceneTag>(e).map_or("Untagged", |value| value.0.as_str());
                    if current != tag {
                        let edit = CanvasComponentEdit::Tag(Some(SceneTag(tag.into())));
                        crate::canvas_ops::edit_components(state, app, e, "Set GameObject Tag", [edit]);
                    }
                }
                return true;
            } else if let Some(i) = other.strip_prefix("SetLayer_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&(lid, _)) = UNITY_LAYERS.get(i)
            {
                if multiple {
                    header::apply(state, app, Change::Layer(lid), false);
                } else if crate::inspector_components::physics_3d::has_physics(&app.world, e) {
                    crate::inspector_components::physics_3d::set_layer(state, app, e, lid);
                } else {
                    let op = SceneOp::SetSceneLayer { entity_bits: e.to_bits(), layer: lid };
                    let _ = state.commit_tx(app, TransactionBatch { label: "Set GameObject Layer".into(), ops: vec![op] });
                }
                return true;
            } else {
                return false;
            }
        }
    }
    true
}

fn reset_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    let Some(kind) = state.context_comp else { return };
    match kind {
        CompKind::RigidBody | CompKind::Collider => { crate::inspector_components::physics_3d::command("CompCtx_Reset", state, app); }
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Reset"); }
        CompKind::Timeline => {
            let value = crate::legacy_animation::default_timeline();
            crate::legacy_animation::set_timeline(state, app, e, Some(&value), "Reset Timeline Player");
        }
        CompKind::Animator => {
            let controller = multi_components::default_animator(app, e);
            crate::legacy_animation::set_controller(state, app, e, Some(&controller), "Reset Animator Controller");
        }
        CompKind::NavAgent3D => { crate::inspector_nav::edit_agent(state, app, e, Some(Default::default()), "Reset NavMesh Agent 3D"); }
        CompKind::NavLink3D => { crate::nav_actions::link::edit(state, app, e, Some(Default::default()), "Reset NavMesh Link 3D"); }
        CompKind::NavObstacle3D => { crate::inspector_nav::edit_obstacle(state, app, e, Some(Default::default()), "Reset NavMesh Obstacle 3D"); }
        _ => {}
    }
}

fn remove_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    let Some(kind) = state.context_comp else { return };
    match kind {
        CompKind::RigidBody | CompKind::Collider => { crate::inspector_components::physics_3d::command("CompCtx_Remove", state, app); }
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Remove"); }
        CompKind::Timeline => {
            crate::legacy_animation::set_timeline(state, app, e, None, "Remove Timeline Player");
        }
        CompKind::Animator => {
            crate::legacy_animation::set_controller(state, app, e, None, "Remove Animator Controller");
        }
        CompKind::NavAgent3D => { crate::inspector_nav::edit_agent(state, app, e, None, "Remove NavMesh Agent 3D"); }
        CompKind::NavLink3D => { crate::nav_actions::link::edit(state, app, e, None, "Remove NavMesh Link 3D"); }
        CompKind::NavObstacle3D => { crate::inspector_nav::edit_obstacle(state, app, e, None, "Remove NavMesh Obstacle 3D"); }
        _ => {}
    }
}

pub fn commit_inspector_name(state: &mut EditorState, app: &mut App) {
    state.focused_input = FocusedInput::None;
    let new_name = state.insp_name_draft.trim().to_owned();
    let &[e] = state.inspected_entities() else { return };
    if state.name_edit.inspector_target != Some(e) || state.locked_entities.contains(&e.to_bits()) { return; }
    if new_name.is_empty() || app.world.get::<SceneName>(e).is_some_and(|name| name.0 == new_name) {
        return;
    }
    let batch = TransactionBatch {
        label: "rename_entity".into(),
        ops: vec![SceneOp::SetName { entity_bits: e.to_bits(), name: new_name }],
    };
    let _ = state.commit_tx(app, batch);
}

fn transform_number(app: &App, entity: me_ecs::Entity, field: &str, world_space: bool) -> Option<f32> {
    let (kind, axis) = field.split_once('_')?;
    let row = match kind { "Pos" => 0, "Rot" => 1, "Scale" => 2, _ => return None };
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    transforms::common_in_space_for(&[entity], app, world_space)?[row][axis]
}

pub(crate) fn begin_transform_edit(state: &mut EditorState, app: &App, field: &str) {
    let Some(entity) = state.inspected_entity() else { return; };
    if field.starts_with("Pos_") && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation") {
        state.status_message = "Nested placement is locked in the scene".into();
        return;
    }
    let Some(value) = transform_number(app, entity, field, state.inspector_pro.transform_world_space) else { return; };
    state.transform_number_owner = Some(entity);
    crate::name_edit::begin_number(state, field, crate::insp_widgets::fmt_num(value), false);
}

pub(crate) fn begin_number_edit(state: &mut EditorState, app: &App, field: &str) {
    let targets = state.inspected_entities();
    let blocked = if targets.len() > 1 { targets.iter().any(|e| state.locked_entities.contains(&e.to_bits())) }
        else { state.inspected_entity().is_none_or(|e| state.locked_entities.contains(&e.to_bits())) };
    if blocked && !material_inspector::active(state) { return; }
    let draft = if let Some(axis) = transforms::Axis::parse(field) {
        state.transform_number_owner = state.inspected_entity();
        axis.draft(state, app)
    } else if field == "MultiSortingGroupOrder_Val" {
        if state.inspected_entities().is_empty() || state.is_playing
            || state.inspected_entities().iter().any(|&e| app.world.get::<me_render::SortingGroup>(e).is_none())
        { return; }
        header::common(state, app, |a, e| a.world.get::<me_render::SortingGroup>(e).map(|g| g.order_in_layer)).flatten()
            .map_or_else(|| Some(transforms::MIXED.into()), |v| Some(v.to_string()))
    } else if let Some(param) = animator::number(field) { param.read(state, app) }
        else if let Some(number) = physics::Number::parse(field) { number.draft(state, app) }
        else { fields::draft(state, app, field) };
    let Some(draft) = draft else { return; };
    crate::name_edit::begin_number(state, field, draft, true);
}

pub(crate) fn finite_number(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|value| value.is_finite())
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NumberEdit { Set(f32), Add(f32), Multiply(f32), Divide(f32), Expr(String) }

impl NumberEdit {
    pub(crate) fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() { return None; }
        if let Some((operator, operand)) = trimmed.split_once('=') {
            if let Some(value) = finite_number(operand) {
                return match operator.trim() {
                    "+" => Some(Self::Add(value)),
                    "-" => Some(Self::Add(-value)),
                    "*" => Some(Self::Multiply(value)),
                    "/" if value != 0.0 => Some(Self::Divide(value)),
                    _ => None,
                };
            }
            return crate::inspector_pro::expr::is_valid_expr(trimmed).then(|| Self::Expr(trimmed.to_owned()));
        }
        if let Some(value) = finite_number(trimmed) {
            return Some(Self::Set(value));
        }
        crate::inspector_pro::expr::is_valid_expr(trimmed).then(|| Self::Expr(trimmed.to_owned()))
    }

    pub(crate) fn resolve_for(&self, current: f32, index: usize, count: usize, seed: u64) -> Option<f32> {
        let next = match self {
            Self::Set(v) => *v,
            Self::Add(v) => current + *v,
            Self::Multiply(v) => current * *v,
            Self::Divide(v) => if *v == 0.0 { return None; } else { current / *v },
            Self::Expr(expr) => {
                return crate::inspector_pro::expr::eval_expr(
                    expr,
                    crate::inspector_pro::expr::EvalContext { current, index, count, seed },
                );
            }
        };
        next.is_finite().then_some(next)
    }

    pub(crate) fn resolve(&self, current: f32) -> Option<f32> {
        self.resolve_for(current, 0, 1, 0)
    }
}

pub(crate) fn resolve_number(input: &str, current: f32) -> Option<f32> {
    NumberEdit::parse(input)?.resolve(current)
}

pub(crate) fn valid_number(field: &str, state: &EditorState) -> bool {
    let input = &state.numeric_draft;
    if crate::timeline_curves::is_number_field(field) { return crate::timeline_curves::valid_number(field, input); }
    if crate::lighting_panel::probe::is_field(field) { return crate::lighting_panel::probe::valid_field(field, input); }
    if light3d::shadow_number(field).is_some() {
        return state.canvas_replace_draft && input == light3d::SHADOW_DEFAULT_TEXT || NumberEdit::parse(input).is_some();
    }
    if input == transforms::MIXED && state.canvas_replace_draft { return true; }
    if input.contains('=') {
        return (transforms::Axis::parse(field).is_some() || physics::Number::parse(field).is_some() || fields::supports(field))
            && NumberEdit::parse(input).is_some();
    }
    let is_plain = finite_number(input).is_some();
    let is_expr = !is_plain && crate::inspector_pro::expr::is_valid_expr(input);
    if field == "Slider_MultiMaskCutoff_Val" {
        return crate::inspector_2d::inspector_ui_mask_actions::parse_cutoff(input).is_some() || is_expr;
    }
    if let Some(number) = physics::Number::parse(field) {
        return number.validate(input).is_ok() || is_expr;
    }
    if fields::whole_number(field) {
        return if is_plain {
            crate::state::audio::actions::parse_number("AudioEdit_Priority", input).is_some()
        } else {
            is_expr
        };
    }
    if matches!(animator::number(field), Some(animator::Number::Int(_))) {
        return input.trim().parse::<i32>().is_ok() || is_expr;
    }
    is_plain || is_expr
}

pub(crate) fn scaled_axes(scale: [f32; 3], axis: usize, value: f32, linked: bool) -> [f32; 3] {
    if linked && scale == [0.0; 3] && value.is_finite() { return [value; 3]; }
    crate::controls_ctx::edit_scale_axis(scale, axis, value, linked && scale[axis] != 0.0).unwrap_or(scale)
}

pub(crate) fn clear_stale_number_draft(state: &mut EditorState) {
    if state.focused_input == FocusedInput::None && state.numeric_field.is_some() {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        state.transform_number_owner = None;
    }
}

pub fn commit_inspector_number(state: &mut EditorState, app: &mut App) {
    if state.numeric_field.as_deref().is_some_and(|field| crate::insp_widgets::is_number_field(field) && !valid_number(field, state)) {
        state.status_message = format!("Invalid numeric expression: '{}'", state.numeric_draft.trim());
        return;
    }
    crate::name_edit::clear(state);
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    state.canvas_replace_draft = false;
    if crate::timeline_curves::commit_number(state, app, &field) { return; }
    if crate::lighting_panel::probe::commit_field(state, &field) { return; }
    if let Some(field) = light3d::shadow_number(&field) {
        if let Some(value) = NumberEdit::parse(&state.numeric_draft).and_then(|e| e.resolve(0.0)) {
            light3d::set_shadow_number(state, app, field, value);
        }
        return;
    }
    let value = NumberEdit::parse(&state.numeric_draft);
    if material::uv_field(&field) && state.skin_ui.uv_number.is_some() {
        material::commit_uv(state, app, &field, value);
        return;
    }
    if let Some(param) = animator::number(&field) { param.commit(state, app); return; }
    let Some(val) = value else { return };
    if field == "MultiSortingGroupOrder_Val" {
        field_ops::apply_multi_sorting_group_order(state, app, &val);
        return;
    }
    if let Some(number) = physics::Number::parse(&field) { number.commit(state, app, val); return; }
    if let Some(axis) = transforms::Axis::parse(&field) {
        if state.inspected_entities().len() == 1
            && let Some(owner) = state.transform_number_owner.take()
            && Some(owner) != state.inspected_entity()
        {
            return;
        }
        state.transform_number_owner = None;
        axis.apply(state, app, &val);
    } else {
        fields::apply_number(state, app, &field, val, false);
    }
}
