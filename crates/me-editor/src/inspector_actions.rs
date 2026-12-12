//! Inspector interaction handlers: sliders, 3-part MeshFilter/MeshRenderer/Material controls,
//! Component `⋮` Context Menu (`Reset / Copy / Paste / Remove / Collapse / Expand`),
//! Dual-mode 3D Preview controls, Tag/Layer/Physics/Audio pickers, and numeric/name commits.

use crate::color_picker::{apply_color, current_color, SWATCHES};
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ColorTarget, CompKind, EditorState, FocusedInput,
    OpenMenu, PreviewMode, UNITY_LAYERS, UNITY_TAGS,
};
use me_anim::AnimatorController;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{
    Camera3D, DebugViewMode, DirectionalLight, MeshRenderer, PointLight, SceneRenderer,
    ShadowCastingMode,
};
use me_scene::{SceneActive, SceneLayer, SceneName, SceneOp, SceneStatic, SceneTag, TransactionBatch};

pub fn comp_from_trigger(name: &str) -> Option<CompKind> {
    match name {
        "CompMenu_Transform" | "Fold_Transform" => Some(CompKind::Transform),
        "CompMenu_MeshFilter" | "Fold_MeshFilter" => Some(CompKind::MeshFilter),
        "CompMenu_MeshRenderer" | "Fold_Mesh" => Some(CompKind::MeshRenderer),
        "CompMenu_Material" | "Fold_Material" => Some(CompKind::Material),
        "CompMenu_DirLight" => Some(CompKind::DirectionalLight),
        "CompMenu_PointLight" => Some(CompKind::PointLight),
        "CompMenu_Light2D" | "Fold_Light2D" => Some(CompKind::Light2D),
        "CompMenu_UiShadow" | "Fold_UiShadow" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Shadow)),
        "CompMenu_UiOutline" | "Fold_UiOutline" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Outline)),
        "CompMenu_ShadowCaster2D" | "Fold_ShadowCaster2D" => Some(CompKind::ShadowCaster2D),
        "CompMenu_Camera" | "Fold_Camera" => Some(CompKind::Camera),
        "CompMenu_RigidBody" | "Fold_RigidBody" => Some(CompKind::RigidBody),
        "CompMenu_Collider" | "Fold_Collider" => Some(CompKind::Collider),
        "CompMenu_AudioSrc" | "Fold_Audio" => Some(CompKind::AudioSource),
        "CompMenu_AudioLst" | "Fold_AudioLst" => Some(CompKind::AudioListener),
        "CompMenu_Timeline" | "Fold_Timeline" => Some(CompKind::Timeline),
        "CompMenu_Animator" | "Fold_Animator" => Some(CompKind::Animator),
        "CompMenu_NavSurface3D" | "Fold_NavSurface3D" => Some(CompKind::NavSurface3D),
        "CompMenu_NavAgent3D" | "Fold_NavAgent3D" => Some(CompKind::NavAgent3D),
        "CompMenu_NavLink3D" | "Fold_NavLink3D" => Some(CompKind::NavLink3D),
        _ => None,
    }
}

pub fn apply_inspector_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(id, "Slider_ColorR" | "Slider_ColorG" | "Slider_ColorB" | "Slider_ColorA") {
        let mut c = current_color(app, state);
        match id {
            "Slider_ColorR" => c[0] = t,
            "Slider_ColorG" => c[1] = t,
            "Slider_ColorB" => c[2] = t,
            _ => c[3] = t,
        }
        apply_color(app, state, c);
        return true;
    }

    let Some(e) = state.inspected_entity() else { return false };
    if let Some(field) = id.strip_prefix("Slider_Spot") {
        let Some(mut light) = app.world.get::<me_render::SpotLight>(e).copied() else { return false };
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
        let op = me_scene::SceneOp::SetSpotLight { entity_bits: e.to_bits(), light };
        state.commit_tx(app, me_scene::TransactionBatch { label: "Edit Spot Light".into(), ops: vec![op] });
        return true;
    }
    if crate::prefab_input::slider(state, app, e, id, t) { return true; }
    match id {
        "Slider_Metallic" => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                m.metallic = t;
            }
        }
        "Slider_Roughness" => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                m.roughness = 0.04 + t * 0.96;
            }
        }
        "Slider_NormalScale" => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                m.normal_scale = t * 2.0;
            }
        }
        "Slider_LightIntensity" => {
            if let Some(mut dl) = app.world.get_mut::<DirectionalLight>(e) {
                dl.intensity = t * 10.0;
            } else if let Some(mut pl) = app.world.get_mut::<PointLight>(e) {
                pl.intensity = t * 40.0;
            }
        }
        "Slider_LightRange" => {
            if let Some(mut pl) = app.world.get_mut::<PointLight>(e) {
                pl.range = 0.5 + t * 59.5;
            }
        }
        "Slider_CamFov" => {
            if let Some(mut cam) = app.world.get_mut::<Camera3D>(e) {
                cam.fov_y_degrees = 20.0 + t * 100.0;
            }
        }
        "Slider_CamNear" => {
            if let Some(mut cam) = app.world.get_mut::<Camera3D>(e) {
                cam.near = 0.02 + t * 4.98;
            }
        }
        "Slider_CamFar" => {
            if let Some(mut cam) = app.world.get_mut::<Camera3D>(e) {
                cam.far = 20.0 + t * 1980.0;
            }
        }
        _ => return false,
    }
    state.scene_dirty = true;
    app.tick_edit_only();
    true
}

pub fn handle_inspector_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> bool {
    let mut renderer = renderer;
    if crate::inspector_raw_image::tint_command(name, state, app) { return true; }
    if crate::skinning_3d::command(name, state, app, renderer.as_deref_mut()) { return true; }
    if name.starts_with("CompMenu_")
        && let Some(kind) = comp_from_trigger(name)
    {
        state.context_comp = Some(kind);
        state.context_anchor_id = name.to_owned();
        state.open_menu = OpenMenu::CompContext;
        return true;
    }

    if let Some(target) = match name {
        "OpenColor_Base" => Some(ColorTarget::BaseColor),
        "OpenColor_Emissive" => Some(ColorTarget::Emissive),
        "OpenColor_Light" => Some(ColorTarget::LightColor),
        "OpenColor_Camera" => Some(ColorTarget::CameraClear),
        id => crate::canvas_color::CanvasColor::from_trigger(id).map(ColorTarget::Canvas),
    } {
        if matches!(target, ColorTarget::Canvas(crate::canvas_color::CanvasColor::DropZone(_)))
            && state.inspected_entity().is_none_or(|e| !crate::inspector_drag_drop_actions::editable(state, e) || app.world.get::<me_scene::UiDropZone>(e).is_none()) { return true; }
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
        apply_color(app, state, sw);
        state.open_menu = OpenMenu::ColorPicker;
        return true;
    }

    match name {
        "InspLockBtn" => {
            crate::inspector_2d::adaptive::cancel(state);
            if state.inspected_entity() != state.selected {
                crate::inspector_particle_2d::on_selection(state);
                crate::inspector_particle_3d::discard(state);
                state.particle_preview.reset_3d_context(app, state.inspected_entity());
                state.particle_preview.reset_3d_context(app, state.selected);
            }
            state.inspector_locked = !state.inspector_locked;
            state.locked_entity = if state.inspector_locked { state.selected } else { None };
            return true;
        }
        "InspUniformScaleBtn" => {
            state.uniform_scale_lock = !state.uniform_scale_lock;
            return true;
        }
        "ToggleMatPreviewBtn" => {
            state.show_material_preview = !state.show_material_preview;
            return true;
        }
        "PreviewMode_Mesh" => { state.preview_mode = PreviewMode::Mesh; return true; }
        "PreviewMode_Mat" => { state.preview_mode = PreviewMode::Material; return true; }
        "PrevShade_Lit" => { state.preview_debug = DebugViewMode::Lit; return true; }
        "PrevShade_Wire" => {
            state.preview_debug = if state.preview_debug == DebugViewMode::ShadedWireframe {
                DebugViewMode::Wireframe
            } else {
                DebugViewMode::ShadedWireframe
            };
            return true;
        }
        "PrevShade_Norm" => { state.preview_debug = DebugViewMode::Normal; return true; }
        "PrevResetOrbitBtn" => {
            state.preview_yaw = 0.42;
            state.preview_pitch = -0.22;
            state.preview_zoom = 1.0;
            return true;
        }
        "Fold_Transform" => { state.fold_transform = !state.fold_transform; return true; }
        "Fold_MeshFilter" => { state.fold_mesh_filter = !state.fold_mesh_filter; return true; }
        "Fold_Mesh" => { state.fold_mesh = !state.fold_mesh; return true; }
        "Fold_Material" => { state.fold_material = !state.fold_material; return true; }
        "Fold_Light" => { state.fold_light = !state.fold_light; return true; }
        "Fold_Camera" => { state.fold_camera = !state.fold_camera; return true; }
        "Fold_Timeline" => { state.fold_timeline = !state.fold_timeline; return true; }
        "Fold_Animator" => { state.fold_animator = !state.fold_animator; return true; }
        "CompCtx_ExpandAll" => { set_all_folds(state, false); return true; }
        "CompCtx_CollapseAll" => { set_all_folds(state, true); return true; }
        "AssetOpenSelectedBtn" => {
            if state.project_sprite_slice == 0 && let Some(p) = state.selected_asset.clone() {
                state.open_asset(&p, app, renderer);
            }
            return true;
        }
        "SaveMatAssetBtn" => {
            state.save_material_from_entity(app);
            return true;
        }
        "InspEntityName" => {
            if let Some(e) = state.inspected_entity() {
                state.insp_name_draft = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_default();
                state.focused_input = FocusedInput::InspectorName;
            }
            return true;
        }
        _ => {}
    }

    if let Some(idx) = name.strip_prefix("PickAlbTex_Asset_").and_then(|s| s.parse::<usize>().ok()) {
        state.assign_project_texture(idx, false, app, renderer);
        return true;
    }
    if let Some(idx) = name.strip_prefix("PickNormTex_Asset_").and_then(|s| s.parse::<usize>().ok()) {
        state.assign_project_texture(idx, true, app, renderer);
        return true;
    }

    let Some(e) = state.inspected_entity() else { return false };
    if state.context_comp == Some(CompKind::NavSurface3D) && matches!(name, "CompCtx_Reset" | "CompCtx_Remove") {
        if let Some(current) = app.world.get::<me_scene::NavMeshSurface3D>(e) {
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
    if crate::prefab_input::command(state, app, e, name) { return true; }
    if let Some(kind @ (CompKind::AudioSource | CompKind::AudioListener)) = state.context_comp
        && let Some(action) = name.strip_prefix("CompCtx_")
        && crate::state::audio::actions::edit_component(state, app, e, &action.to_ascii_lowercase(), kind == CompKind::AudioListener) { return true; }
    match name {
        "InspActiveToggle" => {
            let next = !app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
            app.world.entity_mut(e).insert(SceneActive(next));
            if !next && state.is_playing { me_scene::SceneScriptHost::invalidate_deactivated_particle_targets(&mut app.world, e); }
        }
        "InspStaticToggle" => {
            let next = !app.world.get::<SceneStatic>(e).map(|s| s.0).unwrap_or(false);
            app.world.entity_mut(e).insert(SceneStatic(next));
        }
        "MrEnabledToggle" => {
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.enabled = !mr.enabled;
            }
        }
        "MrRecvShadowsToggle" => {
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.receive_shadows = !mr.receive_shadows;
            }
        }
        "MrDynOccToggle" => {
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.dynamic_occlusion = !mr.dynamic_occlusion;
            }
        }
        "PickAlbTex_None" => {
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.albedo_tex = 0;
            }
        }
        "PickNormTex_None" => {
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.normal_tex = 0;
            }
        }
        "Shader_0" | "Shader_1" | "Shader_2" => {
            let sid = name.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.shading_model = sid;
            }
        }
        "ShadowMode_0" | "ShadowMode_1" | "ShadowMode_2" | "ShadowMode_3" => {
            let sm = name.strip_prefix("ShadowMode_").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
            if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                mr.cast_shadows = ShadowCastingMode::from_u8(sm);
            }
        }
        "SpotEnabledToggle" | "SpotShadowsToggle" => {
            let Some(mut light) = app.world.get::<me_render::SpotLight>(e).copied() else { return false };
            if name == "SpotEnabledToggle" { light.enabled = !light.enabled; } else { light.cast_shadows = !light.cast_shadows; }
            let op = me_scene::SceneOp::SetSpotLight { entity_bits: e.to_bits(), light };
            state.commit_tx(app, me_scene::TransactionBatch { label: "Edit Spot Light".into(), ops: vec![op] });
            return true;
        }
        "DirLightShadowsToggle" => {
            if let Some(mut dl) = app.world.get_mut::<DirectionalLight>(e) {
                dl.cast_shadows = !dl.cast_shadows;
            }
        }
        "CamActiveToggle" => {
            if let Some(mut cam) = app.world.get_mut::<Camera3D>(e) {
                cam.active = !cam.active;
            }
        }
        "TlPlayToggle" => { crate::legacy_animation::toggle_preview(state, app); return true; }
        "TlLoopToggle" => {
            crate::legacy_animation::edit_timeline(state, app, "Set Timeline looping", |tl| tl.looping = !tl.looping);
            return true;
        }
        "CompCtx_Reset" | "CompCtx_Remove" if matches!(state.context_comp, Some(CompKind::Timeline | CompKind::Animator)) => {
            if name == "CompCtx_Reset" { reset_component(state, app, e); } else { remove_component(state, app, e); }
            return true;
        }
        "CompCtx_Reset" | "CompCtx_Remove" if crate::inspector_graphic_effects::context(name, state, app, e) => return true,
        "CompCtx_Reset" | "CompCtx_Remove" if crate::lighting_2d_actions::component_context(name, state, app, e) => return true,
        "CompCtx_Reset" => reset_component(state, app, e),
        "CompCtx_Copy" => copy_component(state, app, e),
        "CompCtx_Paste" => paste_component(state, app, e),
        "CompCtx_Remove" => remove_component(state, app, e),
        other => {
            if let Some(mid) = other.strip_prefix("MatMesh_").and_then(|s| s.parse::<u32>().ok()) {
                if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
                    mr.mesh_id = mid;
                }
            } else if let Some(i) = other.strip_prefix("SetTag_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&tag) = UNITY_TAGS.get(i)
            {
                app.world.entity_mut(e).insert(SceneTag(tag.into()));
            } else if let Some(i) = other.strip_prefix("SetLayer_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&(lid, _)) = UNITY_LAYERS.get(i)
            {
                if crate::inspector_components::physics_3d::has_physics(&app.world, e) {
                    crate::inspector_components::physics_3d::set_layer(state, app, e, lid);
                    return true;
                }
                app.world.entity_mut(e).insert(SceneLayer(lid));
            } else {
                return false;
            }
        }
    }
    state.scene_dirty = true;
    app.tick_edit_only();
    true
}

fn set_all_folds(state: &mut EditorState, collapsed: bool) {
    state.graphic_effects.collapsed = [collapsed; 2];
    state.fold_transform = collapsed;
    state.fold_mesh_filter = collapsed;
    state.fold_mesh = collapsed;
    state.fold_material = collapsed;
    state.fold_light = collapsed;
    state.fold_camera = collapsed;
    state.fold_rigidbody = collapsed;
    state.fold_collider = collapsed;
    state.fold_audio = collapsed;
    state.audio.fold_listener = collapsed;
    state.audio.mixer_open = !collapsed;
    state.fold_timeline = collapsed;
    state.fold_animator = collapsed;
}

fn reset_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    let Some(kind) = state.context_comp else { return };
    let reason = crate::inspector_camera_follow_2d::actions::camera_remove_reason(state, app, kind);
    if !reason.is_empty() { state.log("WARN", reason); return; }
    match kind {
        CompKind::RigidBody | CompKind::Collider => { crate::inspector_components::physics_3d::command("CompCtx_Reset", state, app); return; }
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Reset"); return; }
        CompKind::Light2D | CompKind::ShadowCaster2D | CompKind::GraphicEffect(_) => return,
        CompKind::Transform => state.edit_transform(app, e, |t| *t = LocalTransform::IDENTITY, "reset_transform"),
        CompKind::MeshFilter => { if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) { m.mesh_id = 0; } }
        CompKind::MeshRenderer | CompKind::Material => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                let keep_id = m.mesh_id;
                *m = MeshRenderer { mesh_id: keep_id, ..Default::default() };
            }
        }
        CompKind::DirectionalLight => { app.world.entity_mut(e).insert(DirectionalLight::default()); }
        CompKind::PointLight => { app.world.entity_mut(e).insert(PointLight::default()); }
        CompKind::Camera => { app.world.entity_mut(e).insert(Camera3D::default()); }
        CompKind::AudioSource | CompKind::AudioListener => return,
        CompKind::Timeline => {
            let value = crate::legacy_animation::default_timeline();
            crate::legacy_animation::set_timeline(state, app, e, Some(&value), "Reset Timeline Player");
            return;
        }
        CompKind::Animator => {
            crate::legacy_animation::set_controller(state, app, e, Some(&AnimatorController::default_locomotion()), "Reset Animator Controller");
            return;
        }
        CompKind::NavAgent3D => { crate::inspector_nav::edit_agent(state, app, e, Some(Default::default()), "Reset NavMesh Agent 3D"); return; }
        CompKind::NavLink3D => { crate::nav_actions::link::edit(state, app, e, Some(Default::default()), "Reset NavMesh Link 3D"); return; }
        CompKind::NavSurface3D => return,
    }
    state.log("INFO", format!("Reset {}", kind.label()));
}

fn copy_component(state: &mut EditorState, app: &App, e: me_ecs::Entity) {
    match state.context_comp {
        Some(CompKind::Transform) => {
            state.copied_transform = app.world.get::<LocalTransform>(e).copied();
            state.log("INFO", "Copied Transform values");
        }
        Some(CompKind::MeshRenderer | CompKind::Material) => {
            state.copied_mesh_renderer = app.world.get::<MeshRenderer>(e).copied();
            state.log("INFO", "Copied MeshRenderer / Material values");
        }
        _ => {}
    }
}

fn paste_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    match state.context_comp {
        Some(CompKind::Transform) => {
            if let Some(cp) = state.copied_transform {
                state.edit_transform(app, e, |t| *t = cp, "paste_transform");
            }
        }
        Some(CompKind::MeshRenderer | CompKind::Material) => {
            if let Some(cp) = state.copied_mesh_renderer
                && let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e)
            {
                let keep_mesh = mr.mesh_id;
                *mr = MeshRenderer { mesh_id: keep_mesh, ..cp };
                state.log("INFO", "Pasted Material / MeshRenderer values");
            }
        }
        _ => {}
    }
}

fn remove_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    let Some(kind) = state.context_comp else { return };
    match kind {
        CompKind::RigidBody | CompKind::Collider => { crate::inspector_components::physics_3d::command("CompCtx_Remove", state, app); return; }
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Remove"); return; }
        CompKind::MeshFilter | CompKind::MeshRenderer => { app.world.entity_mut(e).remove::<MeshRenderer>(); }
        CompKind::DirectionalLight => { app.world.entity_mut(e).remove::<DirectionalLight>(); }
        CompKind::PointLight => { app.world.entity_mut(e).remove::<PointLight>(); }
        CompKind::Camera => { app.world.entity_mut(e).remove::<Camera3D>(); }
        CompKind::AudioSource | CompKind::AudioListener => return,
        CompKind::Timeline => {
            crate::legacy_animation::set_timeline(state, app, e, None, "Remove Timeline Player");
            return;
        }
        CompKind::Animator => {
            crate::legacy_animation::set_controller(state, app, e, None, "Remove Animator Controller");
            return;
        }
        CompKind::NavAgent3D => { crate::inspector_nav::edit_agent(state, app, e, None, "Remove NavMesh Agent 3D"); return; }
        CompKind::NavLink3D => { crate::nav_actions::link::edit(state, app, e, None, "Remove NavMesh Link 3D"); return; }
        CompKind::NavSurface3D => return,
        CompKind::Transform | CompKind::Material | CompKind::Light2D | CompKind::ShadowCaster2D | CompKind::GraphicEffect(_) => return,
    }
    state.log("INFO", format!("Removed {}", kind.label()));
}

pub fn commit_inspector_name(state: &mut EditorState, app: &mut App) {
    state.focused_input = FocusedInput::None;
    let new_name = state.insp_name_draft.trim().to_owned();
    let Some(e) = state.inspected_entity() else { return };
    if new_name.is_empty() {
        return;
    }
    let batch = TransactionBatch {
        label: "rename_entity".into(),
        ops: vec![SceneOp::SetName { entity_bits: e.to_bits(), name: new_name }],
    };
    let _ = state.commit_tx(app, batch);
}

fn transform_number(app: &App, entity: me_ecs::Entity, field: &str) -> Option<f32> {
    let transform = app.world.get::<LocalTransform>(entity)?;
    let (kind, axis) = field.split_once('_')?;
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    match kind {
        "Pos" => Some(transform.translation[axis]),
        "Rot" => Some(quat_to_euler_deg(transform.rotation)[axis]),
        "Scale" => Some(transform.scale[axis]),
        _ => None,
    }
}

pub(crate) fn begin_transform_edit(state: &mut EditorState, app: &App, field: &str) {
    let Some(entity) = state.inspected_entity() else { return; };
    if field.starts_with("Pos_") && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation") {
        state.status_message = "Nested placement is locked in the scene".into();
        return;
    }
    let Some(value) = transform_number(app, entity, field) else { return; };
    state.transform_number_owner = Some(entity);
    state.numeric_field = Some(field.into());
    state.numeric_draft = crate::insp_widgets::fmt_num(value);
    state.canvas_replace_draft = false;
    state.focused_input = FocusedInput::InspectorNumber;
}

pub(crate) fn finite_number(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|value| value.is_finite())
}

pub fn commit_inspector_number(state: &mut EditorState, app: &mut App) {
    let value = finite_number(&state.numeric_draft);
    if value.is_none() && state.numeric_field.as_deref().is_some_and(crate::insp_widgets::is_transform_axis) { return; }
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    let Some(val) = value else { return };
    if matches!(field.as_str(), "UvTile_X" | "UvTile_Y" | "UvOff_X" | "UvOff_Y") {
        if let Some(e) = state.inspected_entity() && let Some(mesh) = app.world.get::<MeshRenderer>(e) {
            let initial = [mesh.uv_tiling[0], mesh.uv_tiling[1], mesh.uv_offset[0], mesh.uv_offset[1]];
            let value = if field.starts_with("UvTile") { val.clamp(0.05, 64.0) } else { val };
            if crate::prefab_input::uv(state, app, e, &field, initial, value) { return; }
        }
        if let Some(e) = state.inspected_entity()
            && let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e)
        {
            match field.as_str() {
                "UvTile_X" => mr.uv_tiling[0] = val.clamp(0.05, 64.0),
                "UvTile_Y" => mr.uv_tiling[1] = val.clamp(0.05, 64.0),
                "UvOff_X" => mr.uv_offset[0] = val,
                "UvOff_Y" => mr.uv_offset[1] = val,
                _ => {}
            }
            state.scene_dirty = true;
            app.tick_edit_only();
        }
        return;
    }
    let Some(entity) = state.transform_number_owner.take().filter(|&owner| Some(owner) == state.inspected_entity()) else { return; };
    let Some(old) = transform_number(app, entity, &field) else { return; };
    if old == val || crate::insp_widgets::fmt_num(old) == state.numeric_draft.trim() { return; }
    let uniform = state.uniform_scale_lock;
    let update = |tr: &mut LocalTransform| match field.as_str() {
            "Pos_X" => tr.translation[0] = val,
            "Pos_Y" => tr.translation[1] = val,
            "Pos_Z" => tr.translation[2] = val,
            "Rot_X" => { let mut d = quat_to_euler_deg(tr.rotation); d[0] = val; tr.rotation = euler_deg_to_quat(d); }
            "Rot_Y" => { let mut d = quat_to_euler_deg(tr.rotation); d[1] = val; tr.rotation = euler_deg_to_quat(d); }
            "Rot_Z" => { let mut d = quat_to_euler_deg(tr.rotation); d[2] = val; tr.rotation = euler_deg_to_quat(d); }
            "Scale_X" => { let v = val.max(0.01); if uniform { tr.scale = [v; 3]; } else { tr.scale[0] = v; } }
            "Scale_Y" => { let v = val.max(0.01); if uniform { tr.scale = [v; 3]; } else { tr.scale[1] = v; } }
            "Scale_Z" => { let v = val.max(0.01); if uniform { tr.scale = [v; 3]; } else { tr.scale[2] = v; } }
            _ => {}
    };
    state.edit_transform(app, entity, update, "edit_transform_num");
}
