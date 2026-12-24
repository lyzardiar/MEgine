use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_scene_document, capture_scene_subtree, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin, save_scene_ron};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{LocalTransform, ParentEntity, SceneActive};
use std::sync::atomic::{AtomicU32, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts")
            .join(format!("skinning-3d-scene-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn model(&self, name: &str, weight: f32) -> ModelSource {
        let relative = format!("assets/{name}.gltf");
        let path = self.0.join(&relative);
        let mut bytes = Vec::new();
        for entry in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bytes.extend(entry.to_le_bytes()); }
        bytes.extend([0; 24]);
        for _ in 0..3 {
            for entry in [weight, 0.0, 0.0, 0.0] { bytes.extend(entry.to_le_bytes()); }
        }
        for entry in [0.0_f32, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0] { bytes.extend(entry.to_le_bytes()); }
        std::fs::write(path.with_extension("bin"), bytes).unwrap();
        let json = r#"{
          "asset":{"version":"2.0"},
          "buffers":[{"uri":"BUFFER","byteLength":140}],
          "bufferViews":[
            {"buffer":0,"byteOffset":0,"byteLength":36},
            {"buffer":0,"byteOffset":36,"byteLength":24},
            {"buffer":0,"byteOffset":60,"byteLength":48},
            {"buffer":0,"byteOffset":108,"byteLength":8},
            {"buffer":0,"byteOffset":116,"byteLength":24}
          ],
          "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5123,"count":3,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
            {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"}
          ],
          "meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]}],
          "nodes":[{"mesh":0,"skin":0},{"name":"Root"}],
          "skins":[{"joints":[1]}],
          "scenes":[{"nodes":[0,1]}],"scene":0,
          "animations":[{"name":"Move","samplers":[{"input":3,"output":4,"interpolation":"LINEAR"}],
            "channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}]
        }"#;
        std::fs::write(&path, json.replace("BUFFER", &format!("{name}.bin"))).unwrap();
        AssetMeta::for_path(&relative, ImporterKind::GltfMesh).write(&path).unwrap();
        ModelSource::from_file(&self.0, &path).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.0).unwrap(); }
}

fn binding(model: &ModelSource, time: f32) -> SkinnedMesh3D {
    SkinnedMesh3D { model_guid: model.guid, model_path: model.relative.clone(), clip_name: "Move".into(),
        initial_time: time, ..Default::default() }
}

fn pose(world: &World, entity: Entity) -> f32 { world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0] }

#[test]
fn skinning_3d_roundtrip_guid_relocation_and_independent_instances() {
    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let mut authored = World::new();
    let a = authored.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 73, ..Default::default() }, binding(&model, 0.1))).id();
    let b = authored.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 73, ..Default::default() }, binding(&model, 0.5))).id();
    let scene = capture_scene_document(&mut authored, "Two instances");
    let ids = [crate::scene_record_id(&authored, a).unwrap(), crate::scene_record_id(&authored, b).unwrap()];
    let ron = fixture.0.join("Scene.mscene.ron");
    let bin = fixture.0.join("Scene.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    assert!(scene.entities.iter().all(|record| record.mesh.as_ref().unwrap().mesh_id == UNRESOLVED_MESH));

    let moved = fixture.0.join("assets/Renamed.gltf");
    std::fs::rename(&model.path, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&model.path), AssetMeta::sidecar_path(&moved)).unwrap();
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        let mut app = App::new();
        app.add_plugin(me_anim::AnimPlugin);
        let restored = restore_scene_snapshot(&mut app.world, &loaded);
        let [a, b] = ids.map(|id| restored[&id]);
        app.world.get_mut::<SkinnedMesh3D>(b).unwrap().playing = false;
        assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
        assert_eq!(app.world.resource::<Assets>().models.len(), 1);
        let source = app.world.get::<SkinnedMesh3D>(a).unwrap();
        assert_eq!(source.model_guid, model.guid);
        assert_eq!(source.model_path, "assets/Renamed.gltf");
        assert!((pose(&app.world, a) - 0.1).abs() < 1e-5);
        assert_eq!(pose(&app.world, b), 0.5);
        app.tick_fixed_once();
        assert!(pose(&app.world, a) > 0.1);
        assert_eq!(pose(&app.world, b), 0.5);
        assert!(!sync_skinning_3d(&mut app.world, &fixture.0, None));
    }
}

#[test]
fn skinning_3d_preflight_and_editor_diagnostics_follow_fault_policy() {
    let fixture = Fixture::new();
    let good = fixture.model("Good", 1.0);
    let bad = fixture.model("Bad", 1.6);
    let mut world = World::new();
    let inactive = world.spawn((LocalTransform::IDENTITY, SceneActive(false))).id();
    let bad_entity = world.spawn((LocalTransform::IDENTITY, ParentEntity(inactive), binding(&bad, 0.5))).id();
    let missing_binding = SkinnedMesh3D { model_path: "assets/Missing.gltf".into(), enabled: false, ..Default::default() };
    let missing = world.spawn((LocalTransform::IDENTITY, missing_binding.clone())).id();
    let no_clip = world.spawn((LocalTransform::IDENTITY, SkinnedMesh3D { clip_name: "Deleted".into(), ..binding(&good, 0.5) })).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    let issues = take_skinning_issues(&mut world);
    assert_eq!(issues.len(), 3);
    assert_eq!(skinning_issues(&world, bad_entity)[0].code, "UnnormalizedWeights");
    assert!(world.resource::<Assets>().models.values().any(|model| model.cooked.as_ref().is_ok_and(|model| !model.mesh.indices.is_empty() && model.skin.as_ref().is_some_and(Result::is_err))));
    assert_eq!(*world.get::<SkinnedMesh3D>(missing).unwrap(), missing_binding);
    assert_eq!(world.get::<MeshRenderer>(missing).unwrap().mesh_id, UNRESOLVED_MESH);
    assert_eq!(skinning_issues(&world, no_clip)[0].code, "ClipMissing");
    assert_eq!(pose(&world, no_clip), 0.0);
    assert!(world.get::<SkinBindPose3D>(no_clip).is_some());
    assert!(preflight_skinning_3d(&mut world, &fixture.0, None).is_ok());
    assert!(take_skinning_issues(&mut world).is_empty());
    world.get_mut::<SceneActive>(inactive).unwrap().0 = true;
    assert_eq!(preflight_skinning_3d(&mut world, &fixture.0, None).unwrap_err().code, "UnnormalizedWeights");
    world.get_mut::<SceneActive>(inactive).unwrap().0 = false;
    world.get_mut::<SkinnedMesh3D>(missing).unwrap().enabled = true;
    assert_eq!(preflight_skinning_3d(&mut world, &fixture.0, None).unwrap_err().code, "ModelMissing");
}

#[test]
fn skinning_3d_replacing_an_existing_controller_resamples_on_undo_redo() {
    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let mut controller = AnimatorController::default_locomotion();
    controller.states[0].motion = "Move".into();
    let entity = world.spawn((LocalTransform::IDENTITY, binding(&model, 0.25), controller.clone())).id();
    let missing_clip = |world: &mut World| {
        assert!(sync_skinning_3d(world, &fixture.0, None));
        skinning_issues(world, entity).iter().any(|issue| issue.code == "ClipMissing")
    };
    assert!(!missing_clip(&mut world));
    controller.states[0].motion = "Other".into();
    let component = crate::CanvasComponentEdit::Animator(Some(Box::new(controller)));
    let op = SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) };
    log.apply(&mut world, TransactionBatch { label: "Replace Controller".into(), ops: vec![op] }).unwrap();
    assert!(missing_clip(&mut world));
    log.undo(&mut world).unwrap();
    assert!(!missing_clip(&mut world));
    log.redo(&mut world).unwrap();
    assert!(missing_clip(&mut world));
    assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
}

#[test]
fn skinning_3d_copy_rebind_undo_and_redo_resample() {
    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let another = fixture.model("OtherArm", 1.0);
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = world.spawn((LocalTransform::IDENTITY, binding(&model, 0.25))).id();
    sync_skinning_3d(&mut world, &fixture.0, None);
    let subtree = capture_scene_subtree(&mut world, entity).unwrap();
    let (_, spawned) = log.apply(&mut world, TransactionBatch { label: "Copy".into(), ops: vec![SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [1.2, 0.0, 0.0],
    }] }).unwrap();
    sync_skinning_3d(&mut world, &fixture.0, None);
    let copy = spawned[0];
    assert_eq!(pose(&world, copy), 0.25);
    assert_eq!(world.resource::<Assets>().models.len(), 1);

    let next = binding(&another, 0.75);
    let update = SceneOp::SetSkinnedMesh3D { entity_bits: copy.to_bits(), binding: Box::new((&next).into()) };
    log.apply(&mut world, TransactionBatch { label: "Rebind".into(), ops: vec![update] }).unwrap();
    sync_skinning_3d(&mut world, &fixture.0, None);
    assert_eq!(pose(&world, entity), 0.25);
    assert_eq!(pose(&world, copy), 0.75);
    assert_eq!(world.get::<SkinnedMesh3D>(copy).unwrap().model_guid, another.guid);
    log.undo(&mut world).unwrap();
    sync_skinning_3d(&mut world, &fixture.0, None);
    assert_eq!(pose(&world, copy), 0.25);
    assert_eq!(world.get::<SkinnedMesh3D>(copy).unwrap().model_guid, model.guid);
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(copy).is_err());
    log.redo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    sync_skinning_3d(&mut world, &fixture.0, None);
    assert_eq!(world.query::<&SkinnedMesh3D>().iter(&world).filter(|binding| binding.model_guid == another.guid).count(), 1);
}

#[test]
fn skinning_3d_prefab_animator_override_revert_undo_redo_resamples() {
    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let mut controller = AnimatorController::default_locomotion();
    controller.states[0].motion = "Move".into();

    let mut author = World::new();
    author.spawn((LocalTransform::IDENTITY, binding(&model, 0.25), controller.clone()));
    let scene = capture_scene_document(&mut author, "SkinnedPrefab");
    let prefab = crate::PrefabAsset {
        schema_version: crate::format::SCENE_SCHEMA_VERSION,
        name: "SkinnedPrefab".into(),
        entities: scene.entities,
    };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Skinned.prefab.ron".into() };
    let mut world = World::new();
    let entity = crate::instantiate_linked_prefab(&mut world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();

    let has_clip_missing = |world: &World| {
        skinning_issues(world, entity).iter().any(|issue| issue.code == "ClipMissing")
    };

    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(!has_clip_missing(&world));
    assert_eq!(pose(&world, entity), 0.25);

    controller.states[0].motion = "MissingClip".into();
    let override_op = SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: "animator.states".into(),
        value: Some(crate::prefab_diff::PrefabFieldValue::new(&controller.states).unwrap()),
    };
    log.apply(&mut world, TransactionBatch { label: "Override Animator".into(), ops: vec![override_op] }).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(has_clip_missing(&world));

    let revert_op = SceneOp::RevertPrefabComponent { entity_bits: entity.to_bits(), component_key: "animator".into() };
    log.apply(&mut world, TransactionBatch { label: "Revert Animator".into(), ops: vec![revert_op] }).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(!has_clip_missing(&world));
    assert_eq!(pose(&world, entity), 0.25);

    log.undo(&mut world).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(has_clip_missing(&world));

    log.redo(&mut world).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(!has_clip_missing(&world));
    assert_eq!(pose(&world, entity), 0.25);
}
