use super::*;
use crate::{CanvasEdit, ContentFitMode, SceneOp, TransactionBatch, TransactionLog};

#[test]
fn mscene14_preserves_particles_and_defaults_missing_fitter() {
    // Written by the original f3926be MSCENE14 writer.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/legacy-v14.bin");
    assert!(std::fs::read(&fixture).unwrap().starts_with(b"MSCENE14"));
    let scene = load_scene_bin(&fixture).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities[0].content_size_fitter.is_none());
    let particle = scene.entities[0].particle_system_2d.as_ref().unwrap();
    assert_eq!(particle.shape, me_vfx::ParticleShape::Disk { inner_radius: 0.25, radius: 1.0 });
    assert_eq!(particle.seed, me_vfx::ParticleSeed::Fixed(7));
    assert_eq!(particle.light_mode, me_vfx::ParticleLightMode2D::Unlit);
    assert_eq!(particle.bursts, [me_vfx::ParticleBurst { time_seconds: 0.0, count: 2 }]);
    assert_eq!(particle.color_gradient.len(), 2);
    assert_eq!(particle.sprite_guid, Some(me_base::AssetGuid::from_bytes([23; 16])));
    assert_eq!(particle.sprite_slice_id, 23);

    let migrated = std::env::temp_dir().join(format!("mengine-v14-content-fit-{}.mscene.bin", std::process::id()));
    save_scene_bin(&migrated, &scene).unwrap();
    assert!(std::fs::read(&migrated).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&migrated).unwrap(), scene);
    std::fs::remove_file(migrated).unwrap();
}

#[test]
fn mscene15_preserves_fitter_and_particles_on_migration() {
    // Written by the f1f3444 writer from legacy-v14.bin with the fitter below.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let path = fixtures.join("fitter-particle-v15.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(b"MSCENE15"));
    let scene = load_scene_bin(&path).unwrap();
    let mut expected = load_scene_bin(&fixtures.join("legacy-v14.bin")).unwrap();
    expected.entities[0].content_size_fitter = Some(ContentSizeFitter {
        enabled: false, horizontal_fit: ContentFitMode::PreferredSize, vertical_fit: ContentFitMode::MinSize,
    });
    assert_eq!(scene, expected);

    let migrated = std::env::temp_dir().join(format!("mengine-v15-standard-controls-{}.mscene.bin", std::process::id()));
    save_scene_bin(&migrated, &scene).unwrap();
    assert!(std::fs::read(&migrated).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&migrated).unwrap(), expected);
    std::fs::remove_file(migrated).unwrap();

    let prefab = PrefabAsset { schema_version: 15, name: scene.name, entities: scene.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let mut world = World::new();
    let entity = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[])[0];
    assert_eq!(world.get::<ContentSizeFitter>(entity).copied(), expected.entities[0].content_size_fitter);
    assert_eq!(world.get::<SerializedParticleSystem2D>(entity), expected.entities[0].particle_system_2d.as_ref());
}

#[test]
fn fitter_round_trips_in_ron_binary_prefab_and_edit_snapshot() {
    let mut world = World::new();
    let authored = RectTransform { size_delta: [94.0, 300.0], anchored_position: [12.0, -9.0], ..Default::default() };
    let fitter = ContentSizeFitter { horizontal_fit: ContentFitMode::MinSize, vertical_fit: ContentFitMode::PreferredSize, ..Default::default() };
    let entity = world.spawn((authored, fitter)).id();
    let snapshot = capture_scene_snapshot(&mut world, "Content fit");
    assert_eq!(snapshot.entities[0].content_size_fitter, Some(fitter));

    let stem = format!("mengine-content-fit-{}", std::process::id());
    let text = std::env::temp_dir().join(format!("{stem}.mscene.ron"));
    let binary = std::env::temp_dir().join(format!("{stem}.mscene.bin"));
    save_scene_ron(&text, &snapshot).unwrap();
    save_scene_bin(&binary, &snapshot).unwrap();
    assert!(std::fs::read(&binary).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&text).unwrap(), snapshot);
    assert_eq!(load_scene_bin(&binary).unwrap(), snapshot);
    std::fs::remove_file(text).unwrap();
    std::fs::remove_file(binary).unwrap();
    assert_eq!(ron::from_str::<ContentSizeFitter>("()").unwrap(), ContentSizeFitter::default());

    world.entity_mut(entity).insert((RectTransform::default(), ContentSizeFitter { enabled: false, ..fitter }));
    let restored = restore_scene_snapshot(&mut world, &snapshot)[&entity.to_bits()];
    assert_eq!(world.get::<RectTransform>(restored), Some(&authored));
    assert_eq!(world.get::<ContentSizeFitter>(restored), Some(&fitter));

    let prefab = PrefabAsset { schema_version: snapshot.schema_version, name: snapshot.name, entities: snapshot.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let mut instance_world = World::new();
    let instance = instantiate_prefab(&mut instance_world, &prefab, Vec3::ZERO, &[])[0];
    assert_eq!(instance_world.get::<RectTransform>(instance), Some(&authored));
    assert_eq!(instance_world.get::<ContentSizeFitter>(instance), Some(&fitter));
}

#[test]
fn fitter_transaction_undo_redo_and_remove_preserve_authored_rect() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let mut log = TransactionLog::default();
    let fitter = ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() };
    let edit = |value| TransactionBatch { label: "Set Fitter".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasEdit::ContentSizeFitter(value)) },
    ] };
    log.apply(&mut world, edit(Some(fitter))).unwrap();
    assert!(world.get::<RectTransform>(entity).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RectTransform>(entity).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&fitter));

    let authored = RectTransform { size_delta: [75.0, 300.0], ..Default::default() };
    world.entity_mut(entity).insert(authored);
    let disabled = ContentSizeFitter { enabled: false, ..fitter };
    log.apply(&mut world, edit(Some(disabled))).unwrap();
    log.apply(&mut world, edit(None)).unwrap();
    assert!(world.get::<ContentSizeFitter>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&disabled));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&fitter));
    assert_eq!(world.get::<RectTransform>(entity), Some(&authored));
}
