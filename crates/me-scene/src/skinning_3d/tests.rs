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
fn restored_controller_selects_motion_and_takes_conditional_transition() {
    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let mut world = World::new();
    let mut controller = AnimatorController::default();
    controller.states[0].motion = "Move".into();
    controller.states[1].motion = "Move".into();
    controller.current_state = "Jump".into();
    controller.normalized_time = 0.75;
    controller.set_float("Speed", 0.9);
    let binding = SkinnedMesh3D { clip_name: "Unused".into(), ..binding(&model, 0.25) };
    world.spawn((LocalTransform::IDENTITY, binding, controller));
    let scene = capture_scene_document(&mut world, "Controller");
    let text = ron::to_string(&scene).unwrap();
    assert!(!text.contains("current_state") && !text.contains("normalized_time") && !text.contains("active_transition"));
    let bytes = crate::format::encode_scene_bin(&scene).unwrap();
    for loaded in [crate::format::decode_scene_ron(&text).unwrap(), crate::format::decode_scene_bin(&bytes).unwrap()] {
        assert_eq!(loaded, scene);
        let mut app = App::new();
        app.add_plugin(me_anim::AnimPlugin);
        let entity = restore_scene_snapshot(&mut app.world, &loaded)[&scene.entities[0].stable_id];
        let graph = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(graph.current_state, "Idle");
        assert_eq!(graph.normalized_time, 0.0);
        assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
        assert_eq!(pose(&app.world, entity), 0.25);
        app.tick_fixed_once();
        let graph = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(graph.current_state, "Walk");
        assert_eq!(graph.active_transition, Some((0, 0.0)));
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
