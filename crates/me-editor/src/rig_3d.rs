use me_app::App;
use me_base::Mat4;
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_render::{ExtractedScene, SkinPaletteStatus, SkinnedMesh3D};
use me_scene::{RigPreview3D, RigPreviewCache3D, RigPreviewError3D, SceneOp, SerializedRig3D, TransactionBatch};
use me_scene::skinning_3d::RigAim3D;
use std::{cell::RefCell, sync::Arc};

use crate::state::EditorState;

mod inspector;
mod inspector_constraints;
mod scene;
#[cfg(test)]
mod tests;

pub(crate) use inspector::{build, command, finish_field, picker_entries};
pub(crate) use scene::{cancel_drag, motion, outlines, pointer, refresh};

#[derive(Default)]
pub(crate) struct RigUi {
    picker: Option<inspector::Picker>,
    number: Option<inspector::NumberDraft>,
    drag: Option<scene::Drag>,
    time: Option<(Entity, f32)>,
    aim: Option<AimDraft>,
    preview: RefCell<RigPreviewCache3D>,
}

struct AimDraft {
    entity: Entity,
    skin: SkinnedMesh3D,
    config: RigAim3D,
}

pub(crate) const FOLD: &str = "Fold_Rig3D";
pub(crate) const LAYERS: &str = "Fold_Rig3dLayers";
pub(crate) const ROOT: &str = "Fold_Rig3dRootMotion";
pub(crate) const IK: &str = "Fold_Rig3dTwoBoneIk";
pub(crate) const CONSTRAINTS: &str = "Fold_Rig3dConstraints";
pub(crate) const FOOT_IK: &str = "Fold_Rig3dFootIk";
pub(crate) const AIM: &str = "Fold_Rig3dAim";

pub(crate) fn prefab_anchor(key: &str) -> Option<&'static str> {
    match key {
        me_scene::RIG_LAYERS_FIELD => Some(LAYERS),
        me_scene::RIG_ROOT_MOTION_FIELD => Some(ROOT),
        me_scene::RIG_TWO_BONE_IK_FIELD => Some(IK),
        me_scene::RIG_CONSTRAINTS_FIELD => Some(CONSTRAINTS),
        me_scene::RIG_FOOT_IK_FIELD => Some(FOOT_IK),
        _ => None,
    }
}

fn editable(state: &EditorState, app: &App, entity: Entity) -> bool {
    state.inspected_entities() == [entity] && crate::skinning_3d::read_only(state, entity).is_none()
        && app.world.get::<SkinnedMesh3D>(entity).is_some() && !crate::inspector_panel::prefab::apply::writing(state)
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, config: SerializedRig3D, label: &str) -> bool {
    if !editable(state, app, entity) { return false; }
    let config = (config != SerializedRig3D::default()).then_some(config);
    if app.world.get::<SerializedRig3D>(entity) == config.as_ref() { return false; }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![
        SceneOp::SetRig3D { entity_bits: entity.to_bits(), value: config.map(Box::new) },
    ] }).is_some()
}

pub(crate) fn close_picker(state: &mut EditorState) { state.rig_3d.picker = None; }

pub(crate) fn reset(state: &mut EditorState) {
    if state.rig_3d.picker.is_some() { state.close_menus(); }
    inspector::clear_number(state);
    state.rig_3d = RigUi::default();
}

fn time(state: &EditorState, entity: Entity) -> f32 {
    state.rig_3d.time.filter(|(owner, _)| *owner == entity).map_or(0.0, |(_, time)| time)
}

fn aim_config<'a>(state: &'a EditorState, app: &App, entity: Entity) -> Option<&'a RigAim3D> {
    let skin = app.world.get::<SkinnedMesh3D>(entity)?;
    state.rig_3d.aim.as_ref().filter(|draft| draft.entity == entity
        && (draft.skin.model_guid, &draft.skin.model_path, draft.skin.skin_index) == (skin.model_guid, &skin.model_path, skin.skin_index)).map(|draft| &draft.config)
}

fn sample_config(state: &EditorState, app: &App, entity: Entity, config: &SerializedRig3D) -> Result<Arc<RigPreview3D>, RigPreviewError3D> {
    state.rig_3d.preview.borrow_mut().sample_with_aim(&app.world, entity, config, aim_config(state, app, entity), time(state, entity))
}

fn sample(state: &EditorState, app: &App, entity: Entity) -> Option<Result<Arc<RigPreview3D>, RigPreviewError3D>> {
    if state.is_playing || state.is_paused { return None; }
    let authored = app.world.get::<SerializedRig3D>(entity);
    if authored.is_none() && aim_config(state, app, entity).is_none() { return None; }
    let empty = SerializedRig3D::default();
    let authored = authored.unwrap_or(&empty);
    let config = state.rig_3d.drag.as_ref().and_then(|drag| drag.config_if_current(state, app, entity)).unwrap_or(authored);
    Some(sample_config(state, app, entity, config))
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn validate_capture_preview(state: &EditorState, app: &App, entity: Entity, seconds: f32) -> Result<(), String> {
    if state.rig_3d.time != Some((entity, seconds)) {
        return Err(match state.rig_3d.time {
            Some((owner, time)) => format!("3D Rig Preview Time is {time}s for {owner:?}, expected {seconds}s for {entity:?}"),
            None => format!("3D Rig Preview Time was not set for {entity:?}, expected {seconds}s"),
        });
    }
    match sample(state, app, entity) {
        Some(Ok(_)) => Ok(()),
        Some(Err(error)) => Err(error.to_string()),
        None if state.is_playing || state.is_paused => Err("3D Rig preview is unavailable in Play mode".into()),
        None => Err(format!("No 3D Rig or Aim Preview for {entity:?}")),
    }
}

fn model(app: &App, entity: Entity, preview: &RigPreview3D) -> Option<Mat4> {
    let Some(local) = preview.owner_local else { return Some(app.world.get::<WorldTransform>(entity)?.to_mat4()); };
    let local = WorldTransform::from_affine(local.to_affine()).to_mat4();
    let world = match app.world.get::<ParentEntity>(entity) {
        Some(parent) => app.world.get::<WorldTransform>(parent.0)?.to_mat4() * local,
        None => local,
    };
    world.is_finite().then_some(world)
}

pub(crate) fn apply_scene_preview(scene: &mut ExtractedScene, state: &EditorState, app: &App) {
    let Some(entity) = state.inspected_entity().filter(|entity| scene.draws.iter().any(|draw| draw.entity == *entity)) else { return };
    let Some(Ok(sample)) = sample(state, app, entity) else { return };
    let model = model(app, entity, &sample);
    for draw in scene.draws.iter_mut().filter(|draw| draw.entity == entity) {
        let Some(skin) = draw.skin.filter(|skin| skin.status() == SkinPaletteStatus::Skinned) else { continue };
        let [offset, count, ..] = skin.skin_info();
        let (offset, count) = (offset as usize, count as usize);
        if offset == 0 || count != sample.matrices.palette.len() { continue; }
        if let Some(slice) = scene.skin_matrices.get_mut(offset..offset.saturating_add(count)) {
            slice.copy_from_slice(&sample.matrices.palette);
            if let Some(model) = model { draw.model = model; }
        }
    }
}
