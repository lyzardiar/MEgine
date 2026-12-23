//! Component commands shared by the Inspector and the Component menu.
use crate::canvas_ops::edit_op;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{CompKind as Kind, EditorState, OpenMenu, audio};
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_physics::{Collider2D, Collider3D, RigidBody2D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use me_scene::{CanvasComponentEdit as Edit, MaterialMaps, SceneOp, SerializedAudioListener, SerializedAudioSource, TransactionBatch};

#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Transform(LocalTransform),
    Mesh(MeshRenderer, MaterialMaps),
    Directional(DirectionalLight),
    Point(PointLight),
    Spot(SpotLight),
    Camera(Camera3D),
    Body3D(RigidBody3D),
    Collider3D(Collider3D),
    Body2D(RigidBody2D),
    Collider2D(Collider2D),
    AudioSource(Box<SerializedAudioSource>),
    AudioListener(SerializedAudioListener),
    Timeline(Box<TimelinePlayer>),
    Animator(Box<AnimatorController>),
}

pub(crate) fn timeline() -> TimelinePlayer { TimelinePlayer { duration: 4.0, looping: true, ..Default::default() } }

impl Value {
    pub(super) fn read(app: &App, e: Entity, kind: Kind) -> Option<Self> {
        let world = &app.world;
        Some(match kind {
            Kind::Transform => Self::Transform(*world.get(e)?),
            Kind::MeshFilter | Kind::MeshRenderer | Kind::Material => Self::Mesh(*world.get(e)?, world.get::<MaterialMaps>(e).cloned().unwrap_or_default()),
            Kind::DirectionalLight => Self::Directional(*world.get(e)?),
            Kind::PointLight => Self::Point(*world.get(e)?),
            Kind::SpotLight => Self::Spot(*world.get(e)?),
            Kind::Camera => Self::Camera(*world.get(e)?),
            Kind::RigidBody => Self::Body3D(*world.get(e)?),
            Kind::Collider => Self::Collider3D(*world.get(e)?),
            Kind::RigidBody2D => Self::Body2D(*world.get(e)?),
            Kind::Collider2D => Self::Collider2D(world.get::<Collider2D>(e)?.clone()),
            Kind::AudioSource => Self::AudioSource(Box::new(audio::actions::authored_source(app, e)?)),
            Kind::AudioListener => Self::AudioListener((*world.get::<me_audio::AudioListener>(e)?).into()),
            Kind::Timeline => Self::Timeline(Box::new(world.get::<TimelinePlayer>(e)?.clone())),
            Kind::Animator => Self::Animator(Box::new(world.get::<AnimatorController>(e)?.clone())),
            _ => return None,
        })
    }

    fn defaults(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Transform => Self::Transform(LocalTransform::IDENTITY),
            Kind::MeshFilter | Kind::MeshRenderer | Kind::Material => Self::Mesh(Default::default(), MaterialMaps::default()),
            Kind::DirectionalLight => Self::Directional(Default::default()),
            Kind::PointLight => Self::Point(Default::default()),
            Kind::SpotLight => Self::Spot(Default::default()),
            Kind::Camera => Self::Camera(Camera3D { active: false, ..Default::default() }),
            Kind::RigidBody2D => Self::Body2D(Default::default()),
            Kind::Collider2D => Self::Collider2D(Default::default()),
            Kind::AudioSource => Self::AudioSource(Box::default()),
            Kind::AudioListener => Self::AudioListener(Default::default()),
            Kind::Timeline => Self::Timeline(Box::new(timeline())),
            Kind::Animator => Self::Animator(Box::default()),
            _ => return None,
        })
    }

    // The three Mesh sections share one ECS component. Only replace the visible section.
    fn section(self, kind: Kind, app: &App, e: Entity) -> Self {
        let Self::Mesh(source, maps) = self else { return self; };
        let maps = if kind == Kind::Material { maps } else { app.world.get::<MaterialMaps>(e).cloned().unwrap_or_default() };
        let live = app.world.get::<MeshRenderer>(e).copied().unwrap_or_default();
        let with_renderer = |renderer: MeshRenderer, material| MeshRenderer {
            mesh_id: live.mesh_id, enabled: renderer.enabled, cast_shadows: renderer.cast_shadows,
            receive_shadows: renderer.receive_shadows, dynamic_occlusion: renderer.dynamic_occlusion, ..material
        };
        Self::Mesh(match kind {
            Kind::MeshFilter => MeshRenderer { mesh_id: source.mesh_id, ..live },
            Kind::MeshRenderer => with_renderer(source, live),
            Kind::Material => with_renderer(live, source),
            _ => live,
        }, maps)
    }

    pub(super) fn op(self, e: Entity) -> SceneOp {
        let edit = match self {
            Self::Transform(tr) => return SceneOp::SetTransform { entity_bits: e.to_bits(), translation: tr.translation, rotation: tr.rotation, scale: tr.scale },
            Self::Mesh(v, maps) => Edit::Mesh(Some(v), (!maps.is_empty()).then(|| Box::new(maps))),
            Self::Directional(v) => Edit::DirectionalLight(Some(v)),
            Self::Point(v) => Edit::PointLight(Some(v)),
            Self::Spot(v) => Edit::SpotLight(Some(v)),
            Self::Camera(v) => Edit::Camera(Some(v)),
            Self::Body3D(body) => return SceneOp::SetRigidBody3D { entity_bits: e.to_bits(), body: Some(body) },
            Self::Collider3D(collider) => return SceneOp::SetCollider3D { entity_bits: e.to_bits(), collider: Some(collider) },
            Self::Body2D(body) => Edit::RigidBody2D(Some(body)),
            Self::Collider2D(collider) => Edit::Collider2D(Some(collider)),
            Self::AudioSource(value) => return SceneOp::SetAudioSource { entity_bits: e.to_bits(), value: Some(*value) },
            Self::AudioListener(value) => return SceneOp::SetAudioListenerState { entity_bits: e.to_bits(), value: Some(value) },
            Self::Timeline(v) => Edit::Timeline(Some(v)),
            Self::Animator(v) => Edit::Animator(Some(v)),
        };
        edit_op(e, edit)
    }
}

pub(crate) fn supports(kind: Kind) -> bool {
    matches!(kind, Kind::Transform | Kind::MeshFilter | Kind::MeshRenderer | Kind::Material | Kind::DirectionalLight | Kind::PointLight | Kind::SpotLight | Kind::Camera | Kind::RigidBody | Kind::Collider | Kind::RigidBody2D | Kind::Collider2D | Kind::AudioSource | Kind::AudioListener | Kind::Timeline | Kind::Animator)
}

pub(crate) fn exists(app: &App, e: Entity, kind: Kind) -> bool {
    match kind {
        Kind::MeshRenderer | Kind::MeshFilter | Kind::Material => app.world.get::<MeshRenderer>(e).is_some(),
        Kind::Camera => app.world.get::<Camera3D>(e).is_some(),
        Kind::RigidBody => app.world.get::<RigidBody3D>(e).is_some(),
        Kind::Collider => app.world.get::<Collider3D>(e).is_some(),
        Kind::RigidBody2D => app.world.get::<RigidBody2D>(e).is_some(),
        Kind::Collider2D => app.world.get::<Collider2D>(e).is_some(),
        Kind::AudioSource => app.world.get::<me_audio::AudioSource>(e).is_some(),
        Kind::AudioListener => app.world.get::<me_audio::AudioListener>(e).is_some(),
        Kind::DirectionalLight => app.world.get::<DirectionalLight>(e).is_some(),
        Kind::PointLight => app.world.get::<PointLight>(e).is_some(),
        Kind::SpotLight => app.world.get::<SpotLight>(e).is_some(),
        Kind::Timeline => app.world.get::<TimelinePlayer>(e).is_some(),
        Kind::Animator => app.world.get::<AnimatorController>(e).is_some(),
        Kind::Transform => app.world.get::<LocalTransform>(e).is_some(),
        _ => false,
    }
}

const LIGHTS: [Kind; 3] = [Kind::DirectionalLight, Kind::PointLight, Kind::SpotLight];

fn blocked(state: &EditorState, app: &App, e: Entity, kind: Kind) -> &'static str {
    if state.is_playing || state.is_paused { "Read-only while playing" }
    else if state.locked_entities.contains(&e.to_bits()) { "Object is locked" }
    else if app.world.get::<LocalTransform>(e).is_none() { "Select a GameObject" }
    else if !supports(kind) || matches!(kind, Kind::Transform | Kind::Material) { "Cannot add separately" }
    else if exists(app, e, kind) { "Already added" }
    else if matches!(kind, Kind::RigidBody2D | Kind::Collider2D) && app.world.get::<me_physics::CompositeCollider2D>(e).is_some() { crate::physics_2d::composite::GROUP_CONFLICT }
    else if LIGHTS.contains(&kind) && LIGHTS.iter().any(|k| exists(app, e, *k)) { "Change Light Type" }
    else { "" }
}

pub(crate) fn editable(state: &EditorState, e: Entity, kind: Kind) -> bool {
    !state.locked_entities.contains(&e.to_bits()) && (!(state.is_playing || state.is_paused) || !matches!(kind, Kind::RigidBody | Kind::Collider | Kind::RigidBody2D | Kind::Collider2D | Kind::AudioSource | Kind::AudioListener))
}

pub(crate) fn can_paste_new(state: &EditorState, app: &App) -> bool {
    state.inspected_entities().len() == 1 && state.copied_component.as_ref().is_some_and(|(kind, _)| state.inspected_entity().is_some_and(|e| blocked(state, app, e, *kind).is_empty()))
}

pub(crate) fn kind_for_add(id: &str) -> Option<Kind> {
    Some(match id {
        "AddComp_Mesh" | "mesh" => Kind::MeshRenderer,
        "AddComp_Camera" | "camera" => Kind::Camera,
        "AddComp_DirLight" | "dir_light" => Kind::DirectionalLight,
        "AddComp_Light" | "light" | "point_light" => Kind::PointLight,
        "AddComp_SpotLight" | "spot_light" => Kind::SpotLight,
        "AddComp_AudioSrc" | "audio_source" => Kind::AudioSource,
        "AddComp_AudioLst" | "audio_listener" => Kind::AudioListener,
        "AddComp_Timeline" | "timeline" => Kind::Timeline,
        "AddComp_Animator" | "animator" => Kind::Animator,
        _ => return None,
    })
}

pub(crate) fn target(state: &EditorState) -> Option<Entity> {
    if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() }
}

pub(crate) fn entry(state: &EditorState, app: &App, id: &str, icon: char, kind: Kind) -> MenuEntry {
    let reason = target(state).map_or("Select a GameObject", |e| blocked(state, app, e, kind));
    let label = if kind == Kind::MeshRenderer { "Mesh Filter + Mesh Renderer" } else { kind.label() };
    item_ex(id, Some(icon), label, reason, reason.is_empty(), false)
}

pub(crate) fn add(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind) {
    let reason = blocked(state, app, e, kind);
    if !reason.is_empty() { state.status_message = reason.into(); return; }
    if let Some(value) = Value::defaults(kind) { commit(state, app, e, kind, value, "Add"); }
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, value: Value, verb: &str) {
    if !editable(state, e, kind) || app.world.get_entity(e).is_err() { return; }
    if let Value::Transform(tr) = value { super::transforms::edit(state, app, verb, |_| Some(tr)); return; }
    let before = Value::read(app, e, kind);
    if before.as_ref() == Some(&value) { return; }
    if let Value::Camera(camera) = &value && !crate::inspector_camera_stack_2d::replacement_allowed(&app.world, e, camera) {
        state.status_message = "Camera Stack requires an active orthographic camera".into();
        return;
    }
    if state.commit_tx(app, TransactionBatch { label: format!("{verb} {}", kind.label()), ops: vec![value.op(e)] }).is_none() { return; }
    if let Some(Value::AudioSource(old)) = &before { audio::actions::sync_source_edit(state, app, e, old); }
    if before.is_none() {
        match kind {
            Kind::RigidBody => state.fold_rigidbody = false,
            Kind::Collider => state.fold_collider = false,
            Kind::RigidBody2D => { state.canvas_fields_folded.remove("P2FoldBody"); }
            Kind::Collider2D => { state.canvas_fields_folded.remove("P2FoldCollider"); }
            Kind::AudioSource => state.fold_audio = false,
            Kind::AudioListener => state.audio.fold_listener = false,
            _ => {}
        }
    }
}

pub(crate) fn apply_animation(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, value: Value) -> Result<(), String> {
    if state.locked_entities.contains(&e.to_bits()) || app.world.get_entity(e).is_err() { return Err("Target is locked or missing".into()); }
    if Value::read(app, e, kind).as_ref() == Some(&value) { return Ok(()); }
    let mut ops = Vec::new();
    if let Value::Timeline(tl) = &value {
        let before = app.world.get::<LocalTransform>(e).ok_or("Timeline requires a Transform")?;
        let mut tr = *before;
        tl.apply_to_transform(&mut tr);
        if tr != *before { ops.push(Value::Transform(tr).op(e)); }
    }
    ops.push(value.op(e));
    state.commit_tx(app, TransactionBatch { label: format!("Apply {}", kind.label()), ops }).ok_or("Unable to apply animation")?;
    Ok(())
}

fn remove_op(e: Entity, kind: Kind) -> Option<SceneOp> {
    let edit = match kind {
        Kind::MeshFilter | Kind::MeshRenderer => Edit::Mesh(None, None),
        Kind::DirectionalLight => Edit::DirectionalLight(None),
        Kind::PointLight => Edit::PointLight(None),
        Kind::SpotLight => Edit::SpotLight(None),
        Kind::Camera => return Some(SceneOp::RemoveCamera3D { entity_bits: e.to_bits() }),
        Kind::AudioSource => return Some(SceneOp::SetAudioSource { entity_bits: e.to_bits(), value: None }),
        Kind::AudioListener => return Some(SceneOp::SetAudioListenerState { entity_bits: e.to_bits(), value: None }),
        Kind::Timeline => Edit::Timeline(None),
        Kind::Animator => Edit::Animator(None),
        _ => return None,
    };
    Some(edit_op(e, edit))
}

pub(super) fn context(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    if name == "CompCtx_PasteNew" {
        if can_paste_new(state, app) && let Some((kind, copy)) = state.copied_component.clone() {
            commit(state, app, e, kind, copy.section(kind, app, e), "Paste New");
        }
        return true;
    }
    let Some(kind) = state.context_comp.filter(|kind| supports(*kind)) else { return false; };
    if state.inspected_entities().len() > 1 && (kind != Kind::Transform || name == "CompCtx_Copy") { return true; }
    if !exists(app, e, kind) { return true; }
    if (kind == Kind::MeshFilter || kind == Kind::MeshRenderer && name == "CompCtx_Remove") && app.world.get::<me_render::SkinnedMesh3D>(e).is_some() {
        state.status_message = "Mesh is bound to Skinned Mesh 3D. Use Rebind Model.".into();
        return true;
    }
    if name == "CompCtx_Copy" {
        state.copied_component = Value::read(app, e, kind).map(|value| (kind, value));
        state.log("INFO", format!("Copied {}", kind.label()));
        return true;
    }
    if !editable(state, e, kind) { return true; }
    if matches!(kind, Kind::RigidBody | Kind::Collider) && matches!(name, "CompCtx_Reset" | "CompCtx_Remove") { return false; }
    match name {
        "CompCtx_ResetPosition" | "CompCtx_ResetRotation" | "CompCtx_ResetScale" if kind == Kind::Transform => {
            super::transforms::edit(state, app, name, |mut tr| {
                match name {
                    "CompCtx_ResetPosition" => tr.translation = [0.0; 3],
                    "CompCtx_ResetRotation" => tr.rotation = LocalTransform::IDENTITY.rotation,
                    _ => tr.scale = [1.0; 3],
                }
                Some(tr)
            });
        }
        "CompCtx_Reset" => {
            if let Some(mut value) = Value::defaults(kind) {
                if let Value::Camera(camera) = &mut value && let Some(before) = app.world.get::<Camera3D>(e) {
                    camera.active = before.active;
                    camera.projection = before.projection;
                }
                commit(state, app, e, kind, value.section(kind, app, e), "Reset");
            }
        }
        "CompCtx_Paste" => {
            if let Some((_, copy)) = state.copied_component.as_ref().filter(|(source, _)| *source == kind) {
                commit(state, app, e, kind, copy.clone().section(kind, app, e), "Paste");
            }
        }
        "CompCtx_Remove" if kind == Kind::RigidBody2D => return crate::physics_2d::handle_command("P2RemoveBody", state, app),
        "CompCtx_Remove" if kind == Kind::Collider2D => return crate::physics_2d::handle_command("P2RemoveCollider", state, app),
        "CompCtx_Remove" => {
            let reason = crate::inspector_camera_follow_2d::actions::camera_remove_reason(state, app, kind);
            if !reason.is_empty() { state.status_message = reason.into(); return true; }
            if let Some(op) = remove_op(e, kind) {
                let mut ops = Vec::new();
                if kind == Kind::Camera && app.world.get::<me_render::CameraStack2D>(e).is_some() {
                    ops.push(SceneOp::SetCameraStack2D { entity_bits: e.to_bits(), stack: None });
                }
                ops.push(op);
                if state.commit_tx(app, TransactionBatch { label: format!("Remove {}", kind.label()), ops }).is_some()
                    && kind == Kind::AudioSource && state.audio.preview_owner == Some(audio::Owner::Source(e)) { audio::importer::invalidate_preview(state, app); }
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn light_types(state: &EditorState, app: &App, current: Kind) -> Vec<MenuEntry> {
    LIGHTS.iter().map(|&kind| {
        let (id, label) = match kind {
            Kind::DirectionalLight => ("LightType_Directional", "Directional"),
            Kind::PointLight => ("LightType_Point", "Point"),
            _ => ("LightType_Spot", "Spot"),
        };
        let enabled = state.inspected_entity().is_some_and(|e| !state.locked_entities.contains(&e.to_bits()) && (kind == current || !exists(app, e, kind)));
        item_ex(id, None, label, "", enabled, kind == current)
    }).collect()
}

pub(super) fn change_light(name: &str, state: &mut EditorState, app: &mut App, e: Entity) {
    let to = match name {
        "LightType_Directional" => Kind::DirectionalLight,
        "LightType_Point" => Kind::PointLight,
        "LightType_Spot" => Kind::SpotLight,
        _ => return,
    };
    let Some(from) = state.context_comp.filter(|k| LIGHTS.contains(k)) else { return; };
    if exists(app, e, to) || state.locked_entities.contains(&e.to_bits()) { return; }
    let (color, intensity, range, cast_shadows) = match Value::read(app, e, from) {
        Some(Value::Directional(v)) => (v.color, v.intensity, PointLight::default().range, v.cast_shadows),
        Some(Value::Point(v)) => (v.color, v.intensity, v.range, true),
        Some(Value::Spot(v)) => (v.color, v.intensity, v.range, v.cast_shadows),
        _ => return,
    };
    let next = match to {
        Kind::DirectionalLight => Value::Directional(DirectionalLight { color, intensity, cast_shadows }),
        Kind::PointLight => Value::Point(PointLight { color, intensity, range }),
        _ => Value::Spot(SpotLight { color, intensity, range, cast_shadows, ..Default::default() }.normalized()),
    };
    let Some(remove) = remove_op(e, from) else { return; };
    if state.commit_tx(app, TransactionBatch { label: "Change Light Type".into(), ops: vec![remove, next.op(e)] }).is_some() {
        state.context_comp = Some(to);
        state.fold_light = false;
        state.canvas_fields_folded.remove("Fold_PointLight");
        state.canvas_fields_folded.remove("Fold_SpotLight");
    }
}
