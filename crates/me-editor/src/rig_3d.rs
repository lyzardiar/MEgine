use me_app::App;
use me_base::Mat4;
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_render::{ExtractedScene, SkinPaletteStatus, SkinnedMesh3D};
use me_scene::{RigPreview3D, RigPreviewCache3D, RigPreviewError3D, SceneOp, SerializedRig3D, TransactionBatch};
use std::{cell::RefCell, sync::Arc};

use crate::state::EditorState;

mod inspector;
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
    preview: RefCell<RigPreviewCache3D>,
}

pub(crate) const FOLD: &str = "Fold_Rig3D";
pub(crate) const LAYERS: &str = "Fold_Rig3dLayers";
pub(crate) const ROOT: &str = "Fold_Rig3dRootMotion";
pub(crate) const IK: &str = "Fold_Rig3dTwoBoneIk";

pub(crate) fn prefab_anchor(key: &str) -> Option<&'static str> {
    match key {
        me_scene::RIG_LAYERS_FIELD => Some(LAYERS),
        me_scene::RIG_ROOT_MOTION_FIELD => Some(ROOT),
        me_scene::RIG_TWO_BONE_IK_FIELD => Some(IK),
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

fn sample_config(state: &EditorState, app: &App, entity: Entity, config: &SerializedRig3D) -> Result<Arc<RigPreview3D>, RigPreviewError3D> {
    state.rig_3d.preview.borrow_mut().sample(&app.world, entity, config, time(state, entity))
}

fn sample(state: &EditorState, app: &App, entity: Entity) -> Option<Result<Arc<RigPreview3D>, RigPreviewError3D>> {
    if state.is_playing || state.is_paused { return None; }
    let authored = app.world.get::<SerializedRig3D>(entity)?;
    let config = state.rig_3d.drag.as_ref().and_then(|drag| drag.config_if_current(state, app, entity)).unwrap_or(authored);
    Some(sample_config(state, app, entity, config))
}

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
        None => Err(format!("No authored 3D Rig for {entity:?}")),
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
