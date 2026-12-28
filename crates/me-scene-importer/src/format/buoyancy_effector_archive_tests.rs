use super::*;
use crate::{CanvasComponentEdit, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SceneOp, TransactionBatch, TransactionLog, instantiate_linked_prefab};
use me_asset::{AssetMeta, ImporterKind};

const OLD_RON: &str = include_str!("../../../me-scene/src/format/fixtures/buoyancy_effector_legacy.mscene.ron");
// Production Windows Cook output for RJ-03-offset from frozen candidate d71eb17.
const OLD_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/buoyancy_effector_v72.mscene.bin");
const AUTHORED: BuoyancyEffector2D = BuoyancyEffector2D { enabled: true, surface_offset: -0.25, density: 2.0, linear_drag: 4.0, angular_drag: 8.0, affected_layers: 1 << 2 };

fn source_scene() -> SceneAsset {
    let mut scene = decode_scene_ron(OLD_RON).unwrap();
    scene.entities.truncate(1);
    let row = &mut scene.entities[0];
    row.stable_id = 41;
    row.translation = [0.0, 0.25, 0.0];
    row.relative_joint_2d = None;
    row.rigid_body_2d = None;
    row.collider_2d = None;
    scene
}

fn batch(label: &str, op: SceneOp) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops: vec![op] }
}

fn edit(entity: Entity, value: Option<BuoyancyEffector2D>) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::BuoyancyEffector2D(value)) }
}

#[test]
fn frozen_v72_and_legacy_ron_keep_component_absent() {
    assert!(OLD_BIN.starts_with(b"MSCENE72"));
    let ron_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/buoyancy_effector_legacy.mscene.ron");
    let bin_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/buoyancy_effector_v72.mscene.bin");
    let decoded = load_scene_bin(&bin_path).unwrap();
    assert_eq!(decoded, load_scene_ron(&ron_path).unwrap());
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(decoded.entities[0].stable_id, 1);
    assert_eq!(decoded.entities[0].relative_joint_2d.unwrap().linear_offset, [1.0, 3.0]);
    assert!(decoded.entities.iter().all(|row| row.buoyancy_effector_2d.is_none()));
    assert_eq!(std::fs::read(&bin_path).unwrap(), OLD_BIN);
    assert_eq!(std::fs::read_to_string(&ron_path).unwrap(), OLD_RON);
    let text = prepare_scene_ron_save(Path::new("Upgraded.mscene.ron"), &decoded).unwrap().unwrap();
    assert!(!text.contains("buoyancy_effector_2d"));
    let bin = encode_scene_bin(&decoded).unwrap();
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bin).unwrap(), decode_scene_ron(&text).unwrap());
}

#[test]
fn mscene78_keeps_buoyancy_navigation_camera_sprites_and_particle_limit_on_the_same_entity() {
    let mut scene = source_scene();
    let shape = SerializedSpriteShape2D::default();
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let follow = SerializedCameraFollow2D { bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[0.0, 0.0], [0.0, 4.0], [4.0, 0.0]], ..Default::default() };
    let sprite = SpriteRenderer { draw_mode: me_base::SpriteDrawMode::Tiled, tile_mode: me_base::SpriteTileMode::Adaptive,
        adaptive_threshold: 0.25, ..Default::default() };
    let mut particle = SerializedParticleSystem2D::default();
    particle.limit_velocity.enabled = true;
    particle.limit_velocity.speed_limit = 4.0;
    scene.entities[0].sprite = Some(sprite.clone());
    scene.entities[0].sprite_shape_2d = Some(shape.clone());
    scene.entities[0].buoyancy_effector_2d = Some(AUTHORED);
    scene.entities[0].navmesh_link_3d = Some(link);
    scene.entities[0].camera_follow_2d = Some(follow.clone());
    scene.entities[0].particle_system_2d = Some(particle.clone());
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(SCENE_BIN_MAGIC));
    let decoded = decode_scene_bin(&bytes).unwrap();
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(decoded.entities[0].sprite, Some(sprite));
    assert_eq!(decoded.entities[0].sprite_shape_2d, Some(shape));
    assert_eq!(decoded.entities[0].buoyancy_effector_2d, Some(AUTHORED));
    assert_eq!(decoded.entities[0].navmesh_link_3d, Some(link));
    assert_eq!(decoded.entities[0].camera_follow_2d, Some(follow));
    assert_eq!(decoded.entities[0].particle_system_2d, Some(particle));
}

#[test]
fn ron_and_bin_keep_presence_defaults_and_normalized_author_values() {
    let raw = BuoyancyEffector2D { enabled: false, surface_offset: -0.0, density: -2.0, linear_drag: f32::NAN, angular_drag: f32::INFINITY, affected_layers: 0 };
    let normalized = BuoyancyEffector2D { enabled: false, surface_offset: 0.0, density: 0.0, linear_drag: 0.0, angular_drag: 0.0, affected_layers: 0 };
    for (author, canonical) in [(None, None), (Some(AUTHORED), Some(AUTHORED)), (Some(BuoyancyEffector2D { enabled: false, ..AUTHORED }), Some(BuoyancyEffector2D { enabled: false, ..AUTHORED })),
        (Some(BuoyancyEffector2D::default()), Some(BuoyancyEffector2D::default())), (Some(raw), Some(normalized))] {
        let mut scene = source_scene();
        scene.entities[0].buoyancy_effector_2d = author;
        let text = prepare_scene_ron_save(Path::new("Liquid.mscene.ron"), &scene).unwrap().unwrap();
        assert_eq!(text.contains("buoyancy_effector_2d"), author.is_some());
        for loaded in [decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), decode_scene_ron(&text).unwrap(), decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap()] {
            let row = &loaded.entities[0];
            assert_eq!(row.stable_id, 41);
            assert_eq!(row.translation[1], 0.25);
            assert_eq!(row.buoyancy_effector_2d, canonical);
            assert!(row.buoyancy_effector_2d.is_none_or(BuoyancyEffector2D::is_normalized));
        }
    }

    for (field, expected) in [("None", None), ("Some(())", Some(BuoyancyEffector2D::default())), ("Some((enabled:false))", Some(BuoyancyEffector2D { enabled: false, ..Default::default() }))] {
        let text = format!("(schema_version:{SCENE_SCHEMA_VERSION},name:\"Defaults\",entities:[(stable_id:41,name:\"Liquid\",tag:\"\",parent_id:None,translation:(0.,0.25,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),buoyancy_effector_2d:{field})])");
        assert_eq!(decode_scene_ron(&text).unwrap().entities[0].buoyancy_effector_2d, expected);
    }
}

#[test]
fn author_transaction_restores_component_fields_and_presence() {
    let mut world = World::new();
    let entity = try_restore_scene_snapshot(&mut world, &source_scene()).unwrap()[&41];
    let mut history = TransactionLog::default();
    let disabled = BuoyancyEffector2D { enabled: false, ..AUTHORED };
    for (label, value) in [("Add", Some(BuoyancyEffector2D::default())), ("Edit", Some(AUTHORED)), ("Disable", Some(disabled)), ("Remove", None)] {
        history.apply(&mut world, batch(label, edit(entity, value))).unwrap();
        assert_eq!(capture_scene_document(&mut world, "Liquid").entities[0].buoyancy_effector_2d, value);
    }
    history.apply(&mut world, batch("Remove again", edit(entity, None))).unwrap();
    assert_eq!(history.undo_len(), 4);
    for (label, before) in [("Remove", Some(disabled)), ("Disable", Some(AUTHORED)), ("Edit", Some(BuoyancyEffector2D::default())), ("Add", None)] {
        assert_eq!(history.undo(&mut world).unwrap(), label);
        assert_eq!(world.get::<BuoyancyEffector2D>(entity).copied(), before);
    }
    for (label, after) in [("Add", Some(BuoyancyEffector2D::default())), ("Edit", Some(AUTHORED)), ("Disable", Some(disabled)), ("Remove", None)] {
        assert_eq!(history.redo(&mut world).unwrap(), label);
        assert_eq!(world.get::<BuoyancyEffector2D>(entity).copied(), after);
    }
    assert_eq!(history.undo(&mut world).unwrap(), "Remove");
    let snapshot = capture_scene_snapshot(&mut world, "Play");
    try_restore_scene_snapshot(&mut world, &snapshot).unwrap();
    let restored = capture_scene_document(&mut world, "Stop");
    assert_eq!(restored.entities[0].stable_id, 41);
    assert_eq!(restored.entities[0].buoyancy_effector_2d, Some(disabled));
}

#[test]
fn prefab_override_and_revert_use_the_same_author_component() {
    let artifact_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_30de43f9");
    std::fs::create_dir_all(&artifact_dir).unwrap();
    let stage = me_project::StagingDir::new(&artifact_dir).unwrap();
    let path = "assets/Liquid.prefab.ron";
    std::fs::create_dir_all(stage.path().join("assets")).unwrap();
    let mut row = source_scene().entities.remove(0);
    row.buoyancy_effector_2d = Some(AUTHORED);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Liquid".into(), entities: vec![row] };
    let file = stage.path().join(path);
    std::fs::write(&file, ron::to_string(&prefab).unwrap()).unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::Prefab);
    meta.write(&file).unwrap();
    let source = PrefabSourceRef { guid: Some(meta.guid), path: path.into() };
    let mut registry = PrefabSourceRegistry::scan(stage.path()).unwrap();
    registry.register(&source);
    let mut world = World::new();
    world.insert_resource(registry);
    let instance = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap()[0];
    let mut history = TransactionLog::default();
    let disabled = BuoyancyEffector2D { enabled: false, ..AUTHORED };
    history.apply(&mut world, batch("Disable", edit(instance, Some(disabled)))).unwrap();
    let field = "buoyancy_effector_2d.enabled";
    assert_eq!(world.get::<PrefabInstanceNode>(instance).unwrap().overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), [field]);
    let persisted = capture_scene_document(&mut world, "Override");
    let persisted = decode_scene_bin(&encode_scene_bin(&persisted).unwrap()).unwrap();
    assert_eq!(persisted.entities[0].buoyancy_effector_2d, Some(disabled));
    assert!(persisted.entities[0].prefab_link.as_ref().unwrap().overridden_fields.contains(field));

    history.apply(&mut world, batch("Revert", SceneOp::RevertPrefabField { entity_bits: instance.to_bits(), field_key: field.into() })).unwrap();
    assert_eq!(world.get::<BuoyancyEffector2D>(instance), Some(&AUTHORED));
    assert!(world.get::<PrefabInstanceNode>(instance).unwrap().overridden_fields.is_empty());
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<BuoyancyEffector2D>(instance), Some(&disabled));
}
