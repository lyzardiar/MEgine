//! Track a single pointer gesture for Inspector components and Prefab fields.

use crate::state::EditorState;
use me_app::App;
use me_ecs::Entity;
use me_render::{Camera3D, MeshRenderer};
use me_scene::{PrefabInstanceNode, SceneActive, SceneOp, SceneStatic, TransactionBatch};
use me_scene::prefab_diff::{PrefabFieldId, PrefabFieldValue};
use me_scene::transaction::{preview_live_prefab_field, read_live_prefab_field};
use serde::Serialize;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct PrefabDrag {
    pub(crate) camera: Option<crate::inspector_actions::camera::Drag>,
    field: Option<DragValue>,
    pub(crate) material: Option<crate::inspector_actions::material::Drag>,
    pub(crate) light: Option<crate::inspector_actions::light3d::Drag>,
    pub(crate) canvas_color: Option<(crate::canvas_color::CanvasColor, Vec<Entity>)>,
    pub(crate) component: Option<Box<crate::inspector_actions::fields::Preview>>,
}

impl PrefabDrag {
    pub(crate) fn can_stage_material(&self) -> bool { self.field.is_none() && self.camera.is_none() && self.light.is_none() }
    pub(crate) fn can_stage_light(&self) -> bool { self.field.is_none() && self.camera.is_none() && self.material.is_none() }
    pub(crate) fn has_field(&self) -> bool { self.field.is_some() || self.light.is_some() || self.material.is_some() }
}

struct DragValue {
    entity: Entity,
    key: PrefabFieldId,
    before: Option<PrefabFieldValue>,
    value: PrefabFieldValue,
}

pub(crate) fn begin(state: &mut EditorState, app: &mut App) {
    finish(app, state, false);
    if !state.is_playing || crate::asset_db::material_inspector::active(state) { state.prefab_drag = Some(PrefabDrag::default()); }
}

pub(crate) fn finish(app: &mut App, state: &mut EditorState, commit: bool) -> bool {
    let commit = commit && crate::color_picker::valid_canvas_drag(state);
    let Some(mut session) = state.prefab_drag.take() else { return false };
    if session.canvas_color.is_some() { state.anim2d.finish_key_edit_drag(commit); }
    if crate::asset_db::material_inspector::finish(state, commit) { return true; }
    if let Some(material) = session.material.take() {
        material.finish(state, app, commit);
        return true;
    }
    if let Some(camera) = session.camera.take() {
        camera.finish(app, state, commit);
        return true;
    }
    if let Some(light) = session.light.take() {
        light.finish(state, app, commit);
        return true;
    }
    if let Some(preview) = session.component { preview.finish(state, app, commit); return true; }
    let Some(DragValue { entity, key, before, value }) = session.field else { return false };
    match preview_live_prefab_field(&mut app.world, entity, &key, before.as_ref()) {
        Ok(()) if commit => commit_field(state, app, entity, key.as_str(), Some(value)),
        Ok(()) => refresh_preview(state, app),
        Err(error) => state.log("ERR", format!("Prefab preview restore failed: {error}")),
    }
    true
}

pub(crate) fn refresh_preview(state: &mut EditorState, app: &mut App) {
    app.tick_edit_only();
    state.refresh_canvas_reference(app);
}

fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, key: &str, value: Option<PrefabFieldValue>) {
    let op = SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value };
    state.commit_tx(app, TransactionBatch { label: format!("Edit {key}"), ops: vec![op] });
}

fn linked(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.is_playing && app.world.get::<PrefabInstanceNode>(entity).is_some()
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, entity: Entity, key: &str, value: &impl Serialize) -> bool {
    if !linked(state, app, entity) { return false; }
    if state.prefab_drag.as_ref().is_some_and(|drag| drag.camera.is_some() || drag.material.is_some()) { return true; }
    if crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, key) {
        state.status_message = "Nested placement is locked in the scene".into();
        return true;
    }
    let value = match PrefabFieldValue::new(value) {
        Ok(value) => value,
        Err(error) => { state.log("ERR", error.to_string()); return true; }
    };
    if state.prefab_drag.is_none() {
        commit_field(state, app, entity, key, Some(value));
        return true;
    }
    let key = key.parse::<PrefabFieldId>().expect("registered Inspector field");
    let result = (|| {
        let drag = state.prefab_drag.as_mut().expect("active Prefab drag");
        if let Some(field) = &mut drag.field {
            if field.entity != entity || field.key != key { return Ok(()); }
            preview_live_prefab_field(&mut app.world, entity, &key, Some(&value))?;
            field.value = value;
        } else {
            let before = read_live_prefab_field(&mut app.world, entity, &key)?;
            preview_live_prefab_field(&mut app.world, entity, &key, Some(&value))?;
            drag.field = Some(DragValue { entity, key, before, value });
        }
        Ok::<_, me_scene::transaction::TxError>(())
    })();
    match result {
        Ok(()) => refresh_preview(state, app),
        Err(error) => state.log("ERR", error.to_string()),
    }
    true
}
pub(crate) fn command(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) -> bool {
    if !linked(state, app, entity) { return false; }
    macro_rules! toggle {
        ($component:ty, $member:ident, $key:literal) => {
            app.world.get::<$component>(entity).map(|value| !value.$member).is_some_and(|value| edit(state, app, entity, $key, &value))
        };
    }
    match name {
        "InspActiveToggle" => { let next = !app.world.get::<SceneActive>(entity).is_none_or(|value| value.0); edit(state, app, entity, "active", &next) }
        "InspStaticToggle" => { let next = !app.world.get::<SceneStatic>(entity).is_some_and(|value| value.0); edit(state, app, entity, "is_static", &next) }
        "MrEnabledToggle" => toggle!(MeshRenderer, enabled, "mesh.enabled"),
        "MrDynOccToggle" => toggle!(MeshRenderer, dynamic_occlusion, "mesh.dynamic_occlusion"),
        "MrRecvShadowsToggle" => toggle!(MeshRenderer, receive_shadows, "mesh.receive_shadows"),
        "CamActiveToggle" => toggle!(Camera3D, active, "camera.active"),
        _ => {
            if let Some(id) = name.strip_prefix("ShadowMode_").and_then(|text| text.parse::<u8>().ok()).filter(|id| *id <= 3) {
                edit(state, app, entity, "mesh.cast_shadows", &id)
            } else if let Some(tag) = name.strip_prefix("SetTag_").and_then(|text| text.parse::<usize>().ok()).and_then(|id| crate::state::UNITY_TAGS.get(id)) {
                edit(state, app, entity, "tag", tag)
            } else if let Some((layer, _)) = name.strip_prefix("SetLayer_").and_then(|text| text.parse::<usize>().ok()).and_then(|id| crate::state::UNITY_LAYERS.get(id)) {
                edit(state, app, entity, "layer", layer)
            } else { false }
        }
    }
}
