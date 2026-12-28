use super::*;
use crate::transaction::CanvasComponentEdit;
use crate::{SceneOp, TransactionBatch, TransactionLog, TxError, capture_scene_subtree};
use me_app::{App, Time};
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec2;
use me_physics::{BodyKind, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsEventKind, PhysicsEvents2D, PhysicsPlugin, RigidBodyInterpolation2D, TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TilemapCollider2D, sync_bodies_and_colliders_2d};
use me_render::{CameraClearFlags, CameraProjection};

fn sample_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/physics-2d-mvp/scenes/Main.mscene.ron")
}

#[test]
fn frozen_v6_archive_preserves_physics_and_defaults_animation() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let bin = load_scene_bin(&fixtures.join("legacy-v6.bin")).unwrap();
    let ron = load_scene_ron(&fixtures.join("legacy-v6.ron")).unwrap();
    assert_eq!(bin, ron);
    assert_eq!(bin.schema_version, SCENE_SCHEMA_VERSION);
    assert!(bin.entities.iter().any(|record| record.rigid_body_2d.is_some() && record.collider_2d.is_some()));
    assert!(bin.entities.iter().any(|record| record.tilemap_collider_2d.is_some()));
    assert!(bin.entities.iter().all(|record| record.animation_player_2d.is_none()));
}

#[test]
fn current_ron_and_binary_keep_authored_physics_and_scene_sidecar() {
    let source = sample_path();
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/me-scene-tests").join(std::process::id().to_string());
    std::fs::create_dir_all(&scratch).unwrap();
    let ron_path = scratch.join("Main.mscene.ron");
    let bin_path = scratch.join("Main.mscene.bin");
    let sidecar = AssetMeta::sidecar_path(&ron_path);
    let sidecar_bytes = std::fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    let meta: AssetMeta = ron::from_str(std::str::from_utf8(&sidecar_bytes).unwrap()).unwrap();
    assert!(!meta.guid.is_zero());
    assert_eq!(meta.importer, ImporterKind::Scene);
    std::fs::copy(&source, &ron_path).unwrap();
    std::fs::write(&sidecar, &sidecar_bytes).unwrap();

    let fixture = load_scene_ron(&ron_path).unwrap();
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &fixture);
    let entity = entities[&4];
    let layer: me_physics::SceneLayer = SceneLayer(31);
    let body = RigidBody2D {
        enabled: false, kind: BodyKind::KinematicPosition, gravity_scale: -2.0, linear_damping: 0.3,
        angular_damping: 0.2, linear_velocity: [2.0, -1.0], angular_velocity: 0.7,
        lock_rotation: false, ccd_enabled: true, can_sleep: false, interpolation: RigidBodyInterpolation2D::Interpolate,
    };
    let collider = Collider2D {
        enabled: true, shape: ColliderShape2D::CapsuleX { half_height: 0.75, radius: 0.3 }, offset: [0.2, -0.4],
        friction: 0.7, restitution: 0.6, density: 1.8, is_sensor: true, collision_mask: 1 << 31, material: None,
    };
    let tilemap = TilemapCollider2D {
        enabled: false, geometry_mode: TileColliderGeometryMode::OutlinePolylines, offset: [-0.2, 0.4],
        friction: 0.3, restitution: 0.2, is_sensor: true, collision_mask: 1 << 31, material: None,
    };
    let chunks = ComputedTileColliderChunks2D {
        chunks: [([1, 2], TileColliderChunk2D {
            revision: 7,
            shape: TileChunkCollisionShape2D::Polylines(vec![vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]]),
        })].into(),
    };
    let gravity = PhysicsSettings2D { gravity: [0.5, -5.0] };
    set_physics_settings_2d(&mut world, gravity);
    world.entity_mut(entity).insert((layer, body, collider.clone(), tilemap, chunks));
    let expected = capture_scene_snapshot(&mut world, &fixture.name);
    assert_eq!(expected.physics_2d, gravity);
    let record = expected.entities.iter().find(|record| record.stable_id == entity.to_bits()).unwrap();
    assert_eq!((record.layer, record.rigid_body_2d, record.collider_2d.as_ref(), record.tilemap_collider_2d), (31, Some(body), Some(&collider), Some(tilemap)));
    save_scene_ron(&ron_path, &expected).unwrap();
    save_scene_bin(&bin_path, &load_scene_ron(&ron_path).unwrap()).unwrap();
    assert!(std::fs::read(&bin_path).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(std::fs::read(&sidecar).unwrap(), sidecar_bytes);
    let reopened = load_scene_bin(&bin_path).unwrap();
    assert_eq!(reopened, expected);

    let restored = restore_scene_snapshot(&mut world, &reopened)[&entity.to_bits()];
    assert_eq!(world.get::<RigidBody2D>(restored), Some(&body));
    assert_eq!(world.get::<Collider2D>(restored), Some(&collider));
    assert_eq!(world.get::<TilemapCollider2D>(restored), Some(&tilemap));
    assert!(world.get::<ComputedTileColliderChunks2D>(restored).is_none());
    for path in [ron_path, bin_path, sidecar] { std::fs::remove_file(path).unwrap(); }
    std::fs::remove_dir(scratch).unwrap();
}

#[test]
fn frozen_v6_archive_keeps_authored_physics_canvas_and_absent_layout() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    // The binary was written from this RON fixture with the e3f22e5 scene writer.
    let binary = load_scene_bin(&fixtures.join("legacy-v6.bin")).unwrap();
    assert_eq!(binary, load_scene_ron(&fixtures.join("legacy-v6.ron")).unwrap());
    assert_eq!(binary.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(binary.physics_2d.gravity, [0.5, -5.0]);
    assert!(binary.entities.iter().all(|entity| entity.layout_group.is_none() && entity.layout_element.is_none()));
    let body = binary.entities[2].rigid_body_2d.unwrap();
    let collider = binary.entities[2].collider_2d.as_ref().unwrap();
    let tilemap = binary.entities[2].tilemap_collider_2d.unwrap();
    assert_eq!((body.kind, body.gravity_scale, body.ccd_enabled), (BodyKind::KinematicPosition, -2.0, true));
    assert_eq!(collider.shape, ColliderShape2D::CapsuleX { half_height: 0.75, radius: 0.3 });
    assert_eq!(collider.collision_mask, 1 << 31);
    assert_eq!((tilemap.geometry_mode, tilemap.is_sensor, tilemap.collision_mask), (TileColliderGeometryMode::OutlinePolylines, true, 1 << 31));

    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &binary);
    assert_eq!(world.get::<UiCanvas>(entities[&2]).unwrap().camera_binding.target(), Some(entities[&1]));
    assert_eq!(world.get::<RigidBody2D>(entities[&3]), Some(&body));
    assert_eq!(world.get::<Collider2D>(entities[&3]), Some(collider));
    assert_eq!(world.get::<TilemapCollider2D>(entities[&3]), Some(&tilemap));
    assert_eq!(world.get::<SceneLayer>(entities[&3]), Some(&SceneLayer(31)));
    assert_eq!(world.get::<RectTransform>(entities[&3]).unwrap().rotation_degrees, 45.0);
    assert!(world.get::<UiLayoutGroup>(entities[&3]).is_none());
    assert!(world.get::<UiLayoutElement>(entities[&3]).is_none());
}

fn physics_edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn apply(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Physics 2D".into(), ops }).unwrap().1
}

#[test]
fn physics_transactions_undo_redo_and_rebind_after_restore() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let world = &mut app.world;
    let mut log = TransactionLog::default();
    let entity = world.spawn((LocalTransform::IDENTITY, SceneLayer(6), Collider2D::default())).id();
    let gravity = PhysicsSettings2D { gravity: [0.0, -5.0] };
    let body = RigidBody2D { gravity_scale: 2.0, ..Default::default() };
    let collider = Collider2D { collision_mask: 1 << 31, ..Default::default() };
    let tilemap = TilemapCollider2D::default();
    apply(&mut log, world, vec![
        SceneOp::SetPhysicsSettings2D(gravity), physics_edit(entity, CanvasComponentEdit::RigidBody2D(Some(body))),
        physics_edit(entity, CanvasComponentEdit::Collider2D(Some(collider.clone()))), physics_edit(entity, CanvasComponentEdit::Layer(Some(31))),
        physics_edit(entity, CanvasComponentEdit::TilemapCollider2D(Some(tilemap))),
    ]);
    assert_eq!(log.undo_len(), 1);
    assert_eq!(world.resource::<PhysicsWorld2D>().gravity, Vec2::from_array(gravity.gravity));
    let snapshot = capture_scene_snapshot(world, "Physics edits");
    let restored = restore_scene_snapshot(world, &snapshot);
    log.rebind_scene_entities(&restored);
    let entity = restored[&entity.to_bits()];

    log.undo(world).unwrap();
    assert_eq!(*world.resource::<PhysicsSettings2D>(), PhysicsSettings2D::default());
    assert_eq!(world.resource::<PhysicsWorld2D>().gravity, PhysicsSettings2D::default().effective_gravity());
    assert!(world.get::<RigidBody2D>(entity).is_none());
    assert_eq!(world.get::<Collider2D>(entity), Some(&Collider2D::default()));
    assert_eq!(world.get::<SceneLayer>(entity), Some(&SceneLayer(6)));
    assert!(world.get::<TilemapCollider2D>(entity).is_none());
    log.redo(world).unwrap();
    assert_eq!(*world.resource::<PhysicsSettings2D>(), gravity);
    assert_eq!(world.resource::<PhysicsWorld2D>().gravity, Vec2::from_array(gravity.gravity));
    assert_eq!(world.get::<RigidBody2D>(entity), Some(&body));
    assert_eq!(world.get::<Collider2D>(entity), Some(&collider));
    assert_eq!(world.get::<SceneLayer>(entity), Some(&SceneLayer(31)));
    assert_eq!(world.get::<TilemapCollider2D>(entity), Some(&tilemap));

    let bad = TransactionBatch {
        label: "Invalid gravity".into(),
        ops: vec![physics_edit(entity, CanvasComponentEdit::Collider2D(None)), SceneOp::SetPhysicsSettings2D(PhysicsSettings2D { gravity: [1.0, f32::NAN] })],
    };
    assert!(!log.dry_run(world, &bad).valid);
    assert!(matches!(log.apply(world, bad), Err(TxError::InvalidPhysicsGravity)));
    assert_eq!(log.undo_len(), 1);
    assert_eq!(*world.resource::<PhysicsSettings2D>(), gravity);
    assert_eq!(world.get::<Collider2D>(entity), Some(&collider));
}

#[test]
fn copied_and_restored_deleted_entities_keep_authored_physics_only() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let sample = load_scene_ron(&sample_path()).unwrap();
    let source = restore_scene_snapshot(&mut world, &sample)[&4];
    let layer = SceneLayer(31);
    let tilemap = TilemapCollider2D { collision_mask: 1 << 31, ..Default::default() };
    world.entity_mut(source).insert((layer, SceneActive(false), SiblingIndex(8), tilemap, ComputedTileColliderChunks2D::default()));
    let subtree = capture_scene_subtree(&mut world, source).unwrap();
    let [copied] = apply(&mut log, &mut world, vec![SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [2.0, 0.0, 0.0],
    }]).try_into().unwrap();
    let assert_authored_fields = |world: &World, entity: Entity| {
        assert_eq!(world.get::<RigidBody2D>(entity).copied(), sample.entities[3].rigid_body_2d);
        assert_eq!(world.get::<Collider2D>(entity), sample.entities[3].collider_2d.as_ref());
        assert_eq!(world.get::<TilemapCollider2D>(entity), Some(&tilemap));
        assert_eq!(world.get::<SceneLayer>(entity), Some(&layer));
        assert_eq!(world.get::<SceneActive>(entity), Some(&SceneActive(false)));
        assert!(world.get::<ComputedTileColliderChunks2D>(entity).is_none());
    };
    assert_authored_fields(&world, copied);
    assert_eq!(world.get::<LocalTransform>(copied).unwrap().translation, [-1.0, 3.0, 0.0]);

    apply(&mut log, &mut world, vec![SceneOp::Despawn { entity_bits: source.to_bits() }]);
    for _ in 0..2 {
        log.undo(&mut world).unwrap();
        let restored = world.query::<(Entity, &SceneName, &SiblingIndex)>().iter(&world)
            .find(|&(entity, name, index)| entity != copied && name.0 == "Dynamic_Crate" && index.0 == 8).unwrap().0;
        assert_ne!(source, restored);
        assert_authored_fields(&world, restored);
        assert_eq!(world.get::<LocalTransform>(restored).unwrap().translation, [-3.0, 3.0, 0.0]);
        log.redo(&mut world).unwrap();
        assert!(world.get_entity(restored).is_err());
    }
}

#[test]
fn seven_entity_fixture_supports_zero_step_queries_and_fixed_step_replay() {
    let fixture = load_scene_ron(&sample_path()).unwrap();
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let entities = restore_scene_snapshot(&mut app.world, &fixture);
    let [camera, floor, gate, falling_crate, slider, slider_box, goal] = [1, 2, 3, 4, 5, 6, 7].map(|id| entities[&id]);
    assert_eq!(entities.len(), 7);
    let camera = app.world.get::<Camera3D>(camera).unwrap();
    assert_eq!((camera.projection, camera.orthographic_size, camera.clear_flags), (CameraProjection::Orthographic, 5.0, CameraClearFlags::SolidColor));
    assert!(fixture.entities.iter().skip(1).all(|record| record.sprite.as_ref().is_some_and(|sprite| sprite.sprite_guid.is_none() && sprite.sprite_path.is_empty())));
    assert!(app.world.get::<RigidBody2D>(gate).is_none());
    assert_eq!(app.world.resource::<PhysicsWorld2D>().rigid_body_count(), 0);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert_eq!((physics.rigid_body_count(), physics.collider_count()), (5, 6));
    let hits = physics.raycast_all(Vec2::new(-3.0, 4.5), Vec2::NEG_Y, 10.0, true, Default::default());
    assert_eq!(hits.iter().map(|hit| (hit.entity, hit.toi)).collect::<Vec<_>>(), [(falling_crate, 1.0), (floor, 7.5)]);

    let dt = app.world.resource::<Time>().fixed_dt;
    let mut gate_counts = [0, 0];
    let mut goal_slider_enters = 0;
    let mut goal_box_events = 0;
    for step in 1..=90 {
        app.tick(dt);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        for event in &app.world.resource::<PhysicsEvents2D>().triggers {
            if (event.sensor, event.other) == (gate, falling_crate) {
                gate_counts[usize::from(event.kind == PhysicsEventKind::Exit)] += 1;
            }
            if (event.sensor, event.other) == (goal, slider) && event.kind == PhysicsEventKind::Enter { goal_slider_enters += 1; }
            if (event.sensor, event.other) == (goal, slider_box) { goal_box_events += 1; }
        }
        if step == 36 {
            assert_eq!(gate_counts, [1, 0]);
            let y = app.world.get::<LocalTransform>(falling_crate).unwrap().translation[1];
            assert!((1.15..=1.28).contains(&y), "step 36 crate y: {y}");
        }
    }
    let position = |entity| app.world.get::<LocalTransform>(entity).unwrap().translation;
    assert_eq!(gate_counts, [1, 1]);
    assert_eq!((goal_slider_enters, goal_box_events), (1, 0));
    assert!((position(falling_crate)[1] + 2.5).abs() <= 0.05);
    assert!((position(slider)[0] - 3.5).abs() <= 0.02);
    assert!(position(slider_box)[0] >= 4.45);

    let restored = restore_scene_snapshot(&mut app.world, &fixture);
    assert_eq!(app.world.get::<LocalTransform>(restored[&4]).unwrap().translation, [-3.0, 3.0, 0.0]);
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert_eq!((physics.rigid_body_count(), physics.collider_count()), (0, 0));
    let events = app.world.resource::<PhysicsEvents2D>();
    assert!(events.triggers.is_empty() && events.collisions.is_empty());
    let time = app.world.resource::<Time>();
    assert_eq!((time.fixed_accumulator, time.elapsed_seconds, time.fixed_steps_this_frame, time.frame_count), (0.0, 0.0, 0, 0));
}

#[test]
fn rigidbody_interpolation_defaults_in_frozen_v44_and_legacy_ron() {
    // Written with the MSCENE44 writer at 37385ac using the adjacent RON.
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/rigidbody_interpolation_v44.bin");
    assert!(bytes.starts_with(b"MSCENE44"));
    let scene = decode_scene_bin(bytes).unwrap();
    let ron = decode_scene_ron(include_str!("../../../me-scene/src/format/fixtures/rigidbody_interpolation_v44.ron")).unwrap();
    assert_eq!(scene, ron);
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);

    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &scene);
    let body = world.get::<RigidBody2D>(entities[&1]).unwrap();
    assert_eq!(body.interpolation, RigidBodyInterpolation2D::None);
    assert_eq!(body.linear_velocity, [128.0, 64.0]);
    assert!(world.get::<Collider2D>(entities[&2]).unwrap().is_sensor);
    assert!(world.get::<RigidBody2D>(entities[&2]).is_none());

    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bytes).unwrap(), scene);
}
