//! Authoring commands for scene listener arbitration and recovery.

use super::{EditorState, FocusPanel, select};
use me_app::App;
use me_audio::AudioListener;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_render::Camera3D;
use me_scene::{SceneOp, SerializedAudioListener, TransactionBatch};

pub(in crate::state::audio) fn host_name(app: &App, entity: Entity) -> &str {
    app.world.get::<me_scene::SceneName>(entity).map_or("GameObject", |name| name.0.as_str())
}

pub(in crate::state::audio) fn order(app: &App, entity: Entity) -> (u32, u64, u64) {
    let bits = entity.to_bits();
    (app.world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0), me_scene::scene_record_id(&app.world, entity).unwrap_or(bits), bits)
}

pub(in crate::state::audio) fn inactive_ancestor(app: &App, mut entity: Entity) -> Option<Entity> {
    for _ in 0..app.world.entities().len() {
        if app.world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return Some(entity); }
        entity = app.world.get::<ParentEntity>(entity)?.0;
        if !app.world.entities().contains(entity) { return None; }
    }
    Some(entity)
}

fn eligible_hosts(app: &App) -> impl Iterator<Item = Entity> + '_ {
    let world = &app.world;
    let component = world.component_id::<WorldTransform>();
    world.archetypes().iter().filter(move |archetype| component.is_some_and(|id| archetype.contains(id)))
        .flat_map(|archetype| archetype.entities()).map(|row| row.id()).filter(|&entity| inactive_ancestor(app, entity).is_none())
}

pub(in crate::state::audio) fn standby_count(app: &App) -> usize {
    eligible_hosts(app).filter(|&entity| app.world.get::<AudioListener>(entity).is_some_and(|listener| listener.enabled)
        && app.world.get::<Camera3D>(entity).is_some_and(|camera| !camera.active)).count()
}

pub(in crate::state::audio) fn recovery_targets(app: &App) -> (Option<Entity>, Option<Entity>) {
    let editable = || eligible_hosts(app).filter(|&entity| app.world.get::<LocalTransform>(entity).is_some());
    let camera = editable().filter(|&entity| app.world.get::<Camera3D>(entity).is_some_and(|camera| camera.active)
        && app.world.get::<AudioListener>(entity).is_none()).min_by_key(|&entity| order(app, entity));
    let disabled = editable().filter(|&entity| app.world.get::<AudioListener>(entity).is_some_and(|listener| !listener.enabled))
        .min_by_key(|&entity| (app.world.get::<Camera3D>(entity).is_some_and(|camera| !camera.active), order(app, entity)));
    (camera, disabled)
}

fn listener_op(entity: Entity, enabled: bool) -> SceneOp {
    SceneOp::SetAudioListenerState { entity_bits: entity.to_bits(), value: Some(SerializedAudioListener { enabled }) }
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) -> bool {
    if state.is_playing || state.is_paused || ops.is_empty() { return false; }
    if ops.iter().any(|op| match op {
        SceneOp::SetAudioListenerState { entity_bits, .. } | SceneOp::SetCameraActive { entity_bits, .. } => state.locked_entities.contains(entity_bits),
        _ => false,
    }) { state.status_message = "Object is locked".into(); return false; }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some()
}

pub(super) fn set_enabled(state: &mut EditorState, app: &mut App, entity: Entity, enabled: bool, label: &str) -> bool {
    if app.world.get::<AudioListener>(entity).is_none_or(|listener| listener.enabled == enabled) { return false; }
    commit(state, app, label, vec![listener_op(entity, enabled)])
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(entity) = state.inspected_entity() else { return false; };
    let resolution = me_scene::resolve_scene_audio_listener(&app.world);
    let winner = resolution.active;
    let own = app.world.get::<AudioListener>(entity).copied();
    let target = match id {
        "AudioLstSelectWinnerBtn" => winner,
        "AudioLstSelectConflictBtn" => resolution.conflicts.first().copied(),
        "AudioLstSelectInactiveAncestorBtn" => inactive_ancestor(app, entity),
        "AudioLstEnabledToggle" | "AudioLstDisableSelfBtn" => {
            if let Some(listener) = own { set_enabled(state, app, entity, id == "AudioLstEnabledToggle" && !listener.enabled, "Set Audio Listener Enabled"); }
            None
        }
        "AudioLstRemoveSelfBtn" => {
            if own.is_some() {
                commit(state, app, "Remove Audio Listener", vec![SceneOp::SetAudioListenerState { entity_bits: entity.to_bits(), value: None }]);
            }
            None
        }
        "AudioLstDisableOthersBtn" | "AudioLstMakeOnlyActiveBtn" => {
            let allowed = if id == "AudioLstDisableOthersBtn" { winner == Some(entity) } else { resolution.conflicts.contains(&entity) };
            if allowed && !resolution.conflicts.is_empty() {
                let ops = winner.into_iter().chain(resolution.conflicts).filter(|&other| other != entity).map(|other| listener_op(other, false)).collect();
                commit(state, app, "Resolve Audio Listener Conflict", ops);
            }
            None
        }
        "AudioLstActivateCamBtn" => {
            if winner == Some(entity) && resolution.tier == Some(1) && resolution.conflicts.is_empty() {
                commit(state, app, "Activate Listener Camera", vec![SceneOp::SetCameraActive { entity_bits: entity.to_bits(), active: true }]);
            }
            None
        }
        "AudioFixAttachToCamBtn" | "AudioFixEnableExistingLstBtn" => {
            if winner.is_none() && super::source(app, entity).is_some_and(|source| source.spatial) {
                let (camera, disabled) = recovery_targets(app);
                let (host, label) = if id == "AudioFixAttachToCamBtn" { (camera, "Attach Audio Listener to Camera") } else { (disabled, "Enable Audio Listener") };
                if let Some(host) = host { commit(state, app, label, vec![listener_op(host, true)]); }
            }
            None
        }
        _ => return false,
    };
    if let Some(target) = target { select(state, app, Some(target), FocusPanel::Hierarchy); }
    true
}
