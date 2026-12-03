use super::{Editor, Result, require};
use me_asset::ModelSource;
use me_base::{Quat, Vec3};
use me_render::{Camera3D, MeshRenderer};
use me_scene::format::{EntityRecord, SerializedDirLight, SerializedLodGroup, SerializedLodLevel, SerializedLodMemberRef};
use me_scene::skinning_3d::load_gltf_import;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path};

const PACK: &str = "assets/static-mesh-lod-group";
pub(super) const SOURCE: &str = "assets/scenes/lod-author-source.mscene.ron";
pub(super) const NO_BOUNDS: &str = "assets/scenes/lod-author-no-bounds.mscene.ron";
pub(super) const TINY: &str = "assets/scenes/lod-author-tiny-threshold.mscene.ron";
pub(super) const GROUP: u64 = 10;
pub(super) const FINE: u64 = 11;
pub(super) const SPARE: u64 = 14;
pub(super) const EMPTY: u64 = 20;

#[derive(Deserialize)]
struct Script { group: Group, camera_defaults: CameraDefaults, main_light: Light }

#[derive(Deserialize)]
struct Group {
    stable_id: u64,
    local_center: [f32; 3],
    local_diameter: f32,
    translation: [f32; 3],
    scale: [f32; 3],
    thresholds: Vec<f32>,
    members: Vec<Mesh>,
}

#[derive(Deserialize)]
struct Mesh { stable_id: u64, mesh: String, triangles: usize }

#[derive(Deserialize)]
struct CameraDefaults { near: f32, far: f32, perspective_pyy: f32 }

#[derive(Deserialize)]
struct Light { direction: [f32; 3], cast_shadows: bool }

fn entity(id: u64, name: &str, parent: Option<u64>) -> Result<EntityRecord> {
    Ok(ron::from_str(&format!("(stable_id: {id}, name: {name:?}, tag: \"\", parent_id: {parent:?}, sibling_index: {id},
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"))?)
}

pub(super) fn fingerprint(path: &Path) -> Result<String> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) }

pub(super) fn stage(editor: &mut Editor) -> Result<Value> {
    let source = Path::new(PACK);
    let project = editor.state.project_root.clone();
    fs::create_dir_all(project.join("assets/meshes"))?;
    let camera_script = fs::read(source.join("camera-script.json"))?;
    let script: Script = serde_json::from_slice(&camera_script)?;
    let group = script.group;
    require(group.stable_id == GROUP && group.members.len() == 3 && group.thresholds == [0.5, 0.25, 0.0625], "LD-07 fixture requires the three canonical LOD levels")?;
    let mut root = entity(GROUP, "LOD Fixture", None)?;
    root.translation = group.translation;
    root.scale = group.scale;
    root.lod_group = Some(SerializedLodGroup { local_center: group.local_center, local_diameter: group.local_diameter,
        levels: group.thresholds.iter().zip(&group.members).map(|(&min_screen_height, mesh)| SerializedLodLevel { min_screen_height,
            members: vec![SerializedLodMemberRef::Entity(mesh.stable_id)] }).collect() });
    let mut entities = vec![root];
    let mut assets = Vec::new();
    for mesh in &group.members {
        let original = source.join(&mesh.mesh);
        let staged = project.join(&mesh.mesh);
        let original_meta = me_asset::AssetMeta::sidecar_path(&original);
        let staged_meta = me_asset::AssetMeta::sidecar_path(&staged);
        fs::copy(&original, &staged)?;
        fs::copy(&original_meta, &staged_meta)?;
        let model_source = ModelSource::from_file(&project, &staged)?;
        let model = load_gltf_import(&mut editor.app.world, &project, &model_source, 0)?;
        require(model.mesh.indices.len() == mesh.triangles * 3, format!("{} did not import the expected index range", mesh.mesh))?;
        let name = staged.file_stem().and_then(|stem| stem.to_str()).ok_or("LOD mesh has no display name")?;
        let mesh_id = editor.compositor.scene_renderer.upload_named_mesh(name, Some(model_source.relative), &model.mesh).ok_or("LOD mesh upload failed")?;
        let mut member = entity(mesh.stable_id, name, Some(GROUP))?;
        member.mesh = Some((&MeshRenderer { mesh_id, ..Default::default() }).into());
        entities.push(member);
        assets.push(json!({"path": mesh.mesh, "blake3": fingerprint(&staged)?, "meta_blake3": fingerprint(&staged_meta)?,
            "index_count": model.mesh.indices.len(), "index_blake3": blake3::hash(bytemuck::cast_slice(&model.mesh.indices)).to_hex().as_str()}));
    }
    let mut spare = entity(SPARE, "LOD Spare", Some(GROUP))?;
    spare.mesh = entities[1].mesh.clone();
    spare.translation = [1.25, 0.0, 0.0];
    entities.push(spare);
    entities.push(entity(EMPTY, "LOD Add Component Target", None)?);
    let mut camera = entity(21, "Game Camera", None)?;
    camera.translation = [0.0, 0.0, 3.0];
    let CameraDefaults { near, far, perspective_pyy } = script.camera_defaults;
    camera.camera = Some(Camera3D { near, far, fov_y_degrees: (2.0 * perspective_pyy.recip().atan()).to_degrees(), ..Default::default() });
    entities.push(camera);
    let mut light = entity(22, "Main Light", None)?;
    light.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::from_array(script.main_light.direction).normalize()).to_array();
    light.dir_light = Some(SerializedDirLight { color: [1.0; 3], intensity: 3.0, cast_shadows: script.main_light.cast_shadows });
    entities.push(light);
    let mut scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Static Mesh LOD Authoring".into(), physics_2d: Default::default(), physics_3d: Default::default(), entities };
    let mut scenes = Vec::new();
    for path in [SOURCE, TINY, NO_BOUNDS] {
        let lod = scene.entities[0].lod_group.as_mut().unwrap();
        if path == TINY { lod.levels.last_mut().unwrap().min_screen_height = f32::from_bits(1); }
        if path == NO_BOUNDS {
            lod.levels.last_mut().unwrap().min_screen_height = group.thresholds[2];
            lod.levels.iter_mut().for_each(|level| level.members.clear());
        }
        let target = project.join(path);
        crate::scene_document::save_scene_document(&target, path, &scene)?;
        scenes.push(json!({"path": path, "blake3": fingerprint(&target)?}));
    }
    Ok(json!({"camera_script_blake3": blake3::hash(&camera_script).to_hex().as_str(), "assets": assets, "scenes": scenes}))
}
