use super::*;
use crate::{Physics3DPreset, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, reciprocate_collision_mask_3d, scene_record_id};
use me_asset::AssetMeta;
use me_physics::{BodyKind, ColliderShape3D};
use me_render::Light2D;

const HIGH_BIT: u32 = 1 << 31;
const ACTOR_ID: u64 = 3101;
const CHILD_ID: u64 = 3102;

fn root() -> &'static Path { Path::new(env!("CARGO_MANIFEST_DIR")) }

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(case: &str) -> Self {
        let dir = root().join("../../tmp/docs-artifacts/task-29660ab1").join(format!("{case}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "3D physics authoring".into(), ops } }

fn spawn(world: &mut World, id: u64) -> Entity {
    world.spawn((LocalTransform::IDENTITY, SceneRecordId(id))).id()
}

fn set_body(entity: Entity, body: Option<RigidBody3D>) -> SceneOp {
    SceneOp::SetRigidBody3D { entity_bits: entity.to_bits(), body }
}

fn set_collider(entity: Entity, collider: Option<Collider3D>) -> SceneOp {
    SceneOp::SetCollider3D { entity_bits: entity.to_bits(), collider }
}

fn set_layer(entity: Entity, layer: u8) -> SceneOp { SceneOp::SetSceneLayer { entity_bits: entity.to_bits(), layer } }

fn authored_body() -> RigidBody3D {
    RigidBody3D { enabled: false, kind: BodyKind::KinematicPosition, gravity_scale: -2.0, linear_damping: 0.125, angular_damping: 0.25,
        linear_velocity: [1.5, -2.5, 3.25], angular_velocity: [-4.0, 5.0, -6.0], lock_rotation: [true, false, true], ccd_enabled: true, can_sleep: false }
}

fn authored_collider(shape: ColliderShape3D) -> Collider3D {
    Collider3D { enabled: false, shape, offset: [-0.25, 0.5, 1.25], friction: 0.875, restitution: 0.625, density: 1.75, is_sensor: true, collision_mask: HIGH_BIT | 1 }
}

#[test]
fn physics_3d_roundtrips_all_shapes_gravity_high_bit_and_sidecar() {
    let work = Scratch::new("roundtrip");
    let mut world = World::new();
    let shapes = [ColliderShape3D::Cuboid { half_extents: Vec3::new(0.75, 1.0, 2.0) }, ColliderShape3D::Ball { radius: 1.25 },
        ColliderShape3D::CapsuleX { half_height: 0.0, radius: 0.375 }, ColliderShape3D::CapsuleY { half_height: 0.625, radius: 0.5 },
        ColliderShape3D::CapsuleZ { half_height: 0.875, radius: 0.75 }];
    let body = authored_body();
    let physics_2d = PhysicsSettings2D { gravity: [0.75, -2.5] };
    let physics_3d = PhysicsSettings3D { gravity: [1.5, -1.62, 0.75] };
    world.insert_resource(physics_2d);
    world.insert_resource(physics_3d);
    let entities: Vec<_> = shapes.into_iter().zip(41..).map(|(shape, id)| {
        let entity = spawn(&mut world, id);
        world.entity_mut(entity).insert((SceneLayer(31), body, authored_collider(shape)));
        entity
    }).collect();
    world.entity_mut(entities[0]).insert((RigidBody2D::default(), Collider2D::default()));
    world.entity_mut(entities[1]).remove::<RigidBody3D>();
    let document = capture_scene_document(&mut world, "3D physics");
    let ron = work.0.join("Main.mscene.ron");
    let binary = work.0.join("Main.mscene.bin");
    let meta = AssetMeta::sidecar_path(&ron);
    let original_meta = std::fs::read(root().join("../../assets/physics-2d-mvp/scenes/Main.mscene.ron.meta")).unwrap();
    std::fs::write(&meta, &original_meta).unwrap();
    save_scene_ron(&ron, &document).unwrap();
    save_scene_bin(&binary, &document).unwrap();
    assert_eq!(std::fs::read(&meta).unwrap(), original_meta);
    assert!(std::fs::read(&binary).unwrap().starts_with(SCENE_BIN_MAGIC));
    for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&binary).unwrap()] {
        assert_eq!(reopened, document);
        let mut fresh = World::new();
        let map = restore_scene_snapshot(&mut fresh, &reopened);
        assert_eq!(*fresh.resource::<PhysicsSettings2D>(), physics_2d);
        assert_eq!(*fresh.resource::<PhysicsSettings3D>(), physics_3d);
        for (index, shape) in shapes.into_iter().enumerate() {
            let id = 41 + index as u64;
            let entity = map[&id];
            assert_eq!(scene_record_id(&fresh, entity), Some(id));
            assert_eq!(fresh.get::<SceneLayer>(entity), Some(&SceneLayer(31)));
            assert_eq!(fresh.get::<Collider3D>(entity), Some(&authored_collider(shape)));
            assert_eq!(fresh.get::<RigidBody3D>(entity), (index != 1).then_some(&body));
            assert_eq!(fresh.get::<RigidBody2D>(entity).is_some(), index == 0);
            assert_eq!(fresh.get::<Collider2D>(entity).is_some(), index == 0);
        }
    }
}

#[test]
fn physics_3d_defaults_for_every_frozen_archive_and_old_ron() {
    let old = "../me-scene/tests/fixtures";
    let recent = "../me-scene/src/format/fixtures";
    let binary = [
        (old, "legacy-v2.bin"), (old, "legacy-v3.bin"), (old, "legacy-v4.bin"), (old, "legacy-v5.bin"),
        (old, "legacy-v6.bin"), (old, "legacy-v7.bin"), (old, "legacy-v8.bin"), (old, "legacy-v9.bin"),
        (old, "legacy-v10.bin"), (old, "legacy-v11.bin"), (old, "legacy-v12.bin"), (old, "canvas-navigation-v13.bin"),
        (old, "legacy-v14.bin"), (old, "fitter-particle-v15.bin"), (old, "particle-lighting-v16.bin"),
        (recent, "canvas_group_v17.bin"), (recent, "joints_v18.bin"), (recent, "sprite_skin_v19.bin"),
        (recent, "sprite_skin_v20.bin"), (recent, "image_fill_v21.bin"), (recent, "camera_follow_v22.bin"),
        (recent, "camera_follow_v23.bin"), (recent, "physics_3d_v24.bin"), (recent, "sprite-normal-v25.bin"),
    ];
    let assert_defaults = |scene: &SceneAsset| {
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.physics_3d.gravity, [0.0, -9.81, 0.0]);
        assert!(scene.entities.iter().all(|record| record.rigid_body_3d.is_none() && record.collider_3d.is_none()));
    };
    for (dir, file) in binary {
        let scene = load_scene_bin(&root().join(dir).join(file)).unwrap_or_else(|err| panic!("{file}: {err}"));
        assert_defaults(&scene);
    }
    for version in 2..SCENE_SCHEMA_VERSION {
        let old_ron = format!(r#"(schema_version:{version},name:"Legacy",entities:[(stable_id:5,name:"Old",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))])"#);
        let scene = upgrade_scene(ron::from_str(&old_ron).unwrap()).unwrap();
        assert_defaults(&scene);
    }
}

#[test]
fn physics_3d_snapshot_prefab_copy_and_delete_undo_share_record_path() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let actor = spawn(&mut world, ACTOR_ID);
    let child = spawn(&mut world, CHILD_ID);
    let body = authored_body();
    let collider = authored_collider(ColliderShape3D::Ball { radius: 0.625 });
    world.entity_mut(child).insert(ParentEntity(actor));
    log.apply(&mut world, batch(vec![set_body(actor, Some(body)), set_collider(child, Some(collider)), set_layer(child, 31)])).unwrap();
    world.insert_resource(PhysicsSettings3D::default());
    let gravity = PhysicsSettings3D { gravity: [0.25, -1.62, 0.75] };
    log.apply(&mut world, batch(vec![SceneOp::SetPhysicsSettings3D(gravity)])).unwrap();
    let document = capture_scene_document(&mut world, "Authoring");
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: document.name.clone(), entities: document.entities.clone() };
    let prefab = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let subtree = capture_scene_subtree(&mut world, actor).unwrap();
    for created in [
        instantiate_prefab(&mut world, &prefab, Vec3::X, &[]),
        log.apply(&mut world, batch(vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [2.0, 0.0, 0.0] }])).unwrap().1,
    ] {
        assert_eq!(created.len(), 2);
        let copied_child = *created.iter().find(|&&entity| world.get::<ParentEntity>(entity).is_some()).unwrap();
        let copied_actor = world.get::<ParentEntity>(copied_child).unwrap().0;
        assert_eq!(world.get::<RigidBody3D>(copied_actor), Some(&body));
        assert_eq!(world.get::<Collider3D>(copied_child), Some(&collider));
        assert_eq!(world.get::<SceneLayer>(copied_child), Some(&SceneLayer(31)));
        assert_ne!(scene_record_id(&world, copied_child), Some(CHILD_ID));
        assert_eq!(*world.resource::<PhysicsSettings3D>(), gravity);
    }
    log.undo(&mut world).unwrap();
    let snapshot = capture_scene_snapshot(&mut world, "Play");
    world.despawn(child);
    world.entity_mut(actor).remove::<RigidBody3D>();
    world.resource_mut::<PhysicsSettings3D>().gravity = [0.0; 3];
    let map = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&map);
    let actor = map[&actor.to_bits()];
    let child = map[&child.to_bits()];
    assert_eq!(scene_record_id(&world, actor), Some(ACTOR_ID));
    assert_eq!(scene_record_id(&world, child), Some(CHILD_ID));
    assert_eq!(world.get::<Collider3D>(child), Some(&collider));
    assert_eq!(*world.resource::<PhysicsSettings3D>(), gravity);
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: child.to_bits() }])).unwrap();
    let replaced = log.undo_with_restored(&mut world).unwrap().1[0];
    assert_ne!(replaced, child);
    assert_eq!(scene_record_id(&world, replaced), Some(CHILD_ID));
    assert_eq!(world.get::<ParentEntity>(replaced).unwrap().0, actor);
    assert_eq!(world.get::<Collider3D>(replaced), Some(&collider));
    log.undo(&mut world).unwrap();
    assert_eq!(*world.resource::<PhysicsSettings3D>(), PhysicsSettings3D::default());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RigidBody3D>(actor).is_none());
    assert!(world.get::<Collider3D>(replaced).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<RigidBody3D>(actor), Some(&body));
    assert_eq!(world.get::<Collider3D>(replaced), Some(&collider));
    assert_eq!(world.get::<SceneLayer>(replaced), Some(&SceneLayer(31)));
}

#[test]
fn mscene97_imports_authored_physics_shader_and_particle_modules() {
    use me_physics::{CharacterController3D, ColliderGeometry3D, CompoundColliderPart3D};
    use me_scene::{MeshSurfaceShaderRef, PlayWorldSnapshot};
    use me_vfx::SerializedParticleModules3D;

    let mut world = World::new();
    let entity = spawn(&mut world, ACTOR_ID);
    let shape = ColliderShape3D::Ball { radius: 0.6 };
    let geometry = ColliderGeometry3D::Compound { parts: vec![CompoundColliderPart3D {
        shape, translation: [0.0, 0.1, 0.0], rotation: [0.0, 0.0, 0.0, 1.0],
    }] };
    let controller = CharacterController3D { step_height: 0.25, slope_limit_degrees: 55.0, ..Default::default() };
    let shader = MeshSurfaceShaderRef { guid: None, path: "assets/Mesh.fx.wgsl".into() };
    let modules = SerializedParticleModules3D { mesh_path: "assets/Emitter.glb".into(), stretch: 0.25, render_mesh: true, ..Default::default() };
    world.entity_mut(entity).insert((authored_collider(shape), geometry.clone(), controller, MeshRenderer::default(), shader.clone(),
        SerializedParticleSystem3D::default(), modules.clone()));
    let scene = capture_scene_document(&mut world, "Archive");
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    let legacy_ron = ron::to_string(&SceneAsset { schema_version: 97, ..scene.clone() }).unwrap();
    let mut diagnostics = SceneLoadDiagnostics::default();
    assert_eq!(decode_scene_ron_with_diagnostics(&legacy_ron, &mut diagnostics).unwrap(), scene);
    assert_eq!(diagnostics.source_schema_version, 97);

    // Captured from this test's writer in 00a901b0, before MSCENE98.
    let original = include_bytes!("../../tests/fixtures/mscene97-original.bin");
    assert!(original.starts_with(binary::SCENE_BIN_MAGIC_V97));
    let upgraded = decode_scene_bin_with_diagnostics(original, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, upgraded.schema_version), (97, SCENE_SCHEMA_VERSION));
    let [record] = upgraded.entities.as_slice() else { panic!("expected one authored record") };
    assert_eq!(record.collider_geometry_3d.as_ref(), Some(&geometry));
    assert_eq!(record.character_controller_3d.as_ref(), Some(&controller));
    assert_eq!(record.mesh_surface_shader.as_ref(), Some(&shader));
    assert_eq!(record.particle_modules_3d.as_ref(), Some(&modules));
    assert!(record.rig_3d.is_none());
    assert_eq!(upgraded, scene);
    let preview = read_binary_scene_preview(original, 1, || false).unwrap();
    assert_eq!(preview[0].stable_id, ACTOR_ID);
    assert!(preview[0].unsupported_mesh_components);
    let checks = std::cell::Cell::new(0);
    assert!(read_binary_scene_preview(original, 1, || { checks.set(checks.get() + 1); checks.get() == 2 }).is_err());
    assert_eq!(checks.get(), 2);
    assert!(read_binary_scene_preview(original, 0, || false).is_err());
    let mut wrong_header = original.to_vec();
    wrong_header[..8].copy_from_slice(b"MSCENE00");
    for invalid in [wrong_header.as_slice(), &original[..original.len() - 1]] {
        assert!(decode_scene_bin(invalid).is_err());
        assert!(read_binary_scene_preview(invalid, 1, || false).is_err());
    }
    assert!(matches!(me_scene::format::decode_scene_bin(original), Err(SceneFormatError::UnsupportedVersion(97))));

    let bytes = encode_scene_bin(&upgraded).unwrap();
    assert!(bytes.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&bytes).unwrap(), scene);
    assert!(read_binary_scene_preview(&bytes, 1, || false).unwrap()[0].unsupported_mesh_components);

    let play = PlayWorldSnapshot::capture(&mut world, "Play");
    let restored = play.try_restore(&mut world).unwrap()[&ACTOR_ID];
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name.clone(), entities: scene.entities.clone() };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let instance = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[])[0];
    for entity in [restored, instance] {
        assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&geometry));
        assert_eq!(world.get::<CharacterController3D>(entity), Some(&controller));
        assert_eq!(world.get::<MeshSurfaceShaderRef>(entity), Some(&shader));
        assert_eq!(world.get::<SerializedParticleModules3D>(entity), Some(&modules));
    }

    let before = &scene.entities[0];
    let mut after = before.clone();
    after.collider_geometry_3d = None;
    after.character_controller_3d = None;
    after.mesh_surface_shader = None;
    after.particle_modules_3d = None;
    me_scene::format::apply_record_patch(&mut world, instance, before, &after, &Default::default(), None);
    assert!(world.get::<ColliderGeometry3D>(instance).is_none());
    assert!(world.get::<CharacterController3D>(instance).is_none());
    assert!(world.get::<MeshSurfaceShaderRef>(instance).is_none());
    assert!(world.get::<SerializedParticleModules3D>(instance).is_none());
}

#[test]
fn physics_3d_mask_repair_is_atomic_and_rebinds_all_targets() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let source = spawn(&mut world, 1);
    let a = spawn(&mut world, 2);
    let b = spawn(&mut world, 3);
    let unrelated = spawn(&mut world, 4);
    let collider = Collider3D { collision_mask: 0, ..Default::default() };
    world.entity_mut(source).insert((SceneLayer(31), Collider3D { collision_mask: 1 << 4, ..collider }));
    world.entity_mut(a).insert((SceneLayer(4), collider));
    let body = authored_body();
    world.entity_mut(b).insert((SceneLayer(4), body, Collider3D { collision_mask: 8, ..collider }));
    world.entity_mut(unrelated).insert((SceneLayer(5), collider));
    let invalid = batch(vec![set_layer(a, 3), SceneOp::SetCollisionMasks3D { updates: vec![(a.to_bits(), HIGH_BIT), (b.to_bits() ^ (1 << 32), HIGH_BIT)] }]);
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(log.apply(&mut world, invalid).is_err());
    assert_eq!(log.undo_len(), 0);
    assert_eq!(world.get::<SceneLayer>(a), Some(&SceneLayer(4)));
    assert_eq!(world.get::<Collider3D>(a).unwrap().collision_mask, 0);
    let repair = reciprocate_collision_mask_3d(&mut world, source, 4).unwrap();
    let repair = batch(vec![repair]);
    assert!(log.dry_run(&world, &repair).valid);
    log.apply(&mut world, repair).unwrap();
    assert_eq!(log.undo_len(), 1);
    assert_eq!(world.get::<Collider3D>(source).unwrap().collision_mask, 1 << 4);
    assert_eq!(world.get::<Collider3D>(unrelated).unwrap().collision_mask, 0);
    assert_eq!(world.get::<Collider3D>(a).unwrap().collision_mask, HIGH_BIT);
    assert_eq!(world.get::<Collider3D>(b).unwrap().collision_mask, HIGH_BIT | 8);
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: b.to_bits() }])).unwrap();
    let b = log.undo_with_restored(&mut world).unwrap().1[0];
    assert_eq!(scene_record_id(&world, b), Some(3));
    assert_eq!(world.get::<RigidBody3D>(b), Some(&body));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Collider3D>(a).unwrap().collision_mask, 0);
    assert_eq!(world.get::<Collider3D>(b).unwrap().collision_mask, 8);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<Collider3D>(b).unwrap().collision_mask, HIGH_BIT | 8);
}

#[test]
fn physics_3d_presets_and_component_removal_have_single_step_history() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    for (preset, expected_kind, expected_scale) in [
        (Physics3DPreset::DynamicBox, Some(BodyKind::Dynamic), [1.0; 3]),
        (Physics3DPreset::StaticFloor, Some(BodyKind::Fixed), [10.0, 1.0, 10.0]),
        (Physics3DPreset::TriggerZone, None, [1.0; 3]),
    ] {
        let local = LocalTransform { translation: [1.0, 2.0, 3.0], ..LocalTransform::IDENTITY };
        let before = log.undo_len();
        let entity = log.apply(&mut world, batch(vec![SceneOp::SpawnPhysics3D { preset, local, sibling_index: 5 }])).unwrap().1[0];
        let col = *world.get::<Collider3D>(entity).unwrap();
        assert_eq!(world.get::<RigidBody3D>(entity).map(|body| body.kind), expected_kind);
        assert_eq!(world.get::<LocalTransform>(entity).unwrap().scale, expected_scale);
        assert_eq!(world.get::<LocalTransform>(entity).unwrap().translation, local.translation);
        assert_eq!(world.get::<SiblingIndex>(entity), Some(&SiblingIndex(5)));
        assert_eq!(world.get::<MeshRenderer>(entity).map(|mesh| mesh.mesh_id), expected_kind.map(|_| 0));
        assert_eq!(col.is_sensor, expected_kind.is_none());
        assert_eq!(col.shape, ColliderShape3D::Cuboid { half_extents: Vec3::splat(if col.is_sensor { 1.0 } else { 0.5 }) });
        let stable_id = capture_scene_document(&mut world, "").entities.into_iter().find(|record| record.name == world.get::<SceneName>(entity).unwrap().0).unwrap().stable_id;
        assert_eq!(log.undo_len(), before + 1);
        log.undo(&mut world).unwrap();
        assert!(world.get_entity(entity).is_err());
        log.redo(&mut world).unwrap();
        let restored = world.query::<(Entity, &SceneRecordId)>().iter(&world).find(|(_, id)| id.0 == stable_id).unwrap().0;
        assert_eq!(world.get::<Collider3D>(restored), Some(&col));
        let body = world.get::<RigidBody3D>(restored).copied();
        log.apply(&mut world, batch(vec![set_body(restored, None), set_collider(restored, None)])).unwrap();
        assert!(world.get::<Collider3D>(restored).is_none() && world.get::<RigidBody3D>(restored).is_none());
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<Collider3D>(restored), Some(&col));
        assert_eq!(world.get::<RigidBody3D>(restored).copied(), body);
    }
}

#[test]
fn physics_3d_handwritten_invalid_fields_remain_available_for_explicit_repair() {
    let work = Scratch::new("repair");
    let ron = work.0.join("Invalid.mscene.ron");
    std::fs::write(&ron, r#"(
        schema_version: 19, name: "Repair", physics_3d: (gravity: (NaN, -9.81, inf)), entities: [(
            stable_id: 17, name: "Invalid", tag: "", layer: 255, parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            rigid_body_3d: Some((gravity_scale: NaN, linear_damping: -2.0)),
            collider_3d: Some((shape: Ball(radius: -1.0), density: inf, collision_mask: 2147483648)),
        )],
    )"#).unwrap();
    let scene = load_scene_ron(&ron).unwrap();
    let mut world = World::new();
    let entity = restore_scene_snapshot(&mut world, &scene)[&17];
    assert_eq!(world.get::<SceneLayer>(entity), Some(&SceneLayer(255)));
    assert!(world.resource::<PhysicsSettings3D>().gravity[0].is_nan());
    let body = *world.get::<RigidBody3D>(entity).unwrap();
    let col = *world.get::<Collider3D>(entity).unwrap();
    assert!(body.gravity_scale.is_nan() && col.density.is_infinite());
    let mut log = TransactionLog::default();
    let fix = batch(vec![set_layer(entity, 31), set_body(entity, Some(RigidBody3D { gravity_scale: 1.0, ..body })),
        set_collider(entity, Some(Collider3D { shape: ColliderShape3D::Ball { radius: 0.5 }, ..col })),
        SceneOp::SetPhysicsSettings3D(PhysicsSettings3D::default())]);
    assert!(log.dry_run(&world, &fix).valid);
    log.apply(&mut world, fix).unwrap();
    assert_eq!(world.get::<SceneLayer>(entity), Some(&SceneLayer(31)));
    assert_eq!(world.get::<Collider3D>(entity).unwrap().collision_mask, HIGH_BIT);
    assert_eq!(world.get::<RigidBody3D>(entity).unwrap().linear_damping, -2.0);
    assert!(world.get::<Collider3D>(entity).unwrap().density.is_infinite());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SceneLayer>(entity), Some(&SceneLayer(255)));
    assert!(world.get::<RigidBody3D>(entity).unwrap().gravity_scale.is_nan());
    assert_eq!(world.get::<Collider3D>(entity).unwrap().shape, ColliderShape3D::Ball { radius: -1.0 });
    assert!(world.resource::<PhysicsSettings3D>().gravity[0].is_nan());
}

#[test]
fn physics_3d_frozen_v24_keeps_camera_and_stable_follow_binding() {
    use me_render::{CameraFollow2D, CameraProjection, RuntimeEntityBinding, SceneEntityBinding};

    // Produced with the e8ef297 MSCENE24 writer before changing the archive schema.
    let witness = root().join("../me-scene/src/format/fixtures/physics_3d_v24");
    let archive = witness.with_extension("bin");
    assert!(std::fs::read(&archive).unwrap().starts_with(b"MSCENE24"));
    let scene = load_scene_bin(&archive).unwrap();
    assert_eq!(scene, load_scene_ron(&witness.with_extension("ron")).unwrap());
    let authored = scene.entities.iter().find(|record| record.stable_id == 1).unwrap();
    assert_eq!(authored.camera_follow_2d.as_ref().unwrap().target, SceneEntityBinding::Entity(2));
    let work = Scratch::new("v24");
    let upgraded = work.0.join("Migrated.mscene.bin");
    save_scene_bin(&upgraded, &scene).unwrap();
    assert!(std::fs::read(&upgraded).unwrap().starts_with(SCENE_BIN_MAGIC));
    let reopened = load_scene_bin(&upgraded).unwrap();
    assert_eq!(reopened, scene);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &reopened).unwrap();
    let follow = world.get::<CameraFollow2D>(ids[&1]).unwrap();
    assert_eq!(follow.target, RuntimeEntityBinding::Entity { entity: ids[&2], stable_id: 2 });
    assert_eq!(follow.dead_zone, [2.0, 1.0]);
    let camera = world.get::<Camera3D>(ids[&1]).unwrap();
    assert_eq!((camera.projection, camera.orthographic_size), (CameraProjection::Orthographic, 2.8125));
    assert_eq!(camera.pixel_perfect_2d.unwrap().reference_resolution, [320, 180]);
}

#[test]
fn physics_3d_frozen_v25_migrates_to_joint_archive_without_losing_sprite_normals() {
    let witness = root().join("../me-scene/src/format/fixtures/sprite-normal-v25");
    let archive = witness.with_extension("bin");
    let original = std::fs::read(&archive).unwrap();
    assert!(original.starts_with(binary::SCENE_BIN_MAGIC_V25));
    let mut scene = load_scene_bin(&archive).unwrap();
    assert_eq!(scene, load_scene_ron(&witness.with_extension("ron")).unwrap());
    assert_eq!(scene.physics_3d, PhysicsSettings3D::default());
    assert!(scene.entities.iter().all(|record| record.rigid_body_3d.is_none() && record.collider_3d.is_none()));

    let record = scene.entities.iter_mut().find(|record| record.stable_id == 23).unwrap();
    assert_eq!(record.sprite.as_ref().unwrap().normal_scale, 1.75);
    assert_eq!(record.light_2d.as_ref().unwrap().height, 2.5);
    let body = authored_body();
    let collider = authored_collider(ColliderShape3D::CapsuleZ { half_height: 0.75, radius: 0.25 });
    record.rigid_body_3d = Some(body);
    record.collider_3d = Some(collider);
    scene.physics_3d.gravity = [0.5, -3.0, 1.0];

    let work = Scratch::new("sprite-normal-physics");
    let ron = work.0.join("Joined.mscene.ron");
    let binary = work.0.join("Joined.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&binary, &scene).unwrap();
    assert!(std::fs::read(&binary).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    let reopened = load_scene_bin(&binary).unwrap();
    assert_eq!(reopened, scene);
    assert_eq!(std::fs::read(&archive).unwrap(), original);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &reopened).unwrap();
    let entity = ids[&23];
    assert_eq!(world.get::<SpriteRenderer>(entity).unwrap().normal_scale, 1.75);
    assert_eq!(world.get::<Light2D>(entity).unwrap().height, 2.5);
    assert_eq!(world.get::<RigidBody3D>(entity), Some(&body));
    assert_eq!(world.get::<Collider3D>(entity), Some(&collider));
    assert_eq!(world.resource::<PhysicsSettings3D>(), &scene.physics_3d);
}
