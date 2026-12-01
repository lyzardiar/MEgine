//! Inspector interaction handlers: sliders, 3-part MeshFilter/MeshRenderer/Material controls,
//! Component `⋮` Context Menu (`Reset / Copy / Paste / Remove / Collapse / Expand`),
//! Dual-mode 3D Preview controls, Tag/Layer/Physics/Audio pickers, and numeric/name commits.

use crate::color_picker::{apply_color, current_color, SWATCHES};
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ColorTarget, CompKind, EditorState, FocusedInput,
    OpenMenu, PreviewMode, UNITY_LAYERS, UNITY_TAGS,
};
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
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
        "CompMenu_ShadowCaster2D" | "Fold_ShadowCaster2D" => Some(CompKind::ShadowCaster2D),
        "CompMenu_Camera" | "Fold_Camera" => Some(CompKind::Camera),
        "CompMenu_RigidBody" | "Fold_RigidBody" => Some(CompKind::RigidBody),
        "CompMenu_Collider" | "Fold_Collider" => Some(CompKind::Collider),
        "CompMenu_AudioSrc" | "Fold_Audio" => Some(CompKind::AudioSource),
        "CompMenu_AudioLst" | "Fold_AudioLst" => Some(CompKind::AudioListener),
        "CompMenu_Timeline" | "Fold_Timeline" => Some(CompKind::Timeline),
        "CompMenu_Animator" | "Fold_Animator" => Some(CompKind::Animator),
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
        "Slider_RbLinDamp" => {
            if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) {
                rb.linear_damping = t * 10.0;
            }
        }
        "Slider_RbAngDamp" => {
            if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) {
                rb.angular_damping = t * 10.0;
            }
        }
        "Slider_RbGravity" => {
            if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) {
                rb.gravity_scale = -2.0 + t * 6.0;
            }
        }
        "Slider_ColSize" => {
            if let Some(mut col) = app.world.get_mut::<Collider3D>(e) {
                let s = 0.05 + t * 4.95;
                col.shape = match col.shape {
                    ColliderShape3D::Cuboid { .. } => ColliderShape3D::Cuboid { half_extents: Vec3::splat(s) },
                    ColliderShape3D::Ball { .. } => ColliderShape3D::Ball { radius: s },
                    ColliderShape3D::CapsuleX { .. } => ColliderShape3D::CapsuleX { half_height: s, radius: (s * 0.6).max(0.05) },
                    ColliderShape3D::CapsuleY { .. } => ColliderShape3D::CapsuleY { half_height: s, radius: (s * 0.6).max(0.05) },
                    ColliderShape3D::CapsuleZ { .. } => ColliderShape3D::CapsuleZ { half_height: s, radius: (s * 0.6).max(0.05) },
                };
            }
        }
        "Slider_ColFriction" => {
            if let Some(mut col) = app.world.get_mut::<Collider3D>(e) {
                col.friction = t * 2.0;
            }
        }
        "Slider_ColBounce" => {
            if let Some(mut col) = app.world.get_mut::<Collider3D>(e) {
                col.restitution = t;
            }
        }
        "Slider_AudioVol" => {
            if let Some(mut src) = app.world.get_mut::<AudioSource>(e) {
                src.volume = t;
            }
        }
        "Slider_AudioPitch" => {
            if let Some(mut src) = app.world.get_mut::<AudioSource>(e) {
                src.pitch = (0.25 + t * 2.75) as f64;
            }
        }
        "Slider_TlTime" => {
            if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                tl.time = t * tl.duration.max(0.5);
                let pos = tl.evaluate_translation();
                let rot = tl.evaluate_rotation();
                if let Some(mut tr) = app.world.get_mut::<LocalTransform>(e) {
                    if let Some(p) = pos { tr.translation = p.to_array(); }
                    if let Some(r) = rot { tr.rotation = r.to_array(); }
                }
            }
        }
        "Slider_TlDur" => {
            if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                tl.duration = 0.5 + t * 29.5;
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
        "Fold_RigidBody" => { state.fold_rigidbody = !state.fold_rigidbody; return true; }
        "Fold_Collider" => { state.fold_collider = !state.fold_collider; return true; }
        "Fold_Audio" => { state.fold_audio = !state.fold_audio; return true; }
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

    if let Some(idx) = name.strip_prefix("PickAlbTex_Asset_").and_then(|s| s.parse::<usize>().ok()) {
        state.assign_project_texture(idx, false, app, renderer);
        return true;
    }
    if let Some(idx) = name.strip_prefix("PickNormTex_Asset_").and_then(|s| s.parse::<usize>().ok()) {
        state.assign_project_texture(idx, true, app, renderer);
        return true;
    }

    let Some(e) = state.inspected_entity() else { return false };
    if crate::prefab_input::command(state, app, e, name) { return true; }
    match name {
        "InspActiveToggle" => {
            let next = !app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
            app.world.entity_mut(e).insert(SceneActive(next));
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
        "ColTriggerToggle" => {
            if let Some(mut col) = app.world.get_mut::<Collider3D>(e) {
                col.is_sensor = !col.is_sensor;
            }
        }
        "AudioSpatialToggle" => {
            if let Some(mut src) = app.world.get_mut::<AudioSource>(e) {
                src.spatial = !src.spatial;
            }
        }
        "AudioPlayTestBtn" => {
            if let Some(mut src) = app.world.get_mut::<AudioSource>(e) {
                src.play_requested = true;
            }
            state.log("INFO", "Triggered AudioSource preview playback");
        }
        "TlPlayToggle" => { if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) { tl.playing = !tl.playing; } }
        "TlLoopToggle" => { if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) { tl.looping = !tl.looping; } }
        "CompCtx_Reset" | "CompCtx_Remove" if crate::lighting_2d_actions::component_context(name, state, app, e) => return true,
        "CompCtx_Reset" => reset_component(state, app, e),
        "CompCtx_Copy" => copy_component(state, app, e),
        "CompCtx_Paste" => paste_component(state, app, e),
        "CompCtx_Remove" => remove_component(state, app, e),
        "RbKind_Dynamic" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::Dynamic; } }
        "RbKind_Fixed" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::Fixed; } }
        "RbKind_Kinematic" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::KinematicPosition; } }
        "ColShape_Box" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::Cuboid { half_extents: Vec3::splat(0.5) }; } }
        "ColShape_Sphere" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::Ball { radius: 0.5 }; } }
        "ColShape_Capsule" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }; } }
        "AudioClip_chime" => { if let Some(mut s) = app.world.get_mut::<AudioSource>(e) { s.clip_id = "chime".into(); } }
        "AudioClip_beep" => { if let Some(mut s) = app.world.get_mut::<AudioSource>(e) { s.clip_id = "beep".into(); } }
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
    state.fold_transform = collapsed;
    state.fold_mesh_filter = collapsed;
    state.fold_mesh = collapsed;
    state.fold_material = collapsed;
    state.fold_light = collapsed;
    state.fold_camera = collapsed;
    state.fold_rigidbody = collapsed;
    state.fold_collider = collapsed;
    state.fold_audio = collapsed;
    state.fold_timeline = collapsed;
    state.fold_animator = collapsed;
}

fn reset_component(state: &mut EditorState, app: &mut App, e: me_ecs::Entity) {
    let Some(kind) = state.context_comp else { return };
    let reason = crate::inspector_camera_follow_2d::actions::camera_remove_reason(state, app, kind);
    if !reason.is_empty() { state.log("WARN", reason); return; }
    match kind {
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Reset"); return; }
        CompKind::Light2D | CompKind::ShadowCaster2D => return,
        CompKind::Transform => state.edit_selected_transform(app, |t| *t = LocalTransform::IDENTITY, "reset_transform"),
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
        CompKind::RigidBody => { app.world.entity_mut(e).insert(RigidBody3D::default()); }
        CompKind::Collider => { app.world.entity_mut(e).insert(Collider3D::default()); }
        CompKind::AudioSource => { app.world.entity_mut(e).insert(AudioSource { clip_id: "chime".into(), ..Default::default() }); }
        CompKind::AudioListener => {}
        CompKind::Timeline => { app.world.entity_mut(e).insert(TimelinePlayer { duration: 4.0, looping: true, ..Default::default() }); }
        CompKind::Animator => { app.world.entity_mut(e).insert(AnimatorController::default_locomotion()); }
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
                state.edit_selected_transform(app, |t| *t = cp, "paste_transform");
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
        CompKind::ScriptSlot(id) => { crate::inspector_panel::script_actions::slot_action(state, app, e, id, "Remove"); return; }
        CompKind::MeshFilter | CompKind::MeshRenderer => { app.world.entity_mut(e).remove::<MeshRenderer>(); }
        CompKind::DirectionalLight => { app.world.entity_mut(e).remove::<DirectionalLight>(); }
        CompKind::PointLight => { app.world.entity_mut(e).remove::<PointLight>(); }
        CompKind::Camera => { app.world.entity_mut(e).remove::<Camera3D>(); }
        CompKind::RigidBody => { app.world.entity_mut(e).remove::<RigidBody3D>(); }
        CompKind::Collider => { app.world.entity_mut(e).remove::<Collider3D>(); }
        CompKind::AudioSource => { app.world.entity_mut(e).remove::<AudioSource>(); }
        CompKind::AudioListener => { app.world.entity_mut(e).remove::<AudioListener>(); }
        CompKind::Timeline => { app.world.entity_mut(e).remove::<TimelinePlayer>(); }
        CompKind::Animator => { app.world.entity_mut(e).remove::<AnimatorController>(); }
        CompKind::Transform | CompKind::Material | CompKind::Light2D | CompKind::ShadowCaster2D => return,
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

pub fn commit_inspector_number(state: &mut EditorState, app: &mut App) {
    state.focused_input = FocusedInput::None;
    let Some(field) = state.numeric_field.take() else { return };
    let Ok(val) = state.numeric_draft.trim().parse::<f32>() else { return };
    if !val.is_finite() {
        return;
    }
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
    if let Some(entity) = state.inspected_entity().filter(|owner| Some(*owner) != state.selected && app.world.get::<me_scene::PrefabInstanceNode>(*owner).is_some())
        && let Some(mut transform) = app.world.get::<LocalTransform>(entity).copied()
    {
        update(&mut transform);
        crate::prefab_input::commit_transform(state, app, entity, transform, "edit_transform_num");
    } else {
        state.edit_selected_transform(app, update, "edit_transform_num");
    }
}
