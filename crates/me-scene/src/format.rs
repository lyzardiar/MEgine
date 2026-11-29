//! `.mscene.ron` + `rkyv` `.mscene.bin` scene serialization, Prefabs, and World snapshot/restore.

use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, ShadowCastingMode};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const SCENE_SCHEMA_VERSION: u32 = 2;

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneName(pub String);

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneTag(pub String);

/// Unity-equivalent GameObject active flag (inactive entities are skipped during rendering & picking).
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneActive(pub bool);

impl Default for SceneActive {
    fn default() -> Self {
        Self(true)
    }
}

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
pub struct SerializedCamera3D {
    pub fov_y_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub clear_color: [f32; 4],
    pub active: bool,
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
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh: Option<SerializedMeshRenderer>,
    pub camera: Option<SerializedCamera3D>,
    pub dir_light: Option<SerializedDirLight>,
    pub point_light: Option<SerializedPointLight>,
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
}

/// Snapshot all live scene entities from `World` into a deterministic `SceneAsset`.
pub fn capture_scene_snapshot(world: &mut World, name: impl Into<String>) -> SceneAsset {
    let mut query = world.query::<(
        Entity,
        Option<&SceneName>,
        Option<&SceneTag>,
        Option<&SceneActive>,
        Option<&SceneLayer>,
        Option<&SceneStatic>,
        Option<&ParentEntity>,
        &LocalTransform,
        Option<&MeshRenderer>,
        Option<&Camera3D>,
        Option<&DirectionalLight>,
        Option<&PointLight>,
    )>();
    let mut entities = Vec::new();
    for (e, sname, stag, sact, slay, sstat, parent, local, mesh, cam, dlight, plight) in query.iter(world) {
        entities.push(EntityRecord {
            stable_id: e.to_bits(),
            name: sname.map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity_{}", e.index_u32())),
            tag: stag.map(|t| t.0.clone()).unwrap_or_default(),
            active: sact.map(|a| a.0).unwrap_or(true),
            layer: slay.map(|l| l.0).unwrap_or(0),
            is_static: sstat.map(|s| s.0).unwrap_or(false),
            parent_id: parent.map(|p| p.0.to_bits()),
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
            camera: cam.map(|c| SerializedCamera3D {
                fov_y_degrees: c.fov_y_degrees,
                near: c.near,
                far: c.far,
                clear_color: c.clear_color,
                active: c.active,
            }),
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
        });
    }
    SceneAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name: name.into(),
        entities,
    }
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
    spawn_records(world, &scene.entities, None)
}

pub fn instantiate_prefab(
    world: &mut World,
    prefab: &PrefabAsset,
    root_offset: Vec3,
    overrides: &[PrefabOverride],
) -> Vec<Entity> {
    let map = spawn_records(world, &prefab.entities, Some(root_offset));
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

fn spawn_records(
    world: &mut World,
    records: &[EntityRecord],
    root_offset: Option<Vec3>,
) -> HashMap<u64, Entity> {
    let mut id_map = HashMap::with_capacity(records.len());
    for rec in records {
        let mut t = Vec3::from_array(rec.translation);
        if rec.parent_id.is_none()
            && let Some(off) = root_offset
        {
            t += off;
        }
        let mut cmd = world.spawn((
            SceneName(rec.name.clone()),
            SceneTag(rec.tag.clone()),
            SceneActive(rec.active),
            SceneLayer(rec.layer),
            SceneStatic(rec.is_static),
            LocalTransform::from_trs(
                t,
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
            cmd.insert(Camera3D {
                fov_y_degrees: c.fov_y_degrees,
                near: c.near,
                far: c.far,
                clear_color: c.clear_color,
                active: c.active,
            });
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
        id_map.insert(rec.stable_id, cmd.id());
    }
    for rec in records {
        if let Some(pid) = rec.parent_id
            && let (Some(&child), Some(&parent)) = (id_map.get(&rec.stable_id), id_map.get(&pid))
        {
            world.entity_mut(child).insert(ParentEntity(parent));
        }
    }
    id_map
}

pub fn save_scene_ron(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let text = ron::ser::to_string_pretty(scene, ron::ser::PrettyConfig::default())?;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn load_scene_ron(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    let text = std::fs::read_to_string(path)?;
    Ok(ron::from_str(&text)?)
}

pub fn save_scene_bin(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(scene)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, &bytes)?;
    Ok(())
}

pub fn load_scene_bin(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    let bytes = std::fs::read(path)?;
    let archived = rkyv::access::<ArchivedSceneAsset, rkyv::rancor::Error>(&bytes)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    rkyv::deserialize::<SceneAsset, rkyv::rancor::Error>(archived)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))
}
