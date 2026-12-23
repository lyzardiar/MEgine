//! Inspector interaction handlers: sliders, 3-part MeshFilter/MeshRenderer/Material controls,
//! Component `⋮` Context Menu (`Reset / Copy / Paste / Remove / Collapse / Expand`),
//! Dual-mode 3D Preview controls, Tag/Layer/Physics/Audio pickers, and numeric/name commits.

use crate::asset_db::{MaterialMapUi, material_inspector};
use crate::color_picker::{apply_color, current_color, SWATCHES};
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ColorTarget, CompKind, EditorState, FocusedInput,
    OpenMenu, PreviewMode, UNITY_LAYERS, UNITY_TAGS,
};
use components::Value;
use crate::inspector_components::animator;
use me_scene::CanvasComponentEdit as Edit;

pub(crate) mod components;
pub(crate) mod fields;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{
    Camera3D, DebugViewMode, SceneRenderer, ShadowCastingMode,
};
use me_scene::{SceneActive, SceneLayer, SceneName, SceneOp, SceneStatic, SceneTag, TransactionBatch};

pub fn comp_from_trigger(name: &str) -> Option<CompKind> {
    match name {
        "CompMenu_Transform" | "Fold_Transform" => Some(CompKind::Transform),
        "CompMenu_MeshFilter" | "Fold_MeshFilter" => Some(CompKind::MeshFilter),
        "CompMenu_MeshRenderer" | "Fold_Mesh" => Some(CompKind::MeshRenderer),
        "CompMenu_Material" | "Fold_Material" => Some(CompKind::Material),
        "CompMenu_DirLight" | "Fold_Light" => Some(CompKind::DirectionalLight),
        "CompMenu_PointLight" | "Fold_PointLight" => Some(CompKind::PointLight),
        "CompMenu_SpotLight" | "Fold_SpotLight" => Some(CompKind::SpotLight),
        "CompMenu_Light2D" | "Fold_Light2D" => Some(CompKind::Light2D),
        "CompMenu_UiShadow" | "Fold_UiShadow" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Shadow)),
        "CompMenu_UiOutline" | "Fold_UiOutline" => Some(CompKind::GraphicEffect(crate::inspector_graphic_effects::Kind::Outline)),
        "CompMenu_ShadowCaster2D" | "Fold_ShadowCaster2D" => Some(CompKind::ShadowCaster2D),
        "CompMenu_Camera" | "Fold_Camera" => Some(CompKind::Camera),
        "CompMenu_RigidBody" | "Fold_RigidBody" => Some(CompKind::RigidBody),
        "CompMenu_Collider" | "Fold_Collider" => Some(CompKind::Collider),
        "P2BodyMenu" | "P2FoldBody" => Some(CompKind::RigidBody2D),
        "P2ColliderMenu" | "P2FoldCollider" => Some(CompKind::Collider2D),
        "CompMenu_AudioSrc" | "Fold_Audio" => Some(CompKind::AudioSource),
        "CompMenu_AudioLst" | "Fold_AudioLst" => Some(CompKind::AudioListener),
        "CompMenu_Timeline" | "Fold_Timeline" => Some(CompKind::Timeline),
        "CompMenu_Animator" | "Fold_Animator" => Some(CompKind::Animator),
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

    animator::slider(state, app, id, t) || fields::set(state, app, id, t, true)
}

pub fn handle_inspector_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> bool {
    let mut renderer = renderer;
    if material_inspector::command(state, app, name, renderer.as_deref_mut()) { return true; }
    if animator::command(state, app, name) { return true; }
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
        "OpenColor_Directional" => Some(ColorTarget::DirectionalColor),
        "OpenColor_Spot" => Some(ColorTarget::SpotColor),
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
        "Fold_PointLight" | "Fold_SpotLight" => {
            let key = if name == "Fold_PointLight" { "Fold_PointLight" } else { "Fold_SpotLight" };
            if !state.canvas_fields_folded.remove(key) { state.canvas_fields_folded.insert(key); }
            return true;
        }
        "DirLightType" | "PointLightType" | "SpotLightType" => {
            state.context_comp = Some(match name { "DirLightType" => CompKind::DirectionalLight, "PointLightType" => CompKind::PointLight, _ => CompKind::SpotLight });
            state.open_menu = OpenMenu::LightTypePick;
            return true;
        }
        "Fold_Camera" => { state.fold_camera = !state.fold_camera; return true; }
        "Fold_Timeline" => { state.fold_timeline = !state.fold_timeline; return true; }
        "Fold_Animator" => { state.fold_animator = !state.fold_animator; return true; }
        "CompCtx_ExpandAll" => { set_all_folds(state, false); return true; }
        "CompCtx_CollapseAll" => { set_all_folds(state, true); return true; }
        "AssetOpenSelectedBtn" => {
            if let Some(p) = state.selected_asset.clone() {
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

    let Some(e) = state.inspected_entity() else { return false };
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
            if let Some(path) = index.and_then(|i| state.asset_index.get(i)).filter(|a| a.is_material()).map(|a| a.path.clone()) {
                state.open_asset(&path, app, renderer);
            }
            return true;
        }
        if let Some(map) = crate::asset_db::MaterialMap::ALL.into_iter().find(|map| prefix == map.prefix()) {
            if let Some(idx) = index { state.assign_project_texture(idx, map, app, renderer); }
            if suffix == "None" { fields::material(state, app, e, |m, maps| { map.set(m, 0); maps.set(map, None); }); }
            return true;
        }
    }
    if name.starts_with("LightType_") { components::change_light(name, state, app, e); return true; }
    if name.starts_with("CompCtx_") && components::context(name, state, app, e) { return true; }

    if let Some(kind @ (CompKind::AudioSource | CompKind::AudioListener)) = state.context_comp
        && let Some(action) = name.strip_prefix("CompCtx_")
        && crate::state::audio::actions::edit_component(state, app, e, &action.to_ascii_lowercase(), kind == CompKind::AudioListener) { return true; }
    let locked = state.locked_entities.contains(&e.to_bits());
    match name {
        "InspActiveToggle" if !locked => {
            let next = !app.world.get::<SceneActive>(e).is_none_or(|a| a.0);
            crate::canvas_ops::edit_components(state, app, e, "Set Active", [Edit::Active(Some(SceneActive(next)))]);
            if !next && state.is_playing { me_scene::SceneScriptHost::invalidate_deactivated_particle_targets(&mut app.world, e); }
        }
        "InspStaticToggle" if !locked => {
            let next = !app.world.get::<SceneStatic>(e).is_some_and(|s| s.0);
            crate::canvas_ops::edit_components(state, app, e, "Set Static", [Edit::Static(Some(SceneStatic(next)))]);
        }
        "MrEnabledToggle" => fields::mesh(state, app, e, |m| m.enabled = !m.enabled),
        "MrRecvShadowsToggle" => fields::mesh(state, app, e, |m| m.receive_shadows = !m.receive_shadows),
        "MrDynOccToggle" => fields::mesh(state, app, e, |m| m.dynamic_occlusion = !m.dynamic_occlusion),
        "MatTransparentToggle" => fields::mesh(state, app, e, |m| m.transparent = !m.transparent),
        "MatDoubleSidedToggle" => fields::mesh(state, app, e, |m| m.double_sided = !m.double_sided),
        "SpotEnabledToggle" | "SpotShadowsToggle" => fields::edit(state, app, e, CompKind::SpotLight, |v| {
            if let Value::Spot(light) = v {
                if name == "SpotEnabledToggle" { light.enabled = !light.enabled; } else { light.cast_shadows = !light.cast_shadows; }
            }
        }),
        "DirLightShadowsToggle" => fields::edit(state, app, e, CompKind::DirectionalLight, |v| if let Value::Directional(l) = v { l.cast_shadows = !l.cast_shadows; }),
        "CamActiveToggle" if !locked => {
            let Some(mut camera) = app.world.get::<Camera3D>(e).copied() else { return false; };
            camera.active = !camera.active;
            if !crate::inspector_camera_stack_2d::replacement_allowed(&app.world, e, &camera) {
                state.status_message = "Camera Stack requires an active orthographic camera".into();
                return true;
            }
            let op = SceneOp::SetCameraActive { entity_bits: e.to_bits(), active: camera.active };
            state.commit_tx(app, TransactionBatch { label: "Set Camera Active".into(), ops: vec![op] });
        }
        "TlPlayToggle" | "TlLoopToggle" | "TlTransportLoop" => {
            fields::timeline(state, app, |tl| {
                if name == "TlPlayToggle" { tl.playing = !tl.playing; } else { tl.looping = !tl.looping; }
            });
        }
        "CompCtx_Reset" | "CompCtx_Remove" if crate::inspector_graphic_effects::context(name, state, app, e) => return true,
        "CompCtx_Reset" | "CompCtx_Remove" if crate::lighting_2d_actions::component_context(name, state, app, e) => return true,
        "CompCtx_Reset" | "CompCtx_Remove" => {
            let reset = name == "CompCtx_Reset";
            match state.context_comp {
                Some(CompKind::RigidBody | CompKind::Collider) => { crate::inspector_components::physics_3d::command(name, state, app); }
                Some(CompKind::ScriptSlot(id)) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, if reset { "Reset" } else { "Remove" }); }
                Some(CompKind::NavAgent3D) => { crate::inspector_nav::edit_agent(state, app, e, reset.then(Default::default), if reset { "Reset NavMesh Agent 3D" } else { "Remove NavMesh Agent 3D" }); }
                Some(CompKind::NavLink3D) => { crate::nav_actions::link::edit(state, app, e, reset.then(Default::default), if reset { "Reset NavMesh Link 3D" } else { "Remove NavMesh Link 3D" }); }
                _ => {}
            }
            return true;
        }
        other => {
            if locked { return false; }
            if let Some(id) = other.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()).filter(|id| *id <= 3) {
                fields::mesh(state, app, e, |m| m.shading_model = id);
            } else if let Some(mode) = other.strip_prefix("ShadowMode_").and_then(|s| s.parse::<u8>().ok()).filter(|mode| *mode <= 3) {
                fields::mesh(state, app, e, |m| m.cast_shadows = ShadowCastingMode::from_u8(mode));
            } else if let Some(mid) = other.strip_prefix("MatMesh_").and_then(|s| s.parse::<u32>().ok()) {
                if app.world.get::<me_render::SkinnedMesh3D>(e).is_none() { fields::mesh(state, app, e, |m| m.mesh_id = mid); }
            } else if let Some(i) = other.strip_prefix("SetTag_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&tag) = UNITY_TAGS.get(i)
            {
                if app.world.get::<SceneTag>(e).is_none_or(|old| old.0 != tag) {
                    crate::canvas_ops::edit_components(state, app, e, "Set Tag", [Edit::Tag(Some(SceneTag(tag.into())))]);
                }
            } else if let Some(i) = other.strip_prefix("SetLayer_").and_then(|s| s.parse::<usize>().ok())
                && let Some(&(lid, _)) = UNITY_LAYERS.get(i)
            {
                if crate::inspector_components::physics_3d::has_physics(&app.world, e) {
                    crate::inspector_components::physics_3d::set_layer(state, app, e, lid);
                    return true;
                }
                if app.world.get::<SceneLayer>(e).map_or(0, |layer| layer.0) != lid {
                    crate::canvas_ops::edit_components(state, app, e, "Set Layer", [Edit::Layer(Some(lid))]);
                }
            } else {
                return false;
            }
        }
    }
    true
}

fn set_all_folds(state: &mut EditorState, collapsed: bool) {
    state.graphic_effects.collapsed = [collapsed; 2];
    state.fold_transform = collapsed;
    state.fold_mesh_filter = collapsed;
    state.fold_mesh = collapsed;
    state.fold_material = collapsed;
    state.fold_light = collapsed;
    for key in ["Fold_PointLight", "Fold_SpotLight", "P2FoldBody", "P2FoldCollider"] {
        if collapsed { state.canvas_fields_folded.insert(key); } else { state.canvas_fields_folded.remove(key); }
    }
    state.fold_camera = collapsed;
    state.fold_rigidbody = collapsed;
    state.fold_collider = collapsed;
    state.fold_audio = collapsed;
    state.audio.fold_listener = collapsed;
    state.audio.mixer_open = !collapsed;
    state.fold_timeline = collapsed;
    state.fold_animator = collapsed;
}

pub fn commit_inspector_name(state: &mut EditorState, app: &mut App) {
    state.focused_input = FocusedInput::None;
    let new_name = state.insp_name_draft.trim().to_owned();
    let Some(e) = state.inspected_entity() else { return };
    if new_name.is_empty() || app.world.get::<SceneName>(e).is_some_and(|name| name.0 == new_name) {
        return;
    }
    let batch = TransactionBatch {
        label: "rename_entity".into(),
        ops: vec![SceneOp::SetName { entity_bits: e.to_bits(), name: new_name }],
    };
    let _ = state.commit_tx(app, batch);
}

fn transform_number(state: &EditorState, app: &App, field: &str) -> Option<f32> {
    let transform = app.world.get::<LocalTransform>(state.inspected_entity()?)?;
    let (kind, axis) = field.split_once('_')?;
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    match kind {
        "Pos" => Some(transform.translation[axis]),
        "Rot" => Some(quat_to_euler_deg(transform.rotation)[axis]),
        "Scale" => Some(transform.scale[axis]),
        _ => None,
    }
}

pub(crate) fn begin_number_edit(state: &mut EditorState, app: &App, field: &str) {
    if field.starts_with("Pos_") && state.inspected_entity().is_some_and(|entity| crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation")) {
        state.status_message = "Nested placement is locked in the scene".into();
        return;
    }
    if !material_inspector::active(state) && state.inspected_entity().is_none_or(|e| state.locked_entities.contains(&e.to_bits())) { return; }
    let draft = if let Some(param) = animator::number(field) { param.read(state, app) }
        else { transform_number(state, app, field).or_else(|| fields::read(state, app, field)).map(|v| v.to_string()) };
    let Some(draft) = draft else { return; };
    state.numeric_field = Some(field.into());
    state.numeric_draft = draft;
    state.canvas_replace_draft = true;
    state.focused_input = FocusedInput::InspectorNumber;
}

pub(crate) fn finite_number(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|value| value.is_finite())
}

pub(crate) fn valid_number(field: &str, input: &str) -> bool {
    if matches!(animator::number(field), Some(animator::Number::Int(_))) { input.trim().parse::<i32>().is_ok() }
    else { finite_number(input).is_some() }
}

pub(crate) fn scaled_axes(mut scale: [f32; 3], axis: usize, value: f32, linked: bool) -> [f32; 3] {
    if linked && scale[axis] != 0.0 {
        let factor = f64::from(value) / f64::from(scale[axis]);
        let next = scale.map(|v| (f64::from(v) * factor) as f32);
        if !next.iter().all(|v| v.is_finite()) { return scale; }
        scale = next;
    } else if linked && scale == [0.0; 3] {
        return [value; 3];
    }
    scale[axis] = value;
    scale
}

pub fn commit_inspector_number(state: &mut EditorState, app: &mut App) {
    if state.numeric_field.as_deref().is_some_and(|field| crate::insp_widgets::is_number_field(field) && !valid_number(field, &state.numeric_draft)) { return; }
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    state.canvas_replace_draft = false;
    if let Some(param) = animator::number(&field) { param.commit(state, app); return; }
    let Some(val) = finite_number(&state.numeric_draft) else { return };
    if fields::set(state, app, &field, val, false) || transform_number(state, app, &field) == Some(val) { return; }
    let uniform = state.uniform_scale_lock;
    let update = |tr: &mut LocalTransform| match field.as_str() {
            "Pos_X" => tr.translation[0] = val,
            "Pos_Y" => tr.translation[1] = val,
            "Pos_Z" => tr.translation[2] = val,
            "Rot_X" => { let mut d = quat_to_euler_deg(tr.rotation); d[0] = val; tr.rotation = euler_deg_to_quat(d); }
            "Rot_Y" => { let mut d = quat_to_euler_deg(tr.rotation); d[1] = val; tr.rotation = euler_deg_to_quat(d); }
            "Rot_Z" => { let mut d = quat_to_euler_deg(tr.rotation); d[2] = val; tr.rotation = euler_deg_to_quat(d); }
            "Scale_X" => tr.scale = scaled_axes(tr.scale, 0, val, uniform),
            "Scale_Y" => tr.scale = scaled_axes(tr.scale, 1, val, uniform),
            "Scale_Z" => tr.scale = scaled_axes(tr.scale, 2, val, uniform),
            _ => {}
    };
    if let Some(entity) = state.inspected_entity() { state.edit_transform(app, entity, update, "edit_transform_num"); }
}
