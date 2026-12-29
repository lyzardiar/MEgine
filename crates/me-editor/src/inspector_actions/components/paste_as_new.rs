//! Add from the portable part of the Inspector clipboard. The menu command
//! binds both the displayed owner and the copy action that produced its values.

use super::{Clipboard, CompKind, EditorState, add_reason, blocked, current_owner};
use crate::{
    canvas_ops::edit_op,
    menu_engine::{MenuEntry, item_ex},
};
use me_app::App;
use me_ecs::Entity;
use me_render::{
    Camera3D, CameraFollow2D, CameraProjection, CameraStack2D, MeshRenderer, SkinnedMesh3D,
    VirtualCamera2D, VirtualCameraRig2D,
};
use me_scene::skinning_3d::{ImportedGltfMesh, StaticMesh3D};
use me_scene::{
    CameraTargetTexture, CanvasComponentEdit as Edit, PrefabInstanceNode, SceneOp,
    TransactionBatch, TransientSceneEntity,
};
use me_ui::icons::lucide as ic;

const COMMAND: &str = "CompCtx_PasteAsNew_";

#[derive(Default)]
pub(crate) struct State {
    kind: Option<CompKind>,
    revision: u64,
    unavailable: Option<&'static str>,
}

pub(in super::super) fn begin_copy(state: &mut EditorState, kind: CompKind) {
    state.copied_transform = None;
    state.copied_component = None;
    state.copied_multi_component = None;
    // Audio captures its authored source before recording the copy.
    if kind != CompKind::AudioSource { state.audio.copied_source = None; }
    state.component_paste_new = State { revision: state.component_paste_new.revision.wrapping_add(1), ..State::default() };
}

pub(crate) fn record_copy(state: &mut EditorState, app: &App, owner: Entity, kind: CompKind) {
    begin_copy(state, kind);
    let world = &app.world;
    let authored = !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none() && world.get::<TransientSceneEntity>(owner).is_none();
    let unavailable = if !authored {
        Some("Copy an authored component in Edit mode")
    } else if matches!(kind, CompKind::MeshFilter | CompKind::MeshRenderer)
        && (world.get::<SkinnedMesh3D>(owner).is_some()
            || world.get::<StaticMesh3D>(owner).is_some()
            || world.get::<ImportedGltfMesh>(owner).is_some())
    {
        Some("Only built-in mesh sources can be pasted as new")
    } else {
        None
    };
    state.copied_multi_component = authored.then(|| super::super::multi_components::Value::read(app, owner, kind)).flatten().map(|value| (kind, value));
    let runtime_only_clip = kind == CompKind::AudioSource && world.get::<me_audio::AudioSource>(owner).is_some_and(|source| !source.clip_id.is_empty())
        && state.audio.copied_source.as_ref().is_some_and(|value| value.clip == me_audio::AudioClipRef::None);
    let clipboard = &mut state.component_paste_new;
    clipboard.kind = Some(kind);
    clipboard.unavailable = unavailable.or(runtime_only_clip.then_some("Copied source uses a runtime-only clip registration"));
}

pub(super) fn is_command(name: &str) -> bool {
    name.starts_with(COMMAND)
}

pub(crate) fn batch_kind(state: &EditorState, app: &App) -> Option<CompKind> {
    batch_plan(state, app, |_, _| {})
}

// Recheck every missing component on activation. A failed plan must discard all pending edits.
pub(in super::super) fn batch_plan(state: &EditorState, app: &App, mut add: impl FnMut(Entity, SceneOp)) -> Option<CompKind> {
    use super::super::multi_components::{can_paste_new, exists};
    let (kind, _) = state.copied_multi_component.as_ref()?;
    if !can_paste_new(state, app) { return None; }
    if state.component_paste_new.kind == Some(*kind) {
        let targets = state.inspected_entities();
        if targets.len() < 2 { return None; }
        for &owner in targets {
            if exists(app, owner, *kind) { continue; }
            let (_, op) = plan(state, app, owner).ok()?;
            add(owner, op);
        }
    }
    Some(*kind)
}

fn menu_owner(state: &EditorState, app: &App) -> Result<Entity, &'static str> {
    if state.inspected_entities().len() != 1 { return Err("Select a single GameObject"); }
    current_owner(state, app).ok_or("Reopen a component menu on the target")
}

fn id(state: &EditorState, owner: Entity) -> String {
    format!(
        "{COMMAND}{}_{}",
        owner.to_bits(),
        state.component_paste_new.revision
    )
}

pub(crate) fn entry(state: &EditorState, app: &App) -> MenuEntry {
    let candidate =
        menu_owner(state, app).and_then(|owner| plan(state, app, owner).map(|(kind, _)| (owner, kind)));
    let (id, detail, enabled) = match candidate {
        Ok((owner, kind)) => {
            let label = if kind == CompKind::Camera {
                "Camera (inactive)"
            } else {
                kind.label()
            };
            (id(state, owner), label, true)
        }
        Err(reason) => (format!("{COMMAND}Disabled"), reason, false),
    };
    item_ex(
        id,
        Some(ic::CLIPBOARD),
        "Paste Component As New",
        detail,
        enabled,
        false,
    )
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_command(name) {
        return false;
    }
    let candidate = menu_owner(state, app).and_then(|owner| {
        if name != id(state, owner) {
            return Err("Inspector target or clipboard changed");
        }
        plan(state, app, owner).map(|(kind, op)| (owner, kind, op))
    });
    match candidate {
        Ok((owner, kind, op)) => {
            let label = format!("Paste {} As New", kind.label());
            if state
                .commit_tx(
                    app,
                    TransactionBatch {
                        label,
                        ops: vec![op],
                    },
                )
                .is_some()
                && kind == CompKind::Camera
            {
                super::super::camera::clear_pixel_cache(app, owner);
            }
        }
        Err(reason) => state.status_message = reason.into(),
    }
    true
}

fn plan(
    state: &EditorState,
    app: &App,
    owner: Entity,
) -> Result<(CompKind, SceneOp), &'static str> {
    let target_reason = blocked(state, app, owner);
    if !target_reason.is_empty() {
        return Err(target_reason);
    }
    let world = &app.world;
    if world.get::<TransientSceneEntity>(owner).is_some() {
        return Err("Runtime object");
    }
    if let Some(reason) = state.component_paste_new.unavailable {
        return Err(reason);
    }
    let kind = state
        .component_paste_new
        .kind
        .ok_or(if state.copied_multi_component.is_some() { "Copied component cannot be added here" } else { "Copy a component first" })?;
    if matches!(kind, CompKind::AudioSource | CompKind::AudioListener) {
        return audio_plan(state, app, owner, kind).map(|op| (kind, op));
    }
    if kind == CompKind::Transform {
        return Err("Every GameObject already has a Transform");
    }
    if kind == CompKind::Material {
        return Err("Material belongs to Mesh Renderer");
    }
    if !super::can_paste(state, kind) {
        return Err("This component cannot be pasted as new");
    }
    let source = state
        .copied_component
        .as_ref()
        .ok_or("No compatible component was copied")?;
    let (key, edit) = match source {
        Clipboard::Camera(camera) => {
            if world.get::<CameraTargetTexture>(owner).is_some()
                || world.get::<CameraStack2D>(owner).is_some()
                || world.get::<CameraFollow2D>(owner).is_some()
                || world.get::<VirtualCamera2D>(owner).is_some()
                || world.get::<VirtualCameraRig2D>(owner).is_some()
            {
                return Err("Target already has a camera role or binding");
            }
            validate_camera(camera)?;
            (
                "camera",
                Edit::Camera(Some(Camera3D {
                    active: false,
                    ..*camera
                })),
            )
        }
        Clipboard::Directional(light) => {
            if !valid_light(light.color, light.intensity) {
                return Err("Invalid copied Directional Light");
            }
            ("dir_light", Edit::DirectionalLight(Some(*light)))
        }
        Clipboard::Point(light) => {
            if !valid_light(light.color, light.intensity)
                || !light.range.is_finite()
                || light.range <= 0.0
            {
                return Err("Invalid copied Point Light");
            }
            ("point_light", Edit::PointLight(Some(*light)))
        }
        Clipboard::Spot(light) => {
            if *light != light.normalized() {
                return Err("Invalid copied Spot Light");
            }
            ("spot_light", Edit::SpotLight(Some(*light)))
        }
        Clipboard::Mesh(source) => {
            if world.get::<SkinnedMesh3D>(owner).is_some()
                || world.get::<StaticMesh3D>(owner).is_some()
                || world.get::<ImportedGltfMesh>(owner).is_some()
            {
                return Err("Target already has a model mesh binding");
            }
            if source.binding.is_some() || source.mesh.mesh_id >= 6 {
                return Err("Only built-in mesh sources can be pasted as new");
            }
            let (mesh, textures) = match source.kind {
                CompKind::MeshFilter => (MeshRenderer {
                    mesh_id: source.mesh.mesh_id,
                    ..Default::default()
                }, None),
                CompKind::MeshRenderer => {
                    if !source.portable() {
                        return Err("Copied renderer has texture slots that cannot travel with it");
                    }
                    let mesh = source.material(state)?;
                    me_scene::transaction::validate_mesh_material(&mesh)
                        .map_err(|_| "Invalid copied Mesh Renderer material")?;
                    (mesh, source.textures.clone())
                }
                _ => return Err("Copy a Mesh Filter or Mesh Renderer first"),
            };
            ("mesh", Edit::MeshRenderer(Some(mesh), None, textures))
        }
    };
    let reason = add_reason(state, app, owner, key);
    if !reason.is_empty() {
        return Err(reason);
    }
    Ok((kind, edit_op(owner, edit)))
}

fn valid_light(color: [f32; 3], intensity: f32) -> bool {
    color
        .into_iter()
        .all(|channel| (0.0..=1.0).contains(&channel))
        && intensity.is_finite()
        && intensity >= 0.0
}

fn validate_camera(camera: &Camera3D) -> Result<(), &'static str> {
    if ![
        camera.fov_y_degrees,
        camera.orthographic_size,
        camera.near,
        camera.far,
    ]
    .into_iter()
    .all(f32::is_finite)
        || !(15.0..=140.0).contains(&camera.fov_y_degrees)
        || camera.orthographic_size <= 0.0
        || camera.near <= 0.0
        || camera.far <= camera.near
        || !camera
            .clear_color
            .into_iter()
            .all(|channel| (0.0..=1.0).contains(&channel))
    {
        return Err("Invalid copied Camera settings");
    }
    if camera.pixel_perfect_2d.is_some_and(|settings| {
        camera.projection != CameraProjection::Orthographic
            || !settings
                .reference_resolution
                .into_iter()
                .chain([settings.assets_pixels_per_unit])
                .all(|value| (1..=4096).contains(&value))
    }) {
        return Err("Invalid copied Pixel Perfect settings");
    }
    Ok(())
}

fn audio_plan(state: &EditorState, app: &App, owner: Entity, kind: CompKind) -> Result<SceneOp, &'static str> {
    use crate::inspector_actions::multi_components::Value;
    use crate::state::audio::{self, Clip};
    use me_audio::{AudioClipRef, AudioListener, AudioSource};
    let listener = kind == CompKind::AudioListener;
    let exists = if listener { app.world.get::<AudioListener>(owner).is_some() } else { app.world.get::<AudioSource>(owner).is_some() };
    if exists {
        return Err("Already added");
    }
    if app.world.get::<PrefabInstanceNode>(owner).is_some_and(|node| !node.audio_tracked) {
        return Err("Legacy Prefab audio is local and has no tracked override");
    }
    if audio::host(app).is_none() {
        return Err("Audio authoring is unavailable");
    }
    if listener {
        let Some((CompKind::AudioListener, Value::AudioListener(value))) = &state.copied_multi_component else {
            return Err("Copy an Audio Listener first");
        };
        return Ok(SceneOp::SetAudioListenerState { entity_bits: owner.to_bits(), value: Some(*value) });
    }
    let value = state
        .audio
        .copied_source
        .as_ref()
        .ok_or("Copy an Audio Source first")?;
    if value.output_group.is_some() {
        return Err("Copied source has a Mixer group binding");
    }
    let clip = match &value.clip {
        AudioClipRef::None => Clip::None,
        AudioClipRef::BuiltIn(name) if name == "chime" => Clip::BuiltIn("chime"),
        AudioClipRef::BuiltIn(name) if name == "beep" => Clip::BuiltIn("beep"),
        _ => return Err("Copied source needs an asset or an unavailable clip"),
    };
    if !(0.0..=2.0).contains(&value.volume)
        || !(0.05..=4.0).contains(&value.pitch)
        || !value.min_distance.is_finite()
        || !value.max_distance.is_finite()
        || value.min_distance < 0.0
        || value.max_distance < value.min_distance
        || value.loop_region.is_some_and(|[start, stop]| {
            start >= stop || stop > audio::actions::clip_view(app, state, &clip).frames
        })
    {
        return Err("Invalid copied Audio Source settings");
    }
    Ok(SceneOp::SetAudioSource {
        entity_bits: owner.to_bits(),
        value: Some(value.clone()),
    })
}

#[cfg(test)]
mod tests;
