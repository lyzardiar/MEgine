//! `.mscene.ron` + `rkyv` `.mscene.bin` scene serialization, Prefabs, and World snapshot/restore.

use crate::animation_2d::AnimationRuntime2D;
use crate::{AnimationPlayer2D, AnimationTarget2D, SerializedAnimationPlayer2D};
use crate::canvas::{CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use crate::{RectMask2D, RuntimeCanvasEntityBinding, ScrollRect, UiDropdown, UiInputField, UiNavigation, UiSlider, UiToggle};
use crate::record_keys::{SceneRecordId, assign_document_ids, record_id};
pub use crate::canvas::SerializedUiCanvas;
use crate::{ContentSizeFitter, UiLayoutElement, UiLayoutGroup};
pub use crate::canvas_controls::{SerializedScrollRect, SerializedUiInputField};
pub use crate::{SerializedUiDropdown, SerializedUiNavigation, SerializedUiSlider, SerializedUiToggle, UiToggleGroup};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, WorldTransform, sibling_sort_key};
pub use me_ecs::SceneActive;
pub use me_physics::SceneLayer;
use me_physics::{Collider2D, PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, SerializedTilemapCollider2D, reset_physics_2d, set_physics_settings_2d};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, ShadowCastingMode, SpriteRenderer};
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptSlot};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

mod binary;
mod canvas_bindings;
mod legacy;
mod tilemap;
#[cfg(test)]
mod tilemap_tests;
pub use binary::{load_scene_bin, save_scene_bin};
#[cfg(test)]
use binary::SCENE_BIN_MAGIC;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod standard_control_tests;
mod scripts;
mod lighting_2d;
#[cfg(test)]
mod lighting_2d_tests;
#[cfg(test)]
mod particle_2d_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod content_fit_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod physics_tests;
#[cfg(test)]
mod script_tests;
#[cfg(test)]
mod tests;

pub use me_render::Camera3D as SerializedCamera3D;
use me_vfx::{ParticleValidationError, reset_particle_simulation_2d};
pub use me_vfx::SerializedParticleSystem2D;
pub use me_render::{Light2D as SerializedLight2D, ShadowCaster2D as SerializedShadowCaster2D, SpriteRenderer as SerializedSpriteRenderer};
pub use tilemap::{SerializedGrid2D, SerializedGridLayout2D, SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
pub(crate) use tilemap::validate_tile_ref;
use me_ecs::tilemap::{Grid2D, Tilemap};
pub type SerializedRectTransform = RectTransform;
pub type SerializedUiImage = UiImage;
pub type SerializedUiText = UiText;
pub type SerializedUiButton = UiButton;
pub type SerializedRectMask2D = RectMask2D;

pub const SCENE_SCHEMA_VERSION: u32 = 17;

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneName(pub String);

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneTag(pub String);

/// Unity-equivalent Static flag for batching/lightmapping hints.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneStatic(pub bool);

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_tiling() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_cast_on() -> u8 {
    1
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedMeshRenderer {
    pub mesh_id: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub shading_model: u32,
    #[serde(default)]
    pub albedo_tex: u32,
    #[serde(default)]
    pub normal_tex: u32,
    #[serde(default)]
    pub orm_tex: u32,
    #[serde(default)]
    pub emissive_tex: u32,
    #[serde(default)]
    pub alpha_cutoff: f32,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_cast_on")]
    pub cast_shadows: u8,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
    #[serde(default = "default_true")]
    pub dynamic_occlusion: bool,
    #[serde(default = "default_one")]
    pub normal_scale: f32,
    #[serde(default = "default_tiling")]
    pub uv_tiling: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedDirLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub cast_shadows: bool,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedPointLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct EntityRecord {
    pub stable_id: u64,
    pub name: String,
    pub tag: String,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub layer: u8,
    #[serde(default)]
    pub is_static: bool,
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub sibling_index: u32,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    #[serde(default)]
    pub mesh: Option<SerializedMeshRenderer>,
    #[serde(default)]
    pub camera: Option<SerializedCamera3D>,
    #[serde(default)]
    pub dir_light: Option<SerializedDirLight>,
    #[serde(default)]
    pub point_light: Option<SerializedPointLight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<SerializedSpriteRenderer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect_transform: Option<SerializedRectTransform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_scaler: Option<CanvasScaler>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_image: Option<SerializedUiImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_text: Option<SerializedUiText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_button: Option<SerializedUiButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body_2d: Option<RigidBody2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_2d: Option<Collider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation_player_2d: Option<SerializedAnimationPlayer2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_group: Option<UiLayoutGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_element: Option<UiLayoutElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_2d: Option<SerializedGrid2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap: Option<SerializedTilemap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_rect_mask_2d: Option<SerializedRectMask2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scroll_rect: Option<SerializedScrollRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_input_field: Option<SerializedUiInputField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_navigation: Option<SerializedUiNavigation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptSlot>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts_next_slot_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_2d: Option<SerializedLight2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_caster_2d: Option<SerializedShadowCaster2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particle_system_2d: Option<SerializedParticleSystem2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_size_fitter: Option<ContentSizeFitter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_slider: Option<SerializedUiSlider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_toggle: Option<SerializedUiToggle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_toggle_group: Option<UiToggleGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_dropdown: Option<SerializedUiDropdown>,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SceneAsset {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub physics_2d: PhysicsSettings2D,
    pub entities: Vec<EntityRecord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabOverride {
    pub target_name: String,
    pub translation: Option<[f32; 3]>,
    pub base_color: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabAsset {
    pub schema_version: u32,
    pub name: String,
    pub entities: Vec<EntityRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum SceneFormatError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ron parse error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("binary scene decode error: {0}")]
    Binary(String),
    #[error("unsupported scene schema version {0}")]
    UnsupportedVersion(u32),
    #[error("entity {entity}: {reason}")]
    InvalidTilemap { entity: u64, reason: String },
    #[error("entity {entity} ({name}): invalid ParticleSystem2D {source}")]
    InvalidParticleSettings { entity: u64, name: String, source: ParticleValidationError },
}

type SceneRecordData = (
    Entity,
    Option<&'static SceneName>,
    Option<&'static SceneTag>,
    Option<&'static SceneActive>,
    Option<&'static SceneLayer>,
    Option<&'static SceneStatic>,
    Option<&'static ParentEntity>,
    Option<&'static LocalTransform>,
    Option<&'static MeshRenderer>,
    Option<&'static Camera3D>,
    Option<&'static DirectionalLight>,
    Option<&'static PointLight>,
    Option<&'static SiblingIndex>,
    Option<&'static SiblingOrdinal>,
    (Option<&'static SpriteRenderer>, Option<&'static RectTransform>, Option<&'static UiCanvas>, Option<&'static CanvasScaler>,
     Option<&'static UiImage>, Option<&'static UiText>, Option<&'static UiButton>, Option<&'static AnimationPlayer2D>, Option<&'static UiLayoutGroup>, Option<&'static UiLayoutElement>,
     Option<&'static RectMask2D>, Option<&'static ScrollRect>, Option<&'static UiInputField>),
);

/// Snapshot all live scene entities from `World` into a deterministic `SceneAsset`.
/// Uses ECS handle bits for Play/Stop and existing callers that rebind by those bits.
pub fn capture_scene_snapshot(world: &mut World, name: impl Into<String>) -> SceneAsset {
    capture_scene(world, name.into(), |_, entity| entity.to_bits())
}

/// Capture a document for saving. Retains IDs from the loaded file and assigns IDs to new records.
pub fn capture_scene_document(world: &mut World, name: impl Into<String>) -> SceneAsset {
    assign_document_ids(world);
    capture_scene(world, name.into(), record_id)
}

fn capture_scene(world: &mut World, name: String, id_of: impl Fn(&World, Entity) -> u64) -> SceneAsset {
    let mut query = world.query_filtered::<SceneRecordData, With<LocalTransform>>();
    let mut entities: Vec<_> = query.iter(world).map(|row| snapshot_record(world, row, &id_of)).collect();
    entities.sort_unstable_by_key(|(key, _)| *key);
    SceneAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name,
        physics_2d: world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default(),
        entities: entities.into_iter().map(|(_, record)| record).collect(),
    }
}

pub(crate) fn capture_entity_record(world: &mut World, entity: Entity) -> Option<EntityRecord> {
    let mut query = world.query::<SceneRecordData>();
    let row = query.get(world, entity).ok()?;
    Some(snapshot_record(world, row, &|_, entity| entity.to_bits()).1)
}

fn snapshot_record(world: &World, row: <SceneRecordData as QueryData>::Item<'_, '_>, id_of: &impl Fn(&World, Entity) -> u64) -> ((u32, usize, u32), EntityRecord) {
    let (e, sname, stag, sact, slay, sstat, parent, local, mesh, cam, dlight, plight, sibling, ordinal, canvas_components) = row;
    let (sprite, rect, canvas, scaler, image, text, button, animation, layout_group, layout_element, mask, scroll, input) = canvas_components;
    let key = sibling_sort_key(e, sibling, ordinal);
    let local = local.copied().unwrap_or_default();
    let target_id = |entity| world.get::<LocalTransform>(entity).map(|_| id_of(world, entity));
    let control_binding = |binding: RuntimeCanvasEntityBinding| binding.serialize_with(target_id);
    let mut record = EntityRecord {
        stable_id: id_of(world, e),
        name: sname.map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity_{}", e.index_u32())),
        tag: stag.map(|t| t.0.clone()).unwrap_or_default(),
        active: sact.map(|a| a.0).unwrap_or(true),
        layer: slay.map(|l| l.0).unwrap_or(0),
        is_static: sstat.map(|s| s.0).unwrap_or(false),
        parent_id: parent.map(|p| id_of(world, p.0)),
        sibling_index: key.0,
        translation: local.translation,
        rotation: local.rotation,
        scale: local.scale,
        mesh: mesh.map(|m| SerializedMeshRenderer {
            mesh_id: m.mesh_id,
            enabled: m.enabled,
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            shading_model: m.shading_model,
            albedo_tex: m.albedo_tex,
            normal_tex: m.normal_tex,
            orm_tex: m.orm_tex,
            emissive_tex: m.emissive_tex,
            alpha_cutoff: m.alpha_cutoff,
            double_sided: m.double_sided,
            transparent: m.transparent,
            cast_shadows: m.cast_shadows as u8,
            receive_shadows: m.receive_shadows,
            dynamic_occlusion: m.dynamic_occlusion,
            normal_scale: m.normal_scale,
            uv_tiling: m.uv_tiling,
            uv_offset: m.uv_offset,
        }),
        camera: cam.copied(),
        dir_light: dlight.map(|l| SerializedDirLight {
            color: l.color,
            intensity: l.intensity,
            cast_shadows: l.cast_shadows,
        }),
        point_light: plight.map(|l| SerializedPointLight {
            color: l.color,
            intensity: l.intensity,
            range: l.range,
        }),
        sprite: sprite.cloned(),
        rect_transform: rect.copied().map(RectTransform::normalized),
        ui_canvas: canvas.map(|c| SerializedUiCanvas::from_components(*c, scaler.copied().unwrap_or_default(), target_id)),
        canvas_scaler: scaler.copied().filter(|_| canvas.is_none()),
        ui_image: image.cloned(),
        ui_text: text.cloned(),
        ui_button: button.cloned(),
        rigid_body_2d: world.get::<RigidBody2D>(e).copied(),
        collider_2d: world.get::<Collider2D>(e).copied(),
        tilemap_collider_2d: world.get::<SerializedTilemapCollider2D>(e).copied(),
        animation_player_2d: animation.map(|player| player.serialize_with(target_id)),
        layout_group: layout_group.copied(),
        layout_element: layout_element.copied(),
        content_size_fitter: world.get::<ContentSizeFitter>(e).copied(),
        grid_2d: world.get::<Grid2D>(e).copied().map(Into::into),
        tilemap: world.get::<Tilemap>(e).map(|map| SerializedTilemap {
            light_mode: world.get::<me_render::LightMode2D>(e).copied().unwrap_or_default(), ..map.into()
        }),
        ui_rect_mask_2d: mask.copied(),
        ui_scroll_rect: scroll.copied().map(|scroll| scroll.map_bindings(control_binding)),
        ui_input_field: input.cloned().map(|input| input.map_bindings(control_binding)),
        ui_navigation: world.get::<UiNavigation>(e).map(|nav| nav.map_bindings(control_binding)),
        scripts: Vec::new(),
        scripts_next_slot_id: None,
        light_2d: world.get::<SerializedLight2D>(e).cloned(),
        shadow_caster_2d: world.get::<SerializedShadowCaster2D>(e).cloned(),
        particle_system_2d: world.get::<SerializedParticleSystem2D>(e).cloned(),
        ui_slider: world.get::<UiSlider>(e).cloned().map(|slider| slider.map_bindings(control_binding)),
        ui_toggle: world.get::<UiToggle>(e).cloned().map(|toggle| toggle.map_bindings(control_binding)),
        ui_toggle_group: world.get::<UiToggleGroup>(e).copied(),
        ui_dropdown: world.get::<UiDropdown>(e).cloned().map(|dropdown| dropdown.map_bindings(control_binding)),
    };
    if let Some(scripts) = world.get::<ScriptComponents>(e) { record.capture_scripts(scripts, target_id); }
    if let Some(runtime) = world.get_resource::<AnimationRuntime2D>() { runtime.capture_authored_channels(e, &mut record); }
    (key, record)
}

/// Clear scene entities in `World` and restore from a `SceneAsset` snapshot.
pub fn restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> HashMap<u64, Entity> {
    try_restore_scene_snapshot(world, scene).unwrap_or_else(|err| {
        tracing::warn!(%err, "scene snapshot restore rejected");
        HashMap::new()
    })
}

fn particle_record_error(record: &EntityRecord) -> Option<SceneFormatError> {
    let source = record.particle_system_2d.as_ref()?.validate().err()?;
    Some(SceneFormatError::InvalidParticleSettings { entity: record.stable_id, name: record.name.clone(), source })
}

/// Check records before replacing the scene. Keep bad authored emitter values available for repair.
/// The particle simulation validates the same values and leaves those emitters inactive.
pub fn try_restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> Result<HashMap<u64, Entity>, SceneFormatError> {
    let tilemaps = tilemap::prepare_records(&scene.entities)?;
    for err in scene.entities.iter().filter_map(particle_record_error) {
        tracing::warn!(%err, "invalid particle emitter retained for repair");
    }
    AnimationRuntime2D::stop(world);
    reset_particle_simulation_2d(world);
    let existing: Vec<Entity> = world
        .query_filtered::<Entity, With<LocalTransform>>()
        .iter(world)
        .collect();
    for e in existing {
        world.despawn(e);
    }
    if world.contains_resource::<PhysicsWorld2D>() {
        reset_physics_2d(world, scene.physics_2d);
    } else {
        set_physics_settings_2d(world, scene.physics_2d);
        if let Some(mut time) = world.get_resource_mut::<me_app::Time>() {
            time.reset();
        }
    }
    Ok(spawn_prepared_records(world, &scene.entities, scene.schema_version, None, None, None, tilemaps))
}

pub fn instantiate_prefab(
    world: &mut World,
    prefab: &PrefabAsset,
    root_offset: Vec3,
    overrides: &[PrefabOverride],
) -> Vec<Entity> {
    let map = match spawn_records(world, &prefab.entities, prefab.schema_version, Some(root_offset), None, None) {
        Ok(map) => map,
        Err(err) => {
            tracing::warn!(%err, "prefab instantiation rejected");
            return Vec::new();
        }
    };
    for ov in overrides {
        for &e in map.values() {
            let matches = world
                .get::<SceneName>(e)
                .is_some_and(|n| n.0 == ov.target_name);
            if matches {
                if let Some(t) = ov.translation
                    && let Some(mut lt) = world.get_mut::<LocalTransform>(e)
                {
                    lt.translation = t;
                }
                if let Some(c) = ov.base_color
                    && let Some(mut mr) = world.get_mut::<MeshRenderer>(e)
                {
                    mr.base_color = c;
                }
            }
        }
    }
    map.into_values().collect()
}

pub(crate) fn spawn_records(
    world: &mut World,
    records: &[EntityRecord],
    schema_version: u32,
    root_offset: Option<Vec3>,
    external_targets: Option<&HashMap<u64, Entity>>,
    external_binding_ids: Option<&HashMap<u64, u64>>,
) -> Result<HashMap<u64, Entity>, SceneFormatError> {
    if let Some(err) = records.iter().find_map(particle_record_error) { return Err(err); }
    let tilemaps = tilemap::prepare_records(records)?;
    Ok(spawn_prepared_records(world, records, schema_version, root_offset, external_targets, external_binding_ids, tilemaps))
}

fn spawn_prepared_records(
    world: &mut World,
    records: &[EntityRecord],
    schema_version: u32,
    root_offset: Option<Vec3>,
    external_targets: Option<&HashMap<u64, Entity>>,
    external_binding_ids: Option<&HashMap<u64, u64>>,
    tilemaps: Vec<Option<Tilemap>>,
) -> HashMap<u64, Entity> {
    let mut id_map = HashMap::with_capacity(records.len());
    let mut legacy_siblings = HashMap::new();
    for (ordinal, (rec, tilemap)) in records.iter().zip(tilemaps).enumerate() {
        let sibling_index = if schema_version == 2 { next_legacy_index(&mut legacy_siblings, rec.parent_id) } else { rec.sibling_index };
        let entity = spawn_record(world, rec, sibling_index, Some(ordinal), root_offset.filter(|_| rec.parent_id.is_none()), tilemap);
        if root_offset.is_none() && external_binding_ids.is_none() { world.entity_mut(entity).insert(SceneRecordId(rec.stable_id)); }
        if schema_version < 13 && let Some(mut button) = world.get_mut::<UiButton>(entity) {
            canvas_bindings::upgrade_legacy_button(&mut button);
        }
        id_map.insert(rec.stable_id, entity);
    }
    for rec in records {
        let entity = id_map[&rec.stable_id];
        if let Some(parent) = rec.parent_id.and_then(|id| id_map.get(&id).copied()) {
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        let resolve_target = |id| id_map.get(&id).copied().or_else(|| {
            let candidate = *external_targets?.get(&id)?;
            world.get::<LocalTransform>(candidate).map(|_| candidate)
        });
        let player = rec.animation_player_2d.as_ref().map(|animation| animation.resolve(resolve_target));
        let stable_target = |id| resolve_target(id).map(|target| (target, record_id(world, target)));
        let missing_id = |id| external_binding_ids.and_then(|ids| ids.get(&id)).copied().unwrap_or(id);
        let canvas = canvas_bindings::resolve(rec, stable_target, missing_id);
        let scripts = rec.resolve_scripts(|id| stable_target(id).map_or_else(
            || ScriptEntityRef::Missing(missing_id(id)),
            |(target, stable_id)| ScriptEntityRef::bind_stable(target, stable_id),
        ));
        let mut owner = world.entity_mut(entity);
        canvas.insert(&mut owner);
        if let Some(player) = player { owner.insert(player); }
        if let Some(scripts) = scripts { owner.insert(scripts); }
    }
    crate::hierarchy::update_hierarchy_order(world);
    id_map
}

pub(crate) fn spawn_record(world: &mut World, rec: &EntityRecord, sibling_index: u32, ordinal: Option<usize>, offset: Option<Vec3>, tilemap: Option<Tilemap>) -> Entity {
    let mut translation = Vec3::from_array(rec.translation);
    if let Some(offset) = offset { translation += offset; }
    let mut cmd = world.spawn((
        SceneName(rec.name.clone()),
        SceneTag(rec.tag.clone()),
        SceneActive(rec.active),
        SceneLayer(rec.layer),
        SceneStatic(rec.is_static),
        SiblingIndex(sibling_index),
        LocalTransform::from_trs(
            translation,
            Quat::from_array(rec.rotation),
            Vec3::from_array(rec.scale),
        ),
        WorldTransform::IDENTITY,
    ));
    if let Some(m) = &rec.mesh {
        cmd.insert(MeshRenderer {
            mesh_id: m.mesh_id,
            enabled: m.enabled,
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            shading_model: m.shading_model,
            albedo_tex: m.albedo_tex,
            normal_tex: m.normal_tex,
            orm_tex: m.orm_tex,
            emissive_tex: m.emissive_tex,
            alpha_cutoff: m.alpha_cutoff,
            double_sided: m.double_sided,
            transparent: m.transparent,
            cast_shadows: ShadowCastingMode::from_u8(m.cast_shadows),
            receive_shadows: m.receive_shadows,
            dynamic_occlusion: m.dynamic_occlusion,
            normal_scale: m.normal_scale,
            uv_tiling: m.uv_tiling,
            uv_offset: m.uv_offset,
        });
    }
    if let Some(c) = &rec.camera {
        cmd.insert(*c);
    }
    if let Some(l) = &rec.dir_light {
        cmd.insert(DirectionalLight {
            color: l.color,
            intensity: l.intensity,
            cast_shadows: l.cast_shadows,
        });
    }
    if let Some(l) = &rec.point_light {
        cmd.insert(PointLight {
            color: l.color,
            intensity: l.intensity,
            range: l.range,
        });
    }
    if let Some(sprite) = &rec.sprite { cmd.insert(sprite.clone()); }
    if let Some(light) = &rec.light_2d { cmd.insert(light.clone()); }
    if let Some(caster) = &rec.shadow_caster_2d { cmd.insert(caster.clone()); }
    if let Some(particle) = &rec.particle_system_2d { cmd.insert(particle.clone()); }
    if let Some(group) = rec.ui_toggle_group { cmd.insert(group); }
    if let Some(ordinal) = ordinal { cmd.insert(SiblingOrdinal(ordinal)); }
    if let Some(rect) = rec.rect_transform { cmd.insert(rect.normalized()); }
    if let Some(canvas) = rec.ui_canvas { cmd.insert(canvas.into_components()); }
    if let Some(scaler) = rec.canvas_scaler { cmd.insert(scaler); }
    if let Some(image) = &rec.ui_image { cmd.insert(image.clone()); }
    if let Some(text) = &rec.ui_text { cmd.insert(text.clone()); }
    if let Some(button) = &rec.ui_button { cmd.insert(button.clone()); }
    if let Some(body) = rec.rigid_body_2d { cmd.insert(body); }
    if let Some(collider) = rec.collider_2d { cmd.insert(collider); }
    if let Some(tilemap) = rec.tilemap_collider_2d { cmd.insert(tilemap); }
    if let Some(group) = rec.layout_group { cmd.insert(group); }
    if let Some(element) = rec.layout_element { cmd.insert(element); }
    if let Some(fitter) = rec.content_size_fitter { cmd.insert(fitter); }
    if let Some(grid) = rec.grid_2d { cmd.insert(Grid2D::from(grid)); }
    if let Some(tilemap) = tilemap {
        cmd.insert(tilemap);
        if let Some(map) = &rec.tilemap && !map.light_mode.is_lit() { cmd.insert(map.light_mode); }
    }
    if let Some(mask) = rec.ui_rect_mask_2d { cmd.insert(mask); }
    cmd.id()
}

fn next_legacy_index(siblings: &mut HashMap<Option<u64>, u32>, parent_id: Option<u64>) -> u32 {
    let next = siblings.entry(parent_id).or_default();
    let index = *next;
    *next = index.saturating_add(1);
    index
}

fn upgrade_scene(mut scene: SceneAsset) -> Result<SceneAsset, SceneFormatError> {
    let legacy_focus = scene.schema_version < 13;
    match scene.schema_version {
        SCENE_SCHEMA_VERSION => {}
        3..SCENE_SCHEMA_VERSION => scene.schema_version = SCENE_SCHEMA_VERSION,
        2 => {
            let mut siblings = HashMap::new();
            for record in &mut scene.entities {
                record.sibling_index = next_legacy_index(&mut siblings, record.parent_id);
            }
            scene.schema_version = SCENE_SCHEMA_VERSION;
        }
        version => return Err(SceneFormatError::UnsupportedVersion(version)),
    }
    if legacy_focus {
        for button in scene.entities.iter_mut().filter_map(|record| record.ui_button.as_mut()) {
            canvas_bindings::upgrade_legacy_button(button);
        }
    }
    if scene.entities.iter().any(|record| record.animation_player_2d.is_some()) {
        let ids: std::collections::HashSet<_> = scene.entities.iter().map(|record| record.stable_id).collect();
        for record in &mut scene.entities {
            if let Some(player) = &mut record.animation_player_2d {
                let mut slots = std::collections::HashSet::new();
                player.bindings.retain(|binding| binding.slot != 0 && slots.insert(binding.slot));
                player.speed = crate::animation_2d::valid_speed(player.speed);
                for binding in &mut player.bindings {
                    if let AnimationTarget2D::Entity(id) = binding.target && !ids.contains(&id) {
                        binding.target = AnimationTarget2D::Missing(id);
                    }
                }
            }
        }
    }
    tilemap::validate_records(&scene.entities)?;
    scene.normalize_script_records();
    canvas_bindings::normalize_standard_controls(&mut scene.entities);
    scene.entities.iter_mut().for_each(lighting_2d::normalize_layer_masks);
    Ok(scene)
}

fn scene_for_save(scene: &SceneAsset) -> Result<Cow<'_, SceneAsset>, SceneFormatError> {
    if let Some(err) = scene.entities.iter().find_map(particle_record_error) { return Err(err); }
    let normalize = scene.entities.iter().any(|record| record.rect_transform.is_some_and(RectTransform::rotation_needs_normalization));
    if scene.schema_version == SCENE_SCHEMA_VERSION && !normalize
        && scene.entities.iter().all(|record| record.animation_player_2d.is_none() && !record.has_scripts() && !lighting_2d::needs_mask_normalization(record)
            && !canvas_bindings::has_standard_control_bindings(record))
    {
        tilemap::validate_records(&scene.entities)?;
        if scene.entities.iter().all(|record| record.tilemap.as_ref().is_none_or(SerializedTilemap::is_canonical)) {
            return Ok(Cow::Borrowed(scene));
        }
    }
    let mut scene = upgrade_scene(scene.clone())?;
    for record in &mut scene.entities {
        record.rect_transform = record.rect_transform.map(RectTransform::normalized);
        if let Some(tilemap) = &mut record.tilemap { tilemap.canonicalize(); }
    }
    Ok(Cow::Owned(scene))
}

pub fn save_scene_ron(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let text = ron::ser::to_string_pretty(scene_for_save(scene)?.as_ref(), ron::ser::PrettyConfig::default())?;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn load_scene_ron(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    let text = std::fs::read_to_string(path)?;
    upgrade_scene(ron::from_str(&text)?)
}
