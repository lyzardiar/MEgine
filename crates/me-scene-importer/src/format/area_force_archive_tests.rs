use super::*;
use crate::{CanvasComponentEdit, PrefabSourceRef, PrefabSourceRegistry, SceneOp, TransactionBatch, TransactionLog, area_force_2d_probe as probe, instantiate_linked_prefab};
use me_app::{App, CorePlugin};
use me_physics::{PhysicsPlugin, PhysicsWorld2D, sync_bodies_and_colliders_2d};
use sha2::{Digest, Sha256};

const FIXTURE: &str = include_str!("../../../../assets/physics-2d-area-force/assets/scenes/Main.mscene.ron");
const OLD_RON: &str = include_str!("../../../../assets/physics-2d-mvp/scenes/Main.mscene.ron");
// Matches the production archive recorded in docs/test-records/task_ad1bc98c.md.
const OLD_BIN: &[u8] = include_bytes!("../../../me-scene/tests/fixtures/area-force-mvp-v49.mscene.bin");

#[test]
fn area_force_v49_and_legacy_ron_decode_without_component() {
    let scene = decode_scene_ron(OLD_RON).unwrap();
    assert_eq!(&OLD_BIN[..8], b"MSCENE49");
    assert_eq!(format!("{:x}", Sha256::digest(OLD_BIN)), "1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe");
    assert!(scene.entities.iter().all(|row| row.area_directional_force_2d.is_none()));
    let migrated = decode_scene_bin(OLD_BIN).unwrap();
    assert_eq!(migrated, scene);
    let saved = prepare_scene_ron_save(Path::new("Legacy.mscene.ron"), &migrated).unwrap().unwrap();
    assert!(!saved.contains("area_directional_force_2d"));

    let replay = |scene: &SceneAsset| {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
        let ids = try_restore_scene_snapshot(&mut app.world, scene).unwrap();
        let bodies = [2, 4, 5, 6, 7].map(|id| ids[&id]);
        let mut records = Vec::new();
        let mut saw_trigger = false;
        sync_bodies_and_colliders_2d(&mut app.world);
        for step in 0..=60 {
            if step > 0 { app.tick_fixed_once(); }
            let sample = me_physics::sample_physics_2d(&app.world, &[], &[], &bodies);
            let physics = app.world.resource::<PhysicsWorld2D>();
            let bodies = bodies.iter().zip(sample.bodies).map(|(&entity, sample)| {
                let body = sample.unwrap();
                assert_eq!(physics.body_area_force_contributions(entity), 0);
                (body.position, body.angle, body.linear_velocity, body.angular_velocity, physics.body_is_sleeping(entity))
            }).collect::<Vec<_>>();
            let stable = |e| app.world.get::<SceneRecordId>(e).unwrap().0;
            let triggers: Vec<_> = sample.events.triggers.iter().map(|event| (event.kind, stable(event.sensor), stable(event.other))).collect();
            let collisions: Vec<_> = sample.events.collisions.iter().map(|event| (event.kind, stable(event.entity_a), stable(event.entity_b), event.normal_a_to_b)).collect();
            saw_trigger |= !triggers.is_empty();
            records.push((sample.fixed_step, bodies, triggers, collisions));
        }
        assert!(saw_trigger);
        records
    };
    assert_eq!(replay(&scene), replay(&migrated));
}

#[test]
fn area_force_transaction_capture_copy_and_binary_roundtrip() {
    let scene = decode_scene_ron(FIXTURE).unwrap();
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    let target = ids[&probe::TARGET_ID];
    let collider = world.get::<Collider2D>(target).unwrap().clone();
    let body = *world.get::<RigidBody2D>(target).unwrap();
    let op = |value| TransactionBatch { label: "Area force".into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: target.to_bits(), component: Box::new(CanvasComponentEdit::AreaDirectionalForce2D(value)),
    }] };
    let mut log = TransactionLog::default();
    let raw = AreaDirectionalForce2D { direction_degrees: -450.0, force_newtons: -0.0, affected_layers: 0, ..Default::default() };
    log.apply(&mut world, op(Some(raw))).unwrap();
    let normalized = raw.normalized();
    assert_eq!(normalized.direction_degrees, 270.0);
    assert_eq!(normalized.force_newtons.to_bits(), 0);
    assert_eq!(world.get::<AreaDirectionalForce2D>(target), Some(&normalized));
    assert_eq!(world.get::<Collider2D>(target), Some(&collider));
    assert_eq!(world.get::<RigidBody2D>(target), Some(&body));
    log.undo(&mut world).unwrap();
    assert!(world.get::<AreaDirectionalForce2D>(target).is_none());
    log.redo(&mut world).unwrap();

    let play_snapshot = capture_scene_snapshot(&mut world, "Area force Play snapshot");
    assert_eq!(play_snapshot.entities.iter().find(|row| row.stable_id == target.to_bits()).unwrap().area_directional_force_2d, Some(normalized));
    let document = capture_scene_document(&mut world, "Area force roundtrip");
    let archive = encode_scene_bin(&document).unwrap();
    assert!(archive.starts_with(SCENE_BIN_MAGIC));
    let mut historical = document.clone();
    historical.entities.iter_mut().find(|row| row.stable_id == probe::TARGET_ID).unwrap().sprite_skin_2d = Some(SerializedSpriteSkin2D {
        enabled: false, rig_guid: Some(me_base::AssetGuid([50; 16])), rig_path: "assets/old.spriterig.ron".into(), shared_member: None,
    });
    let v50 = legacy::encode_v50_for_test(historical.clone());
    assert_eq!(&v50[..8], b"MSCENE50");
    assert_eq!(decode_scene_bin(&v50).unwrap(), historical);
    historical.entities.iter_mut().find(|row| row.stable_id == probe::TARGET_ID).unwrap().grid_2d = Some(SerializedGrid2D {
        layout: SerializedGridLayout2D::Isometric, cell_size: [2.0, 1.0],
    });
    let v51 = legacy::encode_v51_for_test(historical.clone());
    assert_eq!(&v51[..8], b"MSCENE51");
    assert_eq!(decode_scene_bin(&v51).unwrap(), historical);
    let text = ron::to_string(&document).unwrap();
    for restored in [decode_scene_bin(&archive).unwrap(), decode_scene_ron(&text).unwrap()] {
        let mut copy = World::new();
        let ids = try_restore_scene_snapshot(&mut copy, &restored).unwrap();
        assert_eq!(copy.get::<AreaDirectionalForce2D>(ids[&probe::TARGET_ID]), Some(&normalized));
    }
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Copied force".into(), entities: document.entities.clone() };
    let row = prefab.entities.iter_mut().find(|row| row.stable_id == probe::TARGET_ID).unwrap();
    row.area_directional_force_2d = Some(raw);
    let mut copy = World::new();
    let ids = instantiate_prefab_with_map(&mut copy, &prefab, Vec3::ZERO, &[]);
    assert_eq!(copy.get::<AreaDirectionalForce2D>(ids[&probe::TARGET_ID]), Some(&normalized));

    let mut noncanonical = document;
    let row = noncanonical.entities.iter_mut().find(|row| row.stable_id == probe::TARGET_ID).unwrap();
    row.area_directional_force_2d = Some(AreaDirectionalForce2D { direction_degrees: f32::NAN, force_newtons: f32::INFINITY, ..raw });
    let canonical = decode_scene_bin(&encode_scene_bin(&noncanonical).unwrap()).unwrap();
    assert_eq!(canonical.entities.iter().find(|row| row.stable_id == probe::TARGET_ID).unwrap().area_directional_force_2d,
        Some(AreaDirectionalForce2D { direction_degrees: 0.0, force_newtons: 0.0, ..raw }));
    log.apply(&mut world, op(None)).unwrap();
    assert!(world.get::<AreaDirectionalForce2D>(target).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AreaDirectionalForce2D>(target), Some(&normalized));
}

#[test]
fn area_force_prefab_inheritance_and_disabled_override_survive_reopen() {
    let scene = decode_scene_ron(FIXTURE).unwrap();
    let region = scene.entities.into_iter().find(|row| row.stable_id == probe::AREA_ID).unwrap();
    let enabled = region.area_directional_force_2d.unwrap();
    let disabled = AreaDirectionalForce2D { enabled: false, ..enabled };
    let mut world = World::new();
    let spawn = |world: &mut World, name: &str, force| {
        let row = EntityRecord { area_directional_force_2d: Some(force), ..region.clone() };
        let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: name.into(), entities: vec![row] };
        let source = PrefabSourceRef { guid: None, path: format!("assets/{name}.prefab.ron") };
        instantiate_linked_prefab(world, &prefab, source, Vec3::ZERO).unwrap()[0]
    };
    let inherited = spawn(&mut world, "Disabled", disabled);
    let overridden = spawn(&mut world, "Enabled", enabled);
    assert_eq!(world.get::<AreaDirectionalForce2D>(inherited), Some(&disabled));
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Disable area force".into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: overridden.to_bits(), component: Box::new(CanvasComponentEdit::AreaDirectionalForce2D(Some(disabled))),
    }] }).unwrap();
    let id = |entity| world.get::<SceneRecordId>(entity).unwrap().0;
    let (inherited, overridden) = (id(inherited), id(overridden));
    let document = capture_scene_document(&mut world, "Prefab archive");
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    for mut reopened in [decode_scene_ron(&ron::to_string(&document).unwrap()).unwrap(), decode_scene_bin(&encode_scene_bin(&document).unwrap()).unwrap()] {
        let report = crate::prefab_diff::reconcile_scene_prefabs(&mut reopened, &mut registry).unwrap();
        assert_eq!(report.resolved_instances, 2);
        assert!(!report.has_effective_change && !report.has_link_change);
        for (stable_id, expected_overrides) in [(inherited, &[][..]), (overridden, &["area_directional_force_2d.enabled"][..])] {
            let row = reopened.entities.iter().find(|row| row.stable_id == stable_id).unwrap();
            assert_eq!(row.area_directional_force_2d, Some(disabled));
            let link = row.prefab_link.as_ref().unwrap();
            assert_eq!(link.source_entity_id, probe::AREA_ID);
            assert_eq!(link.overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), expected_overrides);
        }
    }
}

#[test]
fn area_force_shared_fixed_step_fixture() {
    struct Host(App);
    impl probe::ProbeHost for Host {
        fn reset(&mut self, _: &Path, scene: &SceneAsset) -> Result<(), String> {
            try_restore_scene_snapshot(&mut self.0.world, scene).map_err(|error| error.to_string())?;
            sync_bodies_and_colliders_2d(&mut self.0.world);
            Ok(())
        }
        fn app(&mut self) -> &mut App { &mut self.0 }
    }
    let mut host = Host(App::new());
    host.0.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(probe::FIXTURE_PROJECT);
    let report = probe::run_with_loader(&mut host, &project, |path| crate::load_scene_ron(path).map_err(|e| e.to_string())).unwrap();
    probe::validate(&report).unwrap();
}
