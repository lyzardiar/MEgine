//! `.mscene.ron` + `rkyv` `.mscene.bin` scene serialization, Prefabs, and World snapshot/restore.

use crate::canvas::{CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use crate::{CanvasEntityBinding, RectMask2D, RuntimeCanvasEntityBinding, ScrollRect, UiInputField};
use crate::record_keys::{SceneRecordId, assign_document_ids, record_id};
pub use crate::canvas::SerializedUiCanvas;
pub use crate::canvas_controls::{SerializedScrollRect, SerializedUiInputField};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, WorldTransform, sibling_sort_key};
pub use me_ecs::SceneActive;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, ShadowCastingMode, SpriteRenderer};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

mod legacy;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

pub use me_render::Camera3D as SerializedCamera3D;
pub use me_render::SpriteRenderer as SerializedSpriteRenderer;
pub type SerializedRectTransform = RectTransform;
pub type SerializedUiImage = UiImage;
pub type SerializedUiText = UiText;
pub type SerializedUiButton = UiButton;
pub type SerializedRectMask2D = RectMask2D;

pub const SCENE_SCHEMA_VERSION: u32 = 6;
const SCENE_BIN_MAGIC: &[u8; 8] = b"MSCENE06";
const SCENE_BIN_MAGIC_V5: &[u8; 8] = b"MSCENE05";
const SCENE_BIN_MAGIC_V4: &[u8; 8] = b"MSCENE04";
const SCENE_BIN_MAGIC_V3: &[u8; 8] = b"MSCENE03";

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneName(pub String);

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneTag(pub String);

/// Unity-equivalent 0..31 Layer index (0 = Default, 1 = TransparentFX, 2 = Ignore Raycast, 4 = Water, 5 = UI, ...).
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneLayer(pub u8);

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
    pub ui_rect_mask_2d: Option<SerializedRectMask2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scroll_rect: Option<SerializedScrollRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_input_field: Option<SerializedUiInputField>,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SceneAsset {
    pub schema_version: u32,
    pub name: String,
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
     Option<&'static UiImage>, Option<&'static UiText>, Option<&'static UiButton>,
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
        entities: entities.into_iter().map(|(_, record)| record).collect(),
    }
}

pub(crate) fn capture_entity_record(world: &mut World, entity: Entity) -> Option<EntityRecord> {
    let mut query = world.query::<SceneRecordData>();
    let row = query.get(world, entity).ok()?;
    Some(snapshot_record(world, row, &|_, entity| entity.to_bits()).1)
}

fn snapshot_record(world: &World, row: <SceneRecordData as QueryData>::Item<'_, '_>, id_of: &impl Fn(&World, Entity) -> u64) -> ((u32, usize, u32), EntityRecord) {
    let (e, sname, stag, sact, slay, sstat, parent, local, mesh, cam, dlight, plight, sibling, ordinal, (sprite, rect, canvas, scaler, image, text, button, mask, scroll, input)) = row;
    let key = sibling_sort_key(e, sibling, ordinal);
    let local = local.copied().unwrap_or_default();
    let target_id = |entity| world.get::<LocalTransform>(entity).map(|_| id_of(world, entity));
    let control_binding = |binding: RuntimeCanvasEntityBinding| binding.serialize_with(target_id);
    let record = EntityRecord {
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
        ui_rect_mask_2d: mask.copied(),
        ui_scroll_rect: scroll.copied().map(|scroll| scroll.map_bindings(control_binding)),
        ui_input_field: input.cloned().map(|input| input.map_bindings(control_binding)),
    };
    (key, record)
}

/// Clear scene entities in `World` and restore from a `SceneAsset` snapshot.
pub fn restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> HashMap<u64, Entity> {
    let existing: Vec<Entity> = world
        .query_filtered::<Entity, With<LocalTransform>>()
        .iter(world)
        .collect();
    for e in existing {
        world.despawn(e);
    }
    spawn_records(world, &scene.entities, scene.schema_version, None, None)
}

pub fn instantiate_prefab(
    world: &mut World,
    prefab: &PrefabAsset,
    root_offset: Vec3,
    overrides: &[PrefabOverride],
) -> Vec<Entity> {
    let map = spawn_records(world, &prefab.entities, prefab.schema_version, Some(root_offset), None);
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
) -> HashMap<u64, Entity> {
    let mut id_map = HashMap::with_capacity(records.len());
    let mut legacy_siblings = HashMap::new();
    for (ordinal, rec) in records.iter().enumerate() {
        let sibling_index = if schema_version == 2 { next_legacy_index(&mut legacy_siblings, rec.parent_id) } else { rec.sibling_index };
        let entity = spawn_record(world, rec, sibling_index, Some(ordinal), root_offset.filter(|_| rec.parent_id.is_none()));
        if root_offset.is_none() { world.entity_mut(entity).insert(SceneRecordId(rec.stable_id)); }
        id_map.insert(rec.stable_id, entity);
    }
    for rec in records {
        let entity = id_map[&rec.stable_id];
        if let Some(parent) = rec.parent_id.and_then(|id| id_map.get(&id).copied()) {
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        let resolve = |id| id_map.get(&id).copied().or_else(|| {
            let candidate = *external_targets?.get(&id)?;
            world.get::<LocalTransform>(candidate).map(|_| candidate)
        });
        let resolve_control = |binding: CanvasEntityBinding| {
            binding.resolve_with(|id| resolve(id).map(|target| (target, record_id(world, target))))
        };
        let scroll = rec.ui_scroll_rect.map(|scroll| scroll.map_bindings(resolve_control));
        let input = rec.ui_input_field.clone().map(|input| input.map_bindings(resolve_control));
        if let Some(canvas) = rec.ui_canvas {
            let binding = canvas.camera_binding.resolve_with(resolve);
            world.get_mut::<UiCanvas>(entity).unwrap().camera_binding = binding;
        }
        if let Some(scroll) = scroll { world.entity_mut(entity).insert(scroll); }
        if let Some(input) = input { world.entity_mut(entity).insert(input); }
    }
    crate::hierarchy::update_hierarchy_order(world);
    id_map
}

pub(crate) fn spawn_record(world: &mut World, rec: &EntityRecord, sibling_index: u32, ordinal: Option<usize>, offset: Option<Vec3>) -> Entity {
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
    if let Some(ordinal) = ordinal { cmd.insert(SiblingOrdinal(ordinal)); }
    if let Some(rect) = rec.rect_transform { cmd.insert(rect.normalized()); }
    if let Some(canvas) = rec.ui_canvas { cmd.insert(canvas.into_components()); }
    if let Some(scaler) = rec.canvas_scaler { cmd.insert(scaler); }
    if let Some(image) = &rec.ui_image { cmd.insert(image.clone()); }
    if let Some(text) = &rec.ui_text { cmd.insert(text.clone()); }
    if let Some(button) = &rec.ui_button { cmd.insert(button.clone()); }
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
    Ok(scene)
}

fn scene_for_save(scene: &SceneAsset) -> Result<Cow<'_, SceneAsset>, SceneFormatError> {
    let normalize = scene.entities.iter().any(|record| record.rect_transform.is_some_and(RectTransform::rotation_needs_normalization));
    if scene.schema_version == SCENE_SCHEMA_VERSION && !normalize { return Ok(Cow::Borrowed(scene)); }
    let mut scene = upgrade_scene(scene.clone())?;
    for record in &mut scene.entities {
        record.rect_transform = record.rect_transform.map(RectTransform::normalized);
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

pub fn save_scene_bin(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(scene_for_save(scene)?.as_ref())
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut output = Vec::with_capacity(SCENE_BIN_MAGIC.len() + bytes.len());
    output.extend_from_slice(SCENE_BIN_MAGIC);
    output.extend_from_slice(&bytes);
    std::fs::write(path, output)?;
    Ok(())
}

pub fn load_scene_bin(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    let bytes = std::fs::read(path)?;
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V5) {
        return upgrade_scene(legacy::decode_bin_v5(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V4) {
        return upgrade_scene(legacy::decode_bin_v4(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V3) {
        return upgrade_scene(legacy::decode_bin_v3(payload)?);
    }
    let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC) else {
        if bytes.starts_with(b"MSCENE") { return Err(SceneFormatError::Binary("unknown MSCENE archive header".into())); }
        return upgrade_scene(legacy::decode_bin_v2(&bytes)?);
    };
    let archived = rkyv::access::<ArchivedSceneAsset, rkyv::rancor::Error>(payload)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    let scene = rkyv::deserialize::<SceneAsset, rkyv::rancor::Error>(archived)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != SCENE_SCHEMA_VERSION { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(scene)
}
