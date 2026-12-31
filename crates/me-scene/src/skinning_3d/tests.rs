use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_scene_document, capture_scene_subtree, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin, save_scene_ron};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{LocalTransform, ParentEntity, SceneActive};
use std::sync::atomic::{AtomicU32, Ordering};

mod animator_layers;
mod authored_rig;

#[cfg(all(feature = "gltf-import", not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod static_model_batch;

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
fn skinning_3d_assembly_samples_an_attached_root_motion_component_without_moving_the_owner() {
    let fixture = Fixture::new();
    let model = fixture.model("Motion", 1.0);
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    let entity = app.world.spawn((LocalTransform::IDENTITY, binding(&model, 0.5), RootMotion3D::new(0))).id();
    assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
    assert_eq!(pose(&app.world, entity), 0.0);
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation_vec(), Vec3::ZERO);
    app.tick_fixed_once();
    let expected = Vec3::X / 60.0;
    assert!(app.world.get::<LocalTransform>(entity).unwrap().translation_vec().abs_diff_eq(expected, 1e-6));
    assert_eq!(pose(&app.world, entity), 0.0);
    assert!(!sync_skinning_3d(&mut app.world, &fixture.0, None));
}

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
fn skinned_lod_scene_roundtrip_preserves_member_models_materials_and_playback() {
    use me_render::{LodGroup, LodMemberRef};

    let fixture = Fixture::new();
    let models = [fixture.model("Near", 1.0), fixture.model("Far", 1.0)];
    let colors = [[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]];
    let times = [0.25, 0.5];
    let mut authored = World::new();
    let owner = authored.spawn(LocalTransform::IDENTITY).id();
    let mut group = LodGroup::default();
    let members = [0, 1].map(|index| {
        let mesh = MeshRenderer { base_color: colors[index], ..Default::default() };
        let member = authored.spawn((LocalTransform::IDENTITY, ParentEntity(owner), mesh, binding(&models[index], times[index]))).id();
        group.levels[index].members.push(crate::lod_member_binding(&authored, owner, member).unwrap());
        member
    });
    TransactionLog::default().apply(&mut authored, TransactionBatch::set_lod_group(owner, group)).unwrap();
    let scene = capture_scene_document(&mut authored, "Skinned LOD");
    let owner_id = crate::scene_record_id(&authored, owner).unwrap();
    let member_ids = members.map(|member| crate::scene_record_id(&authored, member).unwrap());
    let text = ron::to_string(&scene).unwrap();
    let bytes = crate::format::encode_scene_bin(&scene).unwrap();
    for loaded in [crate::format::decode_scene_ron(&text).unwrap(), crate::format::decode_scene_bin(&bytes).unwrap()] {
        let mut app = App::new();
        app.add_plugin(me_anim::AnimPlugin);
        let restored = restore_scene_snapshot(&mut app.world, &loaded);
        let owner = restored[&owner_id];
        let members = member_ids.map(|id| restored[&id]);
        assert!(sync_skinning_3d(&mut app.world, &fixture.0, None));
        for (index, member) in members.into_iter().enumerate() {
            let group = app.world.get::<LodGroup>(owner).unwrap();
            assert_eq!(group.levels[index].members, [LodMemberRef::Resolved { entity: member, stable_id: member_ids[index] }]);
            assert_eq!(app.world.get::<ParentEntity>(member).unwrap().0, owner);
            assert_eq!(app.world.get::<SkinnedMesh3D>(member).unwrap().model_guid, models[index].guid);
            assert_eq!(app.world.get::<MeshRenderer>(member).unwrap().base_color, colors[index]);
            assert_eq!(pose(&app.world, member), times[index]);
        }
        app.tick_fixed_once();
        assert!(!sync_skinning_3d(&mut app.world, &fixture.0, None));
        for (index, member) in members.into_iter().enumerate() {
            assert!((pose(&app.world, member) - times[index] - 1.0 / 60.0).abs() < 1e-6);
        }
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
fn skinning_3d_reports_unresolved_children_and_only_uses_motion_as_fallback() {
    use me_anim::{AnimatorParam, AnimatorParamValue, BlendTree3D, controller::{BlendTree1D, BlendTreeChild1D}};
    let fixture = Fixture::new();
    let model = fixture.model("Motion", 1.0);
    let mut world = World::new();
    let mut graph = AnimatorController::idle();
    graph.parameters.push(AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.0) });
    graph.states[0].duration = 2.0;
    graph.states[0].motion = "Unused".into();
    graph.states[0].blend_tree_3d = Some(Box::new(BlendTree3D::Linear(BlendTree1D { parameter: "Speed".into(), children: vec![
        BlendTreeChild1D { threshold: 0.0, clip: "Move".into() }, BlendTreeChild1D { threshold: 1.0, clip: "Move".into() },
    ] })));
    let entity = world.spawn((LocalTransform::IDENTITY, binding(&model, 0.5), graph.clone())).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(skinning_issues(&world, entity).iter().all(|issue| issue.code != "ClipMissing"));
    assert_eq!(pose(&world, entity), 0.25);
    let state = &mut graph.states[0];
    state.motion = "Move".into();
    let Some(BlendTree3D::Linear(tree)) = state.blend_tree_3d.as_deref_mut() else { unreachable!() };
    tree.children[1].clip = "Absent".into();
    let op = SceneOp::SetAnimatorController { entity_bits: entity.to_bits(), controller: Some(Box::new((&graph).into())) };
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Change child".into(), ops: vec![op] }).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert_eq!(pose(&world, entity), 0.5);
    assert!(skinning_issues(&world, entity).iter().any(|issue| issue.code == "ClipMissing" && issue.detail.contains("Absent")));
    log.undo(&mut world).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert_eq!(pose(&world, entity), 0.25);
    assert!(skinning_issues(&world, entity).iter().all(|issue| issue.code != "ClipMissing"));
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

impl Fixture {
    fn static_model(&self, name: &str) -> ModelSource {
        let source = self.model(name, 1.0);
        let json = std::fs::read_to_string(&source.path).unwrap()
            .replace(r#","skin":0"#, "")
            .replace(r#""skins":[{"joints":[1]}],"#, "")
            .replace(r#"{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}"#,
                     r#"{"attributes":{"POSITION":0}},{"attributes":{"POSITION":0}}"#);
        std::fs::write(&source.path, json).unwrap();
        source
    }
}

#[test]
fn static_mesh_cold_start_uses_guid_and_whole_model_not_slot_order() {
    let fixture = Fixture::new();
    let a = fixture.static_model("A");
    let b = fixture.static_model("B");
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let ops = [&a, &b].into_iter().map(|source| SceneOp::SpawnStaticGltfModel {
        name: source.relative.clone(), mesh: MeshRenderer::default(), binding: source.into(),
        parent: None, triangle_count: 2, translation: [0.0; 3],
    }).collect();
    log.apply(&mut world, TransactionBatch { label: "Import".into(), ops }).unwrap();
    log.undo(&mut world).unwrap();
    assert_eq!(world.query::<&StaticMesh3D>().iter(&world).count(), 0);
    log.redo(&mut world).unwrap();
    let mut originals: Vec<_> = world.query::<(Entity, &StaticMesh3D)>().iter(&world)
        .map(|(entity, binding)| (entity, binding.model_path.clone())).collect();
    originals.sort_by_key(|(_, path)| path.clone());
    for (index, (entity, _)) in originals.iter().enumerate() {
        let mut mesh = world.get_mut::<MeshRenderer>(*entity).unwrap();
        mesh.mesh_id = 6 + index as u32;
        mesh.albedo_tex = if index == 0 { me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO } else { 4 };
        mesh.roughness = 0.26;
    }
    let subtree = capture_scene_subtree(&mut world, originals[0].0).unwrap();
    let (_, copies) = log.apply(&mut world, TransactionBatch { label: "Copy".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [1.0; 3] },
    ] }).unwrap();
    assert_eq!(world.get::<StaticMesh3D>(copies[0]), Some(&StaticMesh3D::from(&a)));
    let scene = capture_scene_document(&mut world, "Static");
    assert_eq!(scene.entities.len(), 3);
    assert!(scene.entities.iter().all(|record| record.mesh.as_ref().unwrap().mesh_id == UNRESOLVED_MESH));
    let ron = fixture.0.join("Static.mscene.ron");
    let bin = fixture.0.join("Static.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let moved = fixture.0.join("assets/Moved.gltf");
    std::fs::rename(&a.path, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&a.path), AssetMeta::sidecar_path(&moved)).unwrap();
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        let mut world = World::new();
        restore_scene_snapshot(&mut world, &loaded);
        // Simulate the Player's residency cache with opposite slot order, no GPU required.
        for (source, id) in [(&b, 6), (&ModelSource::from_file(&fixture.0, &moved).unwrap(), 7)] {
            let cooked = load_gltf_import(&mut world, &fixture.0, source, 0).unwrap();
            assert!(cooked.skin.is_none());
            assert_eq!(cooked.mesh.indices.len(), 6);
            stage_gltf_import(&mut world, &fixture.0, source, 0, cooked);
            world.resource_mut::<Assets>().models.get_mut(&mesh_key(source, 0)).unwrap().gpu = Some((id, false));
        }
        preflight_skinning_3d(&mut world, &fixture.0, None).unwrap();
        assert_eq!(world.resource::<Assets>().models.len(), 2);
        for (binding, mesh) in world.query::<(&StaticMesh3D, &MeshRenderer)>().iter(&world) {
            if binding.model_guid == a.guid {
                assert_eq!(binding.model_path, "assets/Moved.gltf");
                assert_eq!(mesh.albedo_tex, me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO);
                assert_eq!(mesh.roughness, 0.26);
                assert_eq!(mesh.mesh_id, 7);
            } else {
                assert_eq!(binding.model_guid, b.guid);
                assert_eq!(mesh.albedo_tex, 4);
                assert_eq!(mesh.roughness, 0.26);
                assert_eq!(mesh.mesh_id, 6);
            }
        }
        assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
    }
}

#[test]
fn static_mesh_missing_changed_type_and_legacy_import_do_not_draw_an_unrelated_slot() {
    let fixture = Fixture::new();
    let skin = fixture.model("Skin", 1.0);
    let mut world = World::new();
    let mesh = MeshRenderer { mesh_id: 11, ..Default::default() };
    let missing = world.spawn((LocalTransform::IDENTITY, mesh, StaticMesh3D { model_guid: None, model_path: "assets/lost.gltf".into() })).id();
    let changed = world.spawn((LocalTransform::IDENTITY, mesh, StaticMesh3D::from(&skin))).id();
    sync_skinning_3d(&mut world, &fixture.0, None);
    assert_eq!(skinning_issues(&world, missing)[0].code, "StaticMeshMissing");
    assert_eq!(skinning_issues(&world, changed)[0].code, "StaticMeshRequiresSkin");
    for entity in [missing, changed] {
        assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, UNRESOLVED_MESH);
        assert!(world.get::<Skeleton>(entity).is_none());
    }
    let legacy = crate::format::decode_scene_ron(&format!(r#"(schema_version:{},name:"Legacy",entities:[(
        stable_id:1,name:"A",tag:"ImportedGLB",translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
        mesh:Some((mesh_id:11,base_color:(1.,1.,1.,1.),metallic:0.,roughness:0.5,emissive:(0.,0.,0.),shading_model:0))
    )])"#, crate::format::SCENE_SCHEMA_VERSION)).unwrap();
    let entities = restore_scene_snapshot(&mut world, &legacy);
    assert_eq!(world.get::<MeshRenderer>(entities[&1]).unwrap().mesh_id, UNRESOLVED_MESH);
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
        field_key: "animator_controller.states".into(),
        value: Some(crate::prefab_diff::PrefabFieldValue::new(&controller.states).unwrap()),
    };
    log.apply(&mut world, TransactionBatch { label: "Override Animator".into(), ops: vec![override_op] }).unwrap();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(has_clip_missing(&world));

    let revert_op = SceneOp::RevertPrefabComponent { entity_bits: entity.to_bits(), component_key: "animator_controller".into() };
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

#[test]
fn static_sync_retains_rows_after_a_pending_upload_of_the_same_model() {
    use bevy_ecs::entity_disabling::Disabled;
    let fixture = Fixture::new();
    let shared = fixture.static_model("Shared");
    let other = fixture.static_model("Other");
    let shared_key = mesh_key(&shared, 0);
    let other_key = mesh_key(&other, 0);
    let mut world = World::new();
    for (source, id) in [(&shared, 7), (&other, 8)] {
        let cooked = load_gltf_import(&mut world, &fixture.0, source, 0).unwrap();
        stage_gltf_import(&mut world, &fixture.0, source, 0, cooked);
        world.resource_mut::<Assets>().models.get_mut(&mesh_key(source, 0)).unwrap().gpu = Some((id, false));
    }
    for source in [&shared, &shared, &other] {
        world.spawn((LocalTransform::IDENTITY, StaticMesh3D::from(source), MeshRenderer::default()));
    }
    let disabled = world.spawn((LocalTransform::IDENTITY, StaticMesh3D::from(&shared), MeshRenderer::default(), Disabled)).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(world.get::<Assembly>(disabled).is_none());
    let shared_rows: Vec<_> = world.query::<(Entity, &StaticMesh3D)>().iter(&world)
        .filter_map(|(entity, binding)| (binding.model_guid == shared.guid).then_some(entity)).collect();
    let [first, second] = shared_rows[..] else { panic!("expected two enabled ECS rows") };
    world.get_mut::<MeshRenderer>(first).unwrap().albedo_tex = me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;
    world.get_mut::<MeshRenderer>(second).unwrap().enabled = false;

    world.resource_scope(|world, mut assets: Mut<Assets>| {
        assets.advance_static_pass();
        let slot = |key: &SkinMeshKey| {
            assert_eq!(key, &other_key, "the pending upload must defer the shared model rows");
            Some(8)
        };
        assert_eq!(assets.collect_sync_entities(world, Some(slot)), (vec![first, second], false));

        // The repair phase can check the resident slot after processing the earlier row.
        let assembly = world.get::<Assembly>(second).unwrap();
        let mesh = world.get::<MeshRenderer>(second).unwrap();
        assert!(assets.static_mesh_is_current(assembly, mesh, |key| {
            assert_eq!(key, &shared_key);
            Some(7)
        }));

        world.get_mut::<MeshRenderer>(first).unwrap().albedo_tex = 0;
        assets.advance_static_pass();
        let slot = |key: &SkinMeshKey| Some(if key == &shared_key { 7 } else { 8 });
        assert_eq!(assets.collect_sync_entities(world, Some(slot)), (Vec::new(), false));

        *world.get_mut::<StaticMesh3D>(first).unwrap() = StaticMesh3D::from(&other);
        assets.advance_static_pass();
        let (pending, needs_ids) = assets.collect_sync_entities(world, Some(slot));
        assert!(!needs_ids);
        assert_eq!(pending.first(), Some(&first));
        assert!(pending.contains(&second));
    });
}

#[test]
fn static_mesh_residency_checks_slots_again_and_preserves_source_albedo_binding() {
    let fixture = Fixture::new();
    let source = fixture.static_model("Resident");
    let key = mesh_key(&source, 0);
    let mut world = World::new();
    let cooked = load_gltf_import(&mut world, &fixture.0, &source, 0).unwrap();
    stage_gltf_import(&mut world, &fixture.0, &source, 0, cooked);
    world.resource_mut::<Assets>().models.get_mut(&key).unwrap().gpu = Some((7, false));
    let entity = world.spawn((MeshRenderer::default(), StaticMesh3D::from(&source))).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    world.resource_scope(|world, mut assets: Mut<Assets>| {
        let assembly = world.get::<Assembly>(entity).unwrap();
        let mesh = *world.get::<MeshRenderer>(entity).unwrap();
        let available = |key_to_check: &SkinMeshKey| { assert_eq!(key_to_check, &key); Some(7) };
        assert_eq!(mesh.mesh_id, 7);
        assert!(assets.static_mesh_is_current(assembly, &mesh, available));
        assert!(assets.static_mesh_is_current(assembly, &mesh, |_| panic!("same-pass model slot must be reused")));
        let marked = MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..mesh };
        assert!(!assets.static_mesh_is_current(assembly, &marked, |_| panic!("model albedo requires binding")));
        let edited = MeshRenderer { mesh_id: 8, ..mesh };
        assert!(!assets.static_mesh_is_current(assembly, &edited, |_| panic!("changed mesh requires repair")));

        assets.advance_static_pass();
        assert!(!assets.static_mesh_is_current(assembly, &mesh, |_| None));
        assert!(!assets.static_mesh_is_current(assembly, &mesh, |_| Some(8)));
        assert!(assets.static_mesh_is_current(assembly, &mesh, available));

        assets.static_pass = u64::MAX;
        let model = assets.models.get_mut(&key).unwrap();
        model.checked_static_pass = 1;
        model.deferred_static_pass = 1;
        assets.advance_static_pass();
        assert_eq!(assets.static_pass, 1);
        assert_eq!(assets.models[&key].deferred_static_pass, 0);
        assert!(!assets.static_mesh_is_current(assembly, &mesh, |_| None));

        assets.models.get_mut(&key).unwrap().gpu = Some((7, true));
        assert!(!assets.static_mesh_is_current(assembly, &mesh, available));
        assets.models.remove(&key);
        assert!(!assets.static_mesh_is_current(assembly, &mesh, available));
    });
}

#[test]
fn static_mesh_sync_rechecks_binding_and_reports_issues_after_removal() {
    let fixture = Fixture::new();
    let source = fixture.static_model("Replacement");
    let mut world = World::new();
    let missing = StaticMesh3D { model_guid: None, model_path: "assets/lost.gltf".into() };
    let entity = world.spawn((MeshRenderer::default(), missing.clone())).id();
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert_eq!(take_skinning_issues(&mut world)[0].code, "StaticMeshMissing");
    assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(take_skinning_issues(&mut world).is_empty());

    world.entity_mut(entity).remove::<MeshRenderer>();
    assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
    world.entity_mut(entity).insert(MeshRenderer::default());
    assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
    assert_eq!(take_skinning_issues(&mut world)[0].code, "StaticMeshMissing");

    world.entity_mut(entity).insert(StaticMesh3D::from(&source));
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert!(skinning_issues(&world, entity).is_empty());
    assert!(take_skinning_issues(&mut world).is_empty());

    world.despawn(entity);
    let new_incarnation = world.spawn((MeshRenderer::default(), missing)).id();
    assert_ne!(entity, new_incarnation);
    assert!(sync_skinning_3d(&mut world, &fixture.0, None));
    assert_eq!(take_skinning_issues(&mut world)[0].code, "StaticMeshMissing");
}

#[test]
fn mounted_skinning_avoids_per_frame_sync_for_static_packages() {
    let mut world = World::new();
    install_mounted_skinning_3d(&mut world, Arc::new(Vfs::new()), &["meshes/tree.mcook".into()]).unwrap();
    assert!(!world.contains_resource::<Assets>());
    assert!(!preflight_mounted_skinning_3d(&mut world, None).unwrap());
    assert!(!sync_mounted_skinning_3d(&mut world, None));
}

#[test]
fn mounted_skinning_keeps_static_slots_and_runs_controller_transitions() {
    use me_anim::{AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition, ConditionOp, ParamCondition};
    use me_platform::MemoryMount;

    let fixture = Fixture::new();
    let model = fixture.model("Arm", 1.0);
    let source = std::fs::read_to_string(&model.path).unwrap();
    let mut document: serde_json::Value = serde_json::from_str(&source).unwrap();
    document["buffers"][0].as_object_mut().unwrap().remove("uri");
    let mut alternate = document["animations"][0].clone();
    alternate["name"] = serde_json::json!("Alternate");
    document["animations"].as_array_mut().unwrap().push(alternate);
    let mut json = serde_json::to_vec(&document).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let bin = std::fs::read(model.path.with_extension("bin")).unwrap();
    let mut bytes = b"glTF".to_vec();
    for value in [2, (28 + json.len() + bin.len()) as u32, json.len() as u32] { bytes.extend(value.to_le_bytes()); }
    bytes.extend(b"JSON");
    bytes.extend(json);
    bytes.extend((bin.len() as u32).to_le_bytes());
    bytes.extend([b'B', b'I', b'N', 0]);
    bytes.extend(bin);
    let mount = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let path = "assets/Renamed.glb";
    mount.insert(path, bytes).unwrap();
    mount.insert(&format!("{path}.meta"), std::fs::read(AssetMeta::sidecar_path(&model.path)).unwrap()).unwrap();

    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    let mut controller = AnimatorController::idle();
    controller.states[0].motion = "Move".into();
    let state = AnimatorStateNode { motion: "Alternate".into(), ..AnimatorStateNode::empty("Run".into(), [0.0; 2]) };
    controller.states.push(state);
    controller.parameters.push(AnimatorParam { name: "Motion".into(), value: AnimatorParamValue::Int(0) });
    controller.transitions.push(AnimatorTransition {
        from_state: "Any State".into(), to_state: "Run".into(), duration: 0.0, blend_2d: Default::default(),
        has_exit_time: false, exit_time: 0.0, condition: Some(ParamCondition { param: "Motion".into(), op: ConditionOp::Equals, threshold: 1.0 }),
    });
    let binding = SkinnedMesh3D { model_path: String::new(), ..binding(&model, 0.25) };
    let owner = app.world.spawn((LocalTransform::IDENTITY, binding.clone(), controller)).id();
    let second = app.world.spawn((LocalTransform::IDENTITY, binding)).id();
    let static_entity = app.world.spawn((MeshRenderer { mesh_id: 73, ..Default::default() },
        StaticMesh3D { model_guid: None, model_path: "assets/static.glb".into() })).id();
    install_mounted_skinning_3d(&mut app.world, Arc::new(vfs), &[path.into()]).unwrap();
    assert!(preflight_mounted_skinning_3d(&mut app.world, None).unwrap());
    assert_eq!(app.world.resource::<Assets>().models.len(), 1);
    assert_eq!(app.world.get::<SkinnedMesh3D>(owner).unwrap().model_path, path);
    assert_eq!(app.world.get::<MeshRenderer>(static_entity).unwrap().mesh_id, 73);
    assert!(app.world.get::<Assembly>(static_entity).is_none());
    assert_eq!(pose(&app.world, owner), 0.25);
    assert_eq!(pose(&app.world, second), 0.25);
    crate::animation_2d::AnimationRuntime2D::apply_animator_parameter(&mut app.world, owner, "Motion".into(), AnimatorParamValue::Int(1));
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().current_state, "Run");
    assert!(pose(&app.world, second) > 0.25);
    assert!(!sync_mounted_skinning_3d(&mut app.world, None));
}
