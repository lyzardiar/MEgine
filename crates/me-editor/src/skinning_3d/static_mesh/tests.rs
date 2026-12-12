use super::*;
use crate::state::DiskAssetEntry;
use me_ecs::LocalTransform;
use me_scene::TransactionLog;
use std::{fs, path::PathBuf};

fn triangle(right: f32) -> Vec<u8> {
    let mut geometry = Vec::new();
    for value in [0.0_f32, 0.0, 0.0, right, 0.0, 0.0, 0.0, 1.0, 0.0] {
        geometry.extend(value.to_le_bytes());
    }
    let json = serde_json::json!({
        "asset": {"version": "2.0"}, "buffers": [{"byteLength": geometry.len()}],
        "bufferViews": [{"buffer": 0, "byteLength": geometry.len()}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [right,1,0]}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}], "nodes": [{"mesh": 0}], "scenes": [{"nodes": [0]}], "scene": 0
    });
    let mut json = json.to_string().into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF".to_vec();
    glb.extend(2u32.to_le_bytes());
    glb.extend(((28 + json.len() + geometry.len()) as u32).to_le_bytes());
    glb.extend((json.len() as u32).to_le_bytes());
    glb.extend(*b"JSON");
    glb.extend(json);
    glb.extend((geometry.len() as u32).to_le_bytes());
    glb.extend(*b"BIN\0");
    glb.extend(geometry);
    glb
}

struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E129").join(me_project::unique_id().unwrap());
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn add(&self, folder: &str) -> (PathBuf, AssetMeta) {
        let relative = format!("assets/{folder}/Twin.glb");
        let path = self.0.join(&relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, triangle(1.0)).unwrap();
        let meta = AssetMeta::for_path(&relative, me_asset::ImporterKind::GltfMesh);
        meta.write(&path).unwrap();
        (path, meta)
    }

    fn editor(&self, paths: &[&Path]) -> (App, EditorState, Entity) {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.project_root = self.0.clone();
        state.assets_root = self.0.join("assets");
        state.asset_index = paths.iter().map(|path| DiskAssetEntry {
            name: "Twin.glb".into(), path: path.to_path_buf(), is_dir: false, ext: "glb".into()
        }).collect();
        let entity = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default())).id();
        state.select_entity(Some(entity), &app);
        (app, state, entity)
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn mesh_picker_rechecks_warm_files_preserving_guid_override_and_history() {
    let project = Project::new();
    let (first, first_meta) = project.add("Original");
    let (second, second_meta) = project.add("Other");
    let (mut app, mut state, source) = project.editor(&[&first, &second]);
    let record = me_scene::capture_scene_document(&mut app.world, "Model").entities.into_iter()
        .find(|record| record.mesh.is_some() && record.stable_id == me_scene::scene_record_id(&app.world, source).unwrap()).unwrap();
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Model".into(), entities: vec![record] };
    let reference = me_scene::PrefabSourceRef { guid: None, path: "assets/Test.prefab.ron".into() };
    let entity = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, reference, me_base::Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(entity), &app);
    let select = |app: &mut App, state: &mut EditorState, label: &str| {
        let id = entries(state, app, 720.0).into_iter().find_map(|row| match row {
            MenuEntry::Item { id, label: path, .. } if path == label => Some(id), _ => None,
        }).unwrap();
        assert!(command(state, app, &id, None));
    };
    select(&mut app, &mut state, "assets/Original/Twin.glb");
    select(&mut app, &mut state, "assets/Other/Twin.glb");
    assert_eq!(app.world.get::<StaticMesh3D>(entity).unwrap().model_guid, Some(second_meta.guid));
    state.undo(&mut app).unwrap();
    let previous = app.world.get::<StaticMesh3D>(entity).unwrap().clone();
    assert_eq!(previous.model_guid, Some(first_meta.guid));
    let fields = |app: &App| app.world.get::<me_scene::PrefabInstanceNode>(entity).unwrap().overridden_fields.clone();
    let before = fields(&app);
    assert!(before.contains("mesh.mesh_id"));
    let history = |app: &App| { let log = app.world.resource::<TransactionLog>(); (log.undo_len(), log.redo_len()) };
    let counts = history(&app);
    let assert_preserved = |app: &App| {
        assert_eq!(app.world.get::<StaticMesh3D>(entity), Some(&previous));
        assert_eq!(history(app), counts);
        assert_eq!(fields(app), before);
    };
    fs::write(&second, b"corrupt warm GLB").unwrap();
    select(&mut app, &mut state, "assets/Other/Twin.glb");
    assert_preserved(&app);
    fs::remove_file(&second).unwrap();
    select(&mut app, &mut state, "assets/Other/Twin.glb");
    assert_preserved(&app);
    fs::write(&second, triangle(2.0)).unwrap();
    fs::write(AssetMeta::sidecar_path(&second), b"no usable identity").unwrap();
    select(&mut app, &mut state, "assets/Other/Twin.glb");
    assert_preserved(&app);
    second_meta.write(&second).unwrap();
    state.locked_entities.insert(entity.to_bits());
    assign(&mut state, &mut app, None, &second);
    assert_preserved(&app);
    state.locked_entities.remove(&entity.to_bits());
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<StaticMesh3D>(entity).unwrap().model_guid, Some(second_meta.guid));
}

#[test]
fn mesh_picker_refreshes_changed_gpu_geometry_and_reuses_unchanged_slots() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
    let project = Project::new();
    let (path, meta) = project.add("Model");
    let (mut app, mut state, entity) = project.editor(&[&path]);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    assign(&mut state, &mut app, Some(&mut renderer), &path);
    let first = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    assert_eq!(renderer.mesh_metadata(first).unwrap().aabb_max[0], 1.0);
    let count = renderer.all_meshes().len();
    let undo = app.world.resource::<TransactionLog>().undo_len();
    // No GPU was attached at the time of selection; the next ordinary sync must
    // validate the resident slot instead of reusing the old geometry by GUID.
    fs::write(&path, triangle(2.0)).unwrap();
    assign(&mut state, &mut app, None, &path);
    state.sync_skinning_3d(&mut app, Some(&mut renderer));
    let second = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    assert_ne!(first, second);
    assert_eq!(renderer.mesh_metadata(second).unwrap().aabb_max[0], 2.0);
    assert_eq!(renderer.all_meshes().len(), count + 1);
    assign(&mut state, &mut app, Some(&mut renderer), &path);
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, second);
    assert_eq!(renderer.all_meshes().len(), count + 1);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo);
    assert_eq!(app.world.get::<StaticMesh3D>(entity).unwrap().model_guid, Some(meta.guid));
}
