use super::{App, AssetMeta, BodyKind, Collider3D, ColliderGeometry3D, EditorState, ImporterKind, LocalTransform, MeshRenderer, Prepared, RigidBody3D, TransactionLog, poll, running};
use crate::{sprite_importer::handle_command, state::FocusPanel};
use me_base::{AssetGuid, Vec3};
use me_scene::{format::capture_scene_document, skinning_3d::StaticMesh3D};
use std::{fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

struct Fixture {
    state: EditorState,
    app: App,
    source: PathBuf,
    model: PathBuf,
    _stage: me_project::StagingDir,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_b24_terrain/unit");
        fs::create_dir_all(&base).unwrap();
        let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let assets = stage.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let source = assets.join("Hills.png");
        write_heightmap(&source, 0);
        AssetMeta::for_path("assets/Hills.png", ImporterKind::TextureColor).write(&source).unwrap();
        let mut state = EditorState::for_project(stage.path().into(), assets.clone());
        state.focus_panel = FocusPanel::Project;
        state.selected_asset = Some(source.clone());
        state.cam_target = Vec3::new(3.0, 1.0, -2.0);
        let app = crate::build_editor_shell_app(true);
        Self { state, app, source, model: assets.join("Hills_Terrain.glb"), _stage: stage }
    }

    fn command(&mut self, id: &str) {
        assert!(handle_command(id, &mut self.state, &mut self.app), "Unhandled terrain test command {id}");
    }

    fn open_panel(&mut self) {
        self.command("TerrainToggle");
        self.command("SpriteImportPick_TerrainGrid_0");
        self.command("SpriteImportPick_TerrainPines_0");
    }

    fn finish_job(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while running(&self.state) {
            assert!(Instant::now() < deadline, "Terrain test preparation timed out");
            if !poll(&mut self.state) { thread::sleep(Duration::from_millis(5)); }
        }
    }

    fn prepare(&mut self) -> &Prepared {
        self.command("TerrainPrepare");
        assert!(running(&self.state));
        self.finish_job();
        let panel = self.state.tools.terrain.as_ref().expect("Terrain panel disappeared during preparation");
        assert!(panel.error.is_none(), "Terrain prepare error: {:?}", panel.error);
        panel.ready.as_ref().expect("Terrain preparation did not produce a result")
    }

    fn edit(&mut self) {
        self.command("TerrainEdit");
        assert!(running(&self.state));
        self.finish_job();
        let panel = self.state.tools.terrain.as_ref().unwrap();
        assert!(panel.draft.is_some() && panel.ready.is_none(), "{:?}", panel.error);
    }

    fn heights(&self) -> &[f32] {
        self.state.tools.terrain.as_ref().unwrap().draft.as_ref().unwrap().field.samples()
    }

    fn reject(&mut self, command: &str, message: &str) {
        self.command(command);
        let panel = self.state.tools.terrain.as_ref().expect("Failed action closed the Terrain panel");
        assert!(panel.ready.is_none() && panel.job.is_none());
        assert!(panel.error.as_deref().is_some_and(|error| error.contains(message)), "Expected {message:?}, got {:?}", panel.error);
        assert!(self.state.selected.is_none());
        assert!(!self.state.scene_dirty);
        assert!(self.app.world.get_resource::<TransactionLog>().is_none_or(|log| log.undo_len() == 0));
    }

    fn assert_unpublished(&self) {
        assert!(!self.model.exists() && !AssetMeta::sidecar_path(&self.model).exists());
    }
}

fn write_heightmap(path: &Path, offset: u8) {
    image::GrayImage::from_fn(9, 9, |x, z| image::Luma([(x * 9 + z * 8) as u8 + offset])).save(path).unwrap();
}

#[test]
fn zero_pines_places_one_ground_primitive_and_round_trips_the_binary_scene() {
    let mut fixture = Fixture::new();
    let source_before = fs::read(&fixture.source).unwrap();
    let source_sidecar = AssetMeta::sidecar_path(&fixture.source);
    let source_meta_before = fs::read(&source_sidecar).unwrap();
    fixture.open_panel();
    let prepared = fixture.prepare();
    assert_eq!(prepared.trees, 0);
    let expected_ground = prepared.ground.clone();
    let ColliderGeometry3D::TriMesh { vertices, indices } = &expected_ground else { panic!("expected ground TriMesh") };
    assert_eq!((vertices.len(), indices.len()), (81, 128));
    fixture.assert_unpublished();
    fixture.command("TerrainPlace");

    let entity = fixture.state.selected.expect("Terrain was not selected after Place");
    let meta = AssetMeta::read(&fixture.model, "", ImporterKind::Raw).unwrap();
    assert_eq!(meta.importer, ImporterKind::GltfMesh);
    assert!(!meta.guid.is_zero());
    let glb = fs::read(&fixture.model).unwrap();
    let document = gltf::binary::Glb::from_slice(&glb).unwrap();
    let header: serde_json::Value = serde_json::from_slice(&document.json).unwrap();
    assert_eq!(header["meshes"][0]["primitives"].as_array().unwrap().len(), 1);
    assert_eq!(header["asset"]["extras"]["planted"].as_u64(), Some(0));
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert_eq!(fs::read(source_sidecar).unwrap(), source_meta_before);

    let world = &mut fixture.app.world;
    let binding = world.get::<StaticMesh3D>(entity).unwrap().clone();
    assert_eq!(binding.model_guid, Some(meta.guid));
    assert_eq!(binding.model_path, "assets/Hills_Terrain.glb");
    assert!(world.get::<MeshRenderer>(entity).unwrap().enabled);
    let body = *world.get::<RigidBody3D>(entity).unwrap();
    let collider = *world.get::<Collider3D>(entity).unwrap();
    assert!(body.enabled && body.kind == BodyKind::Fixed && collider.enabled && !collider.is_sensor);
    assert_eq!(world.get::<LocalTransform>(entity).unwrap().translation, fixture.state.cam_target.to_array());
    assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&expected_ground));

    let binary = fixture.state.assets_root.join("Terrain.mscene.bin");
    me_scene::save_scene_bin(&binary, &capture_scene_document(world, "Test Terrain")).unwrap();
    let decoded = me_scene::load_scene_bin(&binary).unwrap();
    let [record] = decoded.entities.as_slice() else { panic!("expected one terrain record") };
    assert_eq!(record.static_mesh_3d.as_ref(), Some(&binding));
    assert_eq!(record.rigid_body_3d, Some(body));
    assert_eq!(record.collider_3d, Some(collider));
    assert_eq!(record.collider_geometry_3d.as_ref(), Some(&expected_ground));
}

#[test]
fn edits_and_closing_discard_prepared_heightmaps() {
    let mut fixture = Fixture::new();
    fixture.open_panel();
    fixture.prepare();
    fixture.command("SpriteImportPick_TerrainGrid_1");
    assert!(fixture.state.tools.terrain.as_ref().unwrap().ready.is_none());
    fixture.command("TerrainPlace");
    fixture.assert_unpublished();

    fixture.command("TerrainPrepare");
    assert!(running(&fixture.state));
    fixture.command("TerrainToggle");
    fixture.finish_job();
    assert!(fixture.state.tools.terrain.is_none());

    fixture.open_panel();
    fixture.prepare();
    fixture.state.selected_asset = None;
    assert!(poll(&mut fixture.state));
    assert!(fixture.state.tools.terrain.is_none());
    fixture.assert_unpublished();
}

#[test]
fn changed_source_png_and_sidecar_invalidate_placement() {
    let mut fixture = Fixture::new();
    let original = fs::read(&fixture.source).unwrap();
    fixture.open_panel();
    fixture.prepare();
    write_heightmap(&fixture.source, 8);
    let external_source = fs::read(&fixture.source).unwrap();
    fixture.reject("TerrainPlace", "Image or metadata changed");
    fixture.assert_unpublished();
    assert_eq!(fs::read(&fixture.source).unwrap(), external_source);

    fs::write(&fixture.source, original).unwrap();
    fixture.prepare();
    let mut external = AssetMeta::for_path("assets/Hills.png", ImporterKind::TextureColor);
    external.guid = AssetGuid::from_hash(b"external terrain source GUID");
    external.write(&fixture.source).unwrap();
    let sidecar = AssetMeta::sidecar_path(&fixture.source);
    let external_sidecar = fs::read(&sidecar).unwrap();
    fixture.reject("TerrainPlace", "Image or metadata changed");
    fixture.assert_unpublished();
    assert_eq!(fs::read(sidecar).unwrap(), external_sidecar);
}

#[test]
fn target_conflicts_preserve_existing_files_and_require_a_fresh_prepare() {
    let mut fixture = Fixture::new();
    fixture.open_panel();
    let sidecar = AssetMeta::sidecar_path(&fixture.model);
    fixture.prepare();
    fs::write(&fixture.model, b"another GLB").unwrap();
    fixture.reject("TerrainPlace", "Prepare again to choose a free GLB name");
    assert_eq!(fs::read(&fixture.model).unwrap(), b"another GLB");
    assert!(!sidecar.exists());
    fs::remove_file(&fixture.model).unwrap();

    fixture.prepare();
    fs::write(&sidecar, b"another sidecar").unwrap();
    fixture.reject("TerrainPlace", "Prepare again to choose a free GLB name");
    assert!(!fixture.model.exists());
    assert_eq!(fs::read(&sidecar).unwrap(), b"another sidecar");
    assert_eq!(fixture.prepare().output.file_name().unwrap(), "Hills_Terrain_2.glb");
}

#[test]
fn terrain_prepare_requires_a_native_clean_image_and_edit_mode() {
    let mut fixture = Fixture::new();
    let legacy_mount = fixture.state.project_root.join("LegacyAssets");
    let native_mount = std::mem::replace(&mut fixture.state.assets_root, legacy_mount);
    fixture.command("TerrainToggle");
    fixture.command("TerrainPrepare");
    assert!(fixture.state.tools.terrain.is_none());
    fixture.state.assets_root = native_mount;
    fixture.open_panel();

    fixture.command("SpriteImportPick_SpriteTexTypePickBtn_0");
    assert!(fixture.state.sprite_import.as_ref().is_some_and(|draft| draft.dirty()));
    fixture.reject("TerrainPrepare", "Apply or revert the image settings first");
    fixture.command("SpriteImportRevertBtn");

    fixture.state.is_playing = true;
    fixture.reject("TerrainPrepare", "Stop Play to create terrain");
    fixture.assert_unpublished();
}

#[test]
fn terrain_place_checks_the_transaction_log_and_camera_pivot_before_writing() {
    let mut fixture = Fixture::new();
    fixture.open_panel();
    fixture.prepare();
    let log = fixture.app.world.remove_resource::<TransactionLog>().unwrap();
    fixture.reject("TerrainPlace", "Open an editable scene and reset the Scene camera");
    fixture.assert_unpublished();

    fixture.app.world.insert_resource(log);
    fixture.prepare();
    fixture.state.cam_target.x = f32::NAN;
    fixture.reject("TerrainPlace", "Open an editable scene and reset the Scene camera");
    fixture.assert_unpublished();
}

#[test]
fn height_brush_history_rebuilds_mesh_and_collider_without_touching_image_or_scene_history() {
    let mut f = Fixture::new();
    let png = fs::read(&f.source).unwrap();
    let sidecar = AssetMeta::sidecar_path(&f.source);
    let meta = fs::read(&sidecar).unwrap();
    f.open_panel();
    f.edit();
    let original = f.heights().to_vec();
    let i = 3 * 9 + 2;
    f.command("TerrainPoint_2_3");
    f.command("SpriteImportPick_TerrainStrength_3");
    f.command("TerrainRaise");
    let raised = f.heights().to_vec();
    assert_eq!(raised[i], original[i] + 0.25);
    assert_eq!(raised.iter().zip(&original).filter(|(a, b)| a != b).count(), 1);
    f.command("TerrainLower");
    assert!(f.heights()[i] < raised[i]);
    f.command("TerrainUndo");
    f.command("TerrainSmooth");
    let smooth = f.heights().to_vec();
    assert!(smooth[i] > original[i] && smooth[i] < raised[i]);
    f.command("TerrainRedo");
    assert_eq!(f.heights(), smooth);
    f.command("TerrainUndo");
    assert_eq!(f.heights(), raised);
    f.command("TerrainUndo");
    assert_eq!(f.heights(), original);
    f.command("TerrainRedo");
    assert_eq!(f.heights(), raised);
    f.prepare();
    f.command("TerrainPoint_7_1");
    f.command("SpriteImportPick_TerrainRadius_2");
    assert!(f.state.tools.terrain.as_ref().unwrap().ready.is_some());
    f.command("TerrainRedo");
    assert_eq!(f.heights(), smooth);
    assert!(f.state.tools.terrain.as_ref().unwrap().ready.is_none());
    f.command("TerrainPlace");
    f.assert_unpublished();
    f.command("TerrainUndo");
    let ground = f.prepare().ground.clone();
    let ColliderGeometry3D::TriMesh { vertices, .. } = &ground else { panic!("expected TriMesh") };
    for (v, &h) in vertices.iter().zip(&raised) { assert_eq!(v[1], h * 6.0); }
    assert_eq!(f.app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!f.state.scene_dirty);
    f.command("TerrainPlace");
    let entity = f.state.selected.unwrap();
    assert_eq!(f.app.world.resource::<TransactionLog>().undo_len(), 1);
    assert_eq!(f.app.world.get::<ColliderGeometry3D>(entity), Some(&ground));
    let model = me_asset::cook_glb_static_model(&fs::read(&f.model).unwrap()).unwrap();
    assert_eq!(model.mesh.vertices[i].position, vertices[i]);
    let output = AssetMeta::read(&f.model, "", ImporterKind::Raw).unwrap();
    assert_ne!(output.guid, AssetMeta::parse_bytes(&meta).unwrap().guid);
    assert_eq!(fs::read(&f.source).unwrap(), png);
    assert_eq!(fs::read(sidecar).unwrap(), meta);
}

#[test]
fn height_draft_rejects_changed_input_and_grid_until_explicit_discard() {
    let mut f = Fixture::new();
    f.open_panel();
    f.edit();
    f.command("TerrainRaise");
    let heights = f.heights().to_vec();
    f.command("TerrainToggle");
    f.command("TerrainLower");
    f.command("TerrainToggle");
    f.command("SpriteImportPick_TerrainGrid_5");
    assert_eq!(f.state.tools.terrain.as_ref().unwrap().settings.cells, 8);
    assert_eq!(f.heights(), heights);
    let png = fs::read(&f.source).unwrap();
    write_heightmap(&f.source, 1);
    f.reject("TerrainPrepare", "Image or metadata changed");
    fs::write(&f.source, png).unwrap();
    f.prepare();
    let mut external = AssetMeta::for_path("assets/Hills.png", ImporterKind::TextureColor);
    external.guid = AssetGuid::from_hash(b"changed while editing");
    external.write(&f.source).unwrap();
    f.reject("TerrainPlace", "Image or metadata changed");
    f.reject("TerrainPrepare", "Image or metadata changed");
    assert_eq!(f.heights(), heights);
    f.assert_unpublished();
    f.command("TerrainDiscard");
    f.command("SpriteImportPick_TerrainGrid_5");
    let panel = f.state.tools.terrain.as_ref().unwrap();
    assert!(panel.draft.is_none() && panel.ready.is_none() && panel.settings.cells == 128);
}

#[test]
fn height_history_is_bounded_and_unchanged_strokes_keep_redo_and_prepared_mesh() {
    let mut f = Fixture::new();
    f.open_panel();
    f.edit();
    f.command("TerrainPoint_0_0");
    f.command("SpriteImportPick_TerrainStrength_5");
    for _ in 0..33 {
        f.command("TerrainRaise");
        f.command("TerrainLower");
    }
    for _ in 0..64 { f.command("TerrainUndo"); }
    f.command("TerrainUndo");
    assert_eq!(f.heights()[0], 0.0);
    f.prepare();
    f.command("TerrainLower");
    assert!(f.state.tools.terrain.as_ref().unwrap().ready.is_some());
    f.command("TerrainRedo");
    assert_eq!(f.heights()[0], 1.0);
    assert!(f.state.tools.terrain.as_ref().unwrap().ready.is_none());
    f.command("SpriteImportPick_TerrainHeight_0");
    f.command("TerrainLower");
    assert_eq!(f.heights()[0], 1.0);
    f.command("SpriteImportPick_TerrainHeight_4");
    f.state.inspector_locked = true;
    f.command("TerrainLower");
    assert_eq!(f.heights()[0], 1.0);
    f.state.selected_asset = None;
    assert!(poll(&mut f.state));
    assert!(f.state.tools.terrain.is_none());
    f.assert_unpublished();
}

#[test]
fn height_preview_hit_tests_overview_and_one_vertex_detail_on_narrow_and_wide_inspectors() {
    use me_ui::{UiStyle, UiTree, WidgetKind};
    let mut f = Fixture::new();
    f.open_panel();
    f.command("SpriteImportPick_TerrainGrid_5");
    f.edit();
    for width in [208.0, 352.0] {
        for target in ["TerrainPoint_128_128", "TerrainPoint_127_123"] {
            let mut tree = UiTree::new();
            let body = tree.spawn("Test", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
            tree.set_root(body);
            super::build(&mut tree, &f.state, body, &f.source);
            tree.compute_layout(width, 1600.0);
            let (id, point) = tree.iter().find(|(_, node)| node.name == target).expect("missing terrain vertex");
            let r = point.computed_rect;
            assert!(r.width >= 12.0 && r.height >= 12.0 && r.x >= 0.0 && r.x + r.width <= width);
            assert_eq!(tree.hit_test(r.x + r.width / 2.0, r.y + r.height / 2.0), Some(id));
            f.command(&point.name);
            f.command("TerrainZoom");
        }
        f.command("SpriteImportPick_TerrainRadius_0");
        let i = 123 * 129 + 127;
        let before = f.heights()[i];
        f.command("TerrainRaise");
        assert!(f.heights()[i] > before);
        f.command("TerrainUndo");
        assert_eq!(f.heights()[i], before);
    }
    f.assert_unpublished();
}
