//! Inspector interaction handlers: sliders (mesh/light/camera/physics/audio/timeline/color),
//! component toggles & removals, Tag/Layer/BodyKind/Shape/Clip pickers, and numeric/name commits.

use crate::color_picker::{apply_color, current_color, SWATCHES};
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ColorTarget, EditorState, FocusedInput, OpenMenu,
    UNITY_LAYERS, UNITY_TAGS,
};
use me_anim::TimelinePlayer;
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{SceneActive, SceneLayer, SceneName, SceneOp, SceneStatic, SceneTag, TransactionBatch};

/// Handle all Inspector & Color Picker sliders. Returns `true` if handled.
pub fn apply_inspector_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    // Color picker R/G/B/A sliders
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
    match id {
        "Slider_Metallic" => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                m.metallic = t;
            }
        }
        "Slider_Roughness" => {
            if let Some(mut m) = app.world.get_mut::<MeshRenderer>(e) {
                m.roughness = 0.05 + t * 0.95;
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
                    ColliderShape3D::CapsuleY { .. } => ColliderShape3D::CapsuleY { half_height: s, radius: (s * 0.6).max(0.05) },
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

/// Handle Inspector buttons, checkboxes, color swatches, component removals, and pickers.
pub fn handle_inspector_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> bool {
    // Color picker triggers
    if let Some(target) = match name {
        "OpenColor_Base" => Some(ColorTarget::BaseColor),
        "OpenColor_Emissive" => Some(ColorTarget::Emissive),
        "OpenColor_Light" => Some(ColorTarget::LightColor),
        "OpenColor_Camera" => Some(ColorTarget::CameraClear),
        _ => None,
    } {
        if state.open_menu == OpenMenu::ColorPicker && state.color_target == Some(target) {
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
        "Fold_RigidBody" => { state.fold_rigidbody = !state.fold_rigidbody; return true; }
        "Fold_Collider" => { state.fold_collider = !state.fold_collider; return true; }
        "Fold_Audio" => { state.fold_audio = !state.fold_audio; return true; }
        "Fold_Timeline" => { state.fold_timeline = !state.fold_timeline; return true; }
        "AssetOpenSelectedBtn" => {
            if let Some(p) = state.selected_asset.clone() {
                state.open_asset(&p, app, renderer);
            }
            return true;
        }
        "InspEntityName" => {
            if let Some(e) = state.inspected_entity() {
                state.insp_name_draft = app
                    .world
                    .get::<SceneName>(e)
                    .map(|n| n.0.clone())
                    .unwrap_or_default();
                state.focused_input = FocusedInput::InspectorName;
            }
            return true;
        }
        _ => {}
    }

    let Some(e) = state.inspected_entity() else { return false };
    match name {
        "InspActiveToggle" => {
            let next = !app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
            app.world.entity_mut(e).insert(SceneActive(next));
        }
        "InspStaticToggle" => {
            let next = !app.world.get::<SceneStatic>(e).map(|s| s.0).unwrap_or(false);
            app.world.entity_mut(e).insert(SceneStatic(next));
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
        "TlPlayToggle" => {
            if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                tl.playing = !tl.playing;
            }
        }
        "TlLoopToggle" => {
            if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                tl.looping = !tl.looping;
            }
        }
        // Component removals
        "RemComp_Mesh" => { app.world.entity_mut(e).remove::<MeshRenderer>(); state.log("INFO", "Removed MeshRenderer"); }
        "RemComp_DirLight" => { app.world.entity_mut(e).remove::<DirectionalLight>(); state.log("INFO", "Removed DirectionalLight"); }
        "RemComp_PointLight" => { app.world.entity_mut(e).remove::<PointLight>(); state.log("INFO", "Removed PointLight"); }
        "RemComp_Camera" => { app.world.entity_mut(e).remove::<Camera3D>(); state.log("INFO", "Removed Camera"); }
        "RemComp_RigidBody" => { app.world.entity_mut(e).remove::<RigidBody3D>(); state.log("INFO", "Removed RigidBody3D"); }
        "RemComp_Collider" => { app.world.entity_mut(e).remove::<Collider3D>(); state.log("INFO", "Removed Collider3D"); }
        "RemComp_AudioSrc" => { app.world.entity_mut(e).remove::<AudioSource>(); state.log("INFO", "Removed AudioSource"); }
        "RemComp_AudioLst" => { app.world.entity_mut(e).remove::<AudioListener>(); state.log("INFO", "Removed AudioListener"); }
        "RemComp_Timeline" => { app.world.entity_mut(e).remove::<TimelinePlayer>(); state.log("INFO", "Removed TimelinePlayer"); }
        // Picker selections
        "RbKind_Dynamic" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::Dynamic; } }
        "RbKind_Fixed" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::Fixed; } }
        "RbKind_Kinematic" => { if let Some(mut rb) = app.world.get_mut::<RigidBody3D>(e) { rb.kind = BodyKind::KinematicPosition; } }
        "ColShape_Box" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::Cuboid { half_extents: Vec3::splat(0.5) }; } }
        "ColShape_Sphere" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::Ball { radius: 0.5 }; } }
        "ColShape_Capsule" => { if let Some(mut c) = app.world.get_mut::<Collider3D>(e) { c.shape = ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }; } }
        "AudioClip_chime" => { if let Some(mut s) = app.world.get_mut::<AudioSource>(e) { s.clip_id = "chime".into(); } }
        "AudioClip_beep" => { if let Some(mut s) = app.world.get_mut::<AudioSource>(e) { s.clip_id = "beep".into(); } }
        other => {
            if let Some(i) = other.strip_prefix("SetTag_").and_then(|s| s.parse::<usize>().ok())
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
    let uniform = state.uniform_scale_lock;
    state.edit_selected_transform(
        app,
        |tr| match field.as_str() {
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
        },
        "edit_transform_num",
    );
}
