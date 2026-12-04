//! Route existing Inspector controls through the Prefab authoring transaction.

use crate::state::{CompKind, EditorState};
use me_app::App;
use me_ecs::Entity;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::{PrefabInstanceNode, SceneActive, SceneOp, SceneStatic, TransactionBatch};
use me_scene::format::{SerializedDirLight, SerializedMeshRenderer, SerializedPointLight};
use me_scene::prefab_diff::{PrefabFieldId, PrefabFieldValue};
use me_scene::transaction::{preview_live_prefab_field, read_live_prefab_field};
use serde::Serialize;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct PrefabDrag {
    field: Option<DragValue>,
}

struct DragValue {
    entity: Entity,
    key: PrefabFieldId,
    before: Option<PrefabFieldValue>,
    value: PrefabFieldValue,
}

pub(crate) fn begin(state: &mut EditorState, app: &mut App) {
    finish(app, state, false);
    if !state.is_playing { state.prefab_drag = Some(PrefabDrag::default()); }
}

pub(crate) fn finish(app: &mut App, state: &mut EditorState, commit: bool) -> bool {
    let Some(DragValue { entity, key, before, value }) = state.prefab_drag.take().and_then(|drag| drag.field) else { return false; };
    match preview_live_prefab_field(&mut app.world, entity, &key, before.as_ref()) {
        Ok(()) if commit => commit_field(state, app, entity, key.as_str(), Some(value)),
        Ok(()) => refresh_preview(state, app),
        Err(error) => state.log("ERR", format!("Prefab preview restore failed: {error}")),
    }
    true
}

fn refresh_preview(state: &mut EditorState, app: &mut App) {
    app.tick_edit_only();
    state.refresh_canvas_reference(app);
}

fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, key: &str, value: Option<PrefabFieldValue>) {
    let op = SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value };
    state.commit_tx(app, TransactionBatch { label: format!("Edit {key}"), ops: vec![op] });
}

pub(crate) fn commit_transform(state: &mut EditorState, app: &mut App, entity: Entity, tr: me_ecs::LocalTransform, label: &str) {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetTransform {
        entity_bits: entity.to_bits(), translation: tr.translation, rotation: tr.rotation, scale: tr.scale,
    }] });
}

fn linked(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.is_playing && app.world.get::<PrefabInstanceNode>(entity).is_some()
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, entity: Entity, key: &str, value: &impl Serialize) -> bool {
    if !linked(state, app, entity) { return false; }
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

pub(crate) fn slider(state: &mut EditorState, app: &mut App, entity: Entity, id: &str, t: f32) -> bool {
    let (key, value) = match id {
        "Slider_Metallic" => ("mesh.metallic", t),
        "Slider_Roughness" => ("mesh.roughness", 0.04 + t * 0.96),
        "Slider_NormalScale" => ("mesh.normal_scale", t * 2.0),
        "Slider_LightIntensity" if app.world.get::<DirectionalLight>(entity).is_some() => ("dir_light.intensity", t * 10.0),
        "Slider_LightIntensity" => ("point_light.intensity", t * 40.0),
        "Slider_LightRange" => ("point_light.range", 0.5 + t * 59.5),
        "Slider_CamFov" => ("camera.fov_y_degrees", 20.0 + t * 100.0),
        "Slider_CamNear" => ("camera.near", 0.02 + t * 4.98),
        "Slider_CamFar" => ("camera.far", 20.0 + t * 1980.0),
        _ => return false,
    };
    edit(state, app, entity, key, &value)
}

pub(crate) fn uv(state: &mut EditorState, app: &mut App, entity: Entity, field: &str, initial: [f32; 4], value: f32) -> bool {
    let (key, pair) = match field {
        "UvTile_X" => ("mesh.uv_tiling", [value, initial[1]]), "UvTile_Y" => ("mesh.uv_tiling", [initial[0], value]),
        "UvOff_X" => ("mesh.uv_offset", [value, initial[3]]), "UvOff_Y" => ("mesh.uv_offset", [initial[2], value]),
        _ => return false,
    };
    edit(state, app, entity, key, &pair)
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
        "MrRecvShadowsToggle" => toggle!(MeshRenderer, receive_shadows, "mesh.receive_shadows"),
        "MrDynOccToggle" => toggle!(MeshRenderer, dynamic_occlusion, "mesh.dynamic_occlusion"),
        "DirLightShadowsToggle" => toggle!(DirectionalLight, cast_shadows, "dir_light.cast_shadows"),
        "CamActiveToggle" => toggle!(Camera3D, active, "camera.active"),
        "PickAlbTex_None" => edit(state, app, entity, "mesh.albedo_tex", &0u32),
        "PickNormTex_None" => edit(state, app, entity, "mesh.normal_tex", &0u32),
        "CompCtx_Reset" | "CompCtx_Remove" | "CompCtx_Paste" => component(state, app, entity, name),
        _ => {
            if let Some(id) = name.strip_prefix("Shader_").and_then(|text| text.parse::<u32>().ok()).filter(|id| *id <= 2) {
                edit(state, app, entity, "mesh.shading_model", &id)
            } else if let Some(id) = name.strip_prefix("ShadowMode_").and_then(|text| text.parse::<u8>().ok()).filter(|id| *id <= 3) {
                edit(state, app, entity, "mesh.cast_shadows", &id)
            } else if let Some(id) = name.strip_prefix("MatMesh_").and_then(|text| text.parse::<u32>().ok()) {
                edit(state, app, entity, "mesh.mesh_id", &id)
            } else if let Some(tag) = name.strip_prefix("SetTag_").and_then(|text| text.parse::<usize>().ok()).and_then(|id| crate::state::UNITY_TAGS.get(id)) {
                edit(state, app, entity, "tag", tag)
            } else if let Some((layer, _)) = name.strip_prefix("SetLayer_").and_then(|text| text.parse::<usize>().ok()).and_then(|id| crate::state::UNITY_LAYERS.get(id)) {
                edit(state, app, entity, "layer", layer)
            } else { false }
        }
    }
}

fn component(state: &mut EditorState, app: &mut App, entity: Entity, action: &str) -> bool {
    let Some(kind) = state.context_comp else { return false; };
    let key = match kind {
        CompKind::MeshFilter | CompKind::MeshRenderer | CompKind::Material => "mesh",
        CompKind::DirectionalLight => "dir_light",
        CompKind::PointLight => "point_light",
        CompKind::Camera => "camera",
        _ => return false,
    };
    if action == "CompCtx_Remove" && kind != CompKind::Material {
        commit_field(state, app, entity, key, None);
        return true;
    }
    if action == "CompCtx_Paste" {
        if key != "mesh" || kind == CompKind::MeshFilter { return false; }
        let Some((copy, live)) = state.copied_mesh_renderer.zip(app.world.get::<MeshRenderer>(entity)) else { return true; };
        return edit(state, app, entity, key, &SerializedMeshRenderer::from(&MeshRenderer { mesh_id: live.mesh_id, ..copy }));
    }
    if action != "CompCtx_Reset" { return false; }
    match kind {
        CompKind::MeshFilter => edit(state, app, entity, "mesh.mesh_id", &0u32),
        CompKind::MeshRenderer | CompKind::Material => {
            let Some(mesh) = app.world.get::<MeshRenderer>(entity) else { return true; };
            edit(state, app, entity, key, &SerializedMeshRenderer::from(&MeshRenderer { mesh_id: mesh.mesh_id, ..Default::default() }))
        }
        CompKind::DirectionalLight => {
            let light = DirectionalLight::default();
            edit(state, app, entity, key, &SerializedDirLight { color: light.color, intensity: light.intensity, cast_shadows: light.cast_shadows })
        }
        CompKind::PointLight => {
            let light = PointLight::default();
            edit(state, app, entity, key, &SerializedPointLight { color: light.color, intensity: light.intensity, range: light.range })
        }
        CompKind::Camera => edit(state, app, entity, key, &Camera3D::default()),
        _ => false,
    }
}
