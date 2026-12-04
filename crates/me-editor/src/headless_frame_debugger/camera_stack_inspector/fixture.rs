use super::{AB, Result, Row, Stack, State, require};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, SceneEntityBinding};
use me_scene::format::{EntityRecord, SerializedCameraStack2D, SerializedCameraStackOverlay2D};
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, load_scene_bin, load_scene_ron};
use serde::Serialize;
use std::{fs, path::Path};

pub(super) const SOURCE: &str = "assets/scenes/cs-authoring-source.mscene.ron";
pub(super) const BASE: u64 = 101;
pub(super) const A: u64 = 102;
const B: u64 = 103;

#[derive(Serialize)]
pub(super) struct SavedScene {
    scene: String,
    blake3: String,
    sidecar_blake3: String,
    expected_center_rgb: Option<[u8; 3]>,
}

pub(super) fn initial() -> State {
    State { stack: Stack { id: BASE, enabled: true, base_mask: 1, rows: vec![
        Row { camera: SceneEntityBinding::Entity(A), mask: 1 << 1 }, Row { camera: SceneEntityBinding::Entity(B), mask: 1 << 2 },
    ] }, dirty: false, undo: 0, redo: 0, playing: false, paused: false }
}

pub(super) fn stage(project: &Path) -> Result<SavedScene> {
    let entity = |id: u64, name: &str, order: u32, z: f32| -> Result<EntityRecord> {
        Ok(ron::from_str(&format!(r#"(stable_id: {id}, name: {name:?}, tag: "", sibling_index: {order},
            translation: (0.0,0.0,{z:.1}), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"#))?)
    };
    let camera = |id, name, order, clear_color| -> Result<EntityRecord> {
        let mut record = entity(id, name, order, 10.0_f32)?;
        record.camera = Some(Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, clear_color,
            clear_flags: CameraClearFlags::SolidColor, ..Default::default() });
        Ok(record)
    };
    let mut base = camera(BASE, "Base", 0, [0.0, 0.0, 0.0, 1.0])?;
    let stack = initial().stack;
    base.camera_stack_2d = Some(to_disk(&stack));
    let mut entities = vec![base, camera(A, "A", 1, [0.0; 4])?, camera(B, "B", 2, [1.0, 0.0, 1.0, 1.0])?];
    for (layer, name, (r, g, b, a)) in [(0, "Blue Center", (0.0, 0.0, 1.0, 1.0)), (1, "Red Center", (1.0, 0.0, 0.0, 0.5)), (2, "Green Center", (0.0, 1.0, 0.0, 0.5))] {
        let mut record = entity(110 + u64::from(layer), name, 3 + u32::from(layer), 0.0)?;
        record.layer = layer;
        record.sprite = Some(ron::from_str(&format!("(color: ({r:.1},{g:.1},{b:.1},{a:.1}), size: Some((3.0,3.0)), light_mode: Unlit)"))?);
        entities.push(record);
    }
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Camera Stack 2D Inspector".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities };
    let path = project.join(SOURCE);
    crate::scene_document::save_scene_document(&path, SOURCE, &scene)?;
    verify_saved(&path, SOURCE, &stack, Some(AB))
}

fn to_disk(stack: &Stack) -> SerializedCameraStack2D {
    SerializedCameraStack2D { enabled: stack.enabled, base_layer_mask: stack.base_mask,
        overlays: stack.rows.iter().map(|row| SerializedCameraStackOverlay2D { camera: row.camera, layer_mask: row.mask }).collect() }
}

pub(super) fn verify_saved(path: &Path, relative: &str, stack: &Stack, expected_center_rgb: Option<[u8; 3]>) -> Result<SavedScene> {
    let scene = if relative.ends_with(".bin") { load_scene_bin(path)? } else { load_scene_ron(path)? };
    let base = scene.entities.iter().find(|entity| entity.stable_id == stack.id).ok_or("saved scene missing the Base author ID")?;
    require(base.camera_stack_2d.as_ref() == Some(&to_disk(stack)), format!("{relative}: saved author order, stable IDs or masks differ"))?;
    let hash = |path: &Path| -> Result<String> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) };
    Ok(SavedScene { scene: relative.into(), blake3: hash(path)?, sidecar_blake3: hash(&me_asset::AssetMeta::sidecar_path(path))?, expected_center_rgb })
}
