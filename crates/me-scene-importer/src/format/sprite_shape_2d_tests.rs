use super::*;
use crate::transaction::{SceneOp, TransactionBatch, TransactionLog};
use me_base::spline_shape_2d::{SplineControlPoint2D, SplineTangentMode};
use me_render::{EdgeUvMode, LightMode2D};

const LEGACY_ENTITIES: &str = r#"[
    (stable_id: 11, name: "Root", tag: "Untagged", parent_id: None, translation: (1.0, 2.0, 3.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
    (stable_id: 12, name: "Child", tag: "Untagged", parent_id: Some(11), sibling_index: 1, translation: (3.0, 2.0, 1.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 2.0, 1.0)),
]"#;

fn legacy_scene_ron() -> String {
    format!("(schema_version: 72, name: \"Legacy\", entities: {LEGACY_ENTITIES})\n")
}

fn authored_shape() -> SerializedSpriteShape2D {
    SerializedSpriteShape2D {
        enabled: false,
        control_points: vec![
            SplineControlPoint2D { position: [-3.0, -1.0], mode: SplineTangentMode::Continuous, left_tangent: [-0.5, 0.5], right_tangent: [0.5, -0.5], edge_scale: 0.5 },
            SplineControlPoint2D { position: [3.0, -1.0], mode: SplineTangentMode::Broken, left_tangent: [-1.0, 0.0], right_tangent: [0.0, 1.0], edge_scale: 2.0 },
            SplineControlPoint2D { position: [0.0, 2.0], mode: SplineTangentMode::Linear, left_tangent: [0.0, 0.0], right_tangent: [0.0, 0.0], edge_scale: 1.0 },
        ],
        spline_detail_tolerance: 0.125,
        fill_enabled: false,
        fill_sprite_guid: Some(me_base::AssetGuid([1; 16])),
        fill_sprite_path: "Sprites/fill.png".into(),
        fill_sprite_slice_id: 15,
        fill_color: [0.125, 0.25, 0.5, 0.75],
        fill_pixels_per_unit_scale: 2.0,
        fill_uv_offset: [-0.25, 0.5],
        edge_enabled: false,
        edge_sprite_guid: Some(me_base::AssetGuid([2; 16])),
        edge_sprite_path: "Sprites/edge.png".into(),
        edge_sprite_slice_id: 37,
        edge_color: [0.75, 0.5, 0.25, 0.125],
        edge_width: 0.5,
        edge_offset: -0.125,
        edge_uv_mode: EdgeUvMode::ContinuousArcLength,
        miter_limit: 3.0,
        sorting_layer: "Terrain".into(),
        order_in_layer: -4,
        light_mode: LightMode2D::Unlit,
        ..Default::default()
    }
}

#[test]
fn legacy_ron_without_sprite_shape_preserves_scene_bytes_and_prefab_fields() {
    let old_text = legacy_scene_ron();
    let scene = decode_scene_ron(&old_text).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|row| row.sprite_shape_2d.is_none()));

    let path = std::env::temp_dir().join(format!("me-scene-shape-v72-{}.mscene.ron", std::process::id()));
    std::fs::write(&path, &old_text).unwrap();
    let saved = save_scene_ron(&path, &scene);
    let saved_bytes = std::fs::read(&path);
    let mut changed = scene.clone();
    changed.entities[0].sprite_shape_2d = Some(authored_shape());
    let updated = prepare_scene_ron_save(&path, &changed);
    std::fs::remove_file(&path).unwrap();
    saved.unwrap();
    assert_eq!(saved_bytes.unwrap(), old_text.as_bytes());
    let updated = updated.unwrap().expect("a shape edit must be written");
    assert_eq!(decode_scene_ron(&updated).unwrap(), changed);

    let prefab: PrefabAsset = ron::from_str(&old_text).unwrap();
    assert!(prefab.entities.iter().all(|row| row.sprite_shape_2d.is_none()));
    let pretty = ron::ser::to_string_pretty(&prefab, ron::ser::PrettyConfig::default()).unwrap();
    assert!(!pretty.contains("sprite_shape_2d"));
    assert_eq!(ron::from_str::<PrefabAsset>(&pretty).unwrap(), prefab);
}

#[test]
fn legacy_mscene72_matches_the_previous_production_writer() {
    let source = include_str!("../../../me-scene/src/format/fixtures/sprite_shape_legacy_v72_source.mscene.ron");
    let expected = scene_for_save(&decode_scene_ron(source).unwrap()).unwrap().into_owned();
    let archive = include_bytes!("../../../me-scene/src/format/fixtures/sprite_shape_legacy_v72.mscene.bin");
    assert!(archive.starts_with(b"MSCENE72"));
    let upgraded = decode_scene_bin(archive).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(upgraded.entities.iter().all(|row| row.sprite_shape_2d.is_none()));
    assert_eq!(upgraded, expected);
}

#[test]
fn legacy_mscene72_preserves_all_authored_values() {
    let mut scene = decode_scene_ron(&legacy_scene_ron()).unwrap();
    scene.entities[0].sprite = Some(SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() });
    scene.entities[0].particle_system_2d = Some(SerializedParticleSystem2D { prewarm: true, ..Default::default() });
    scene.entities[0].constant_force_2d = Some(ConstantForce2D { world_force: [2.0, -3.0], ..Default::default() });
    scene.entities[1].relative_joint_2d = Some(SerializedRelativeJoint2D { linear_offset: [2.0, 3.0], ..Default::default() });
    scene.entities[1].active = false;
    let scene = scene_for_save(&scene).unwrap().into_owned();

    let archive = legacy::encode_sprite_shape_legacy_fixture(scene.clone());
    assert!(archive.starts_with(b"MSCENE72"));
    let upgraded = decode_scene_bin(&archive).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(upgraded.entities.iter().all(|row| row.sprite_shape_2d.is_none()));
    assert_eq!(upgraded, scene);
}

#[test]
fn sprite_shape_ron_rkyv_and_entity_lifecycle_roundtrip() {
    let shape = authored_shape();
    let mut scene = decode_scene_ron(&legacy_scene_ron()).unwrap();
    scene.entities[0].sprite_shape_2d = Some(shape.clone());
    let ron = ron::ser::to_string_pretty(&scene, ron::ser::PrettyConfig::default()).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bin).unwrap(), scene);

    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &scene);
    let root = entities[&11];
    assert_eq!(world.get::<SerializedSpriteShape2D>(root), Some(&shape));
    assert!(world.get::<SerializedSpriteShape2D>(entities[&12]).is_none());
    let snapshot = capture_scene_snapshot(&mut world, "Snapshot");
    assert!(snapshot.entities.iter().any(|row| row.sprite_shape_2d.as_ref() == Some(&shape)));

    let mut history = TransactionLog::new(4);
    history.apply(&mut world, TransactionBatch { label: "Delete shape".into(), ops: vec![SceneOp::Despawn { entity_bits: root.to_bits() }] }).unwrap();
    assert!(world.get::<SerializedSpriteShape2D>(root).is_none());
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    assert_eq!(world.get::<SerializedSpriteShape2D>(restored[0]), Some(&shape));

    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let prefab = crate::upgrade_prefab(prefab).unwrap();
    let instances = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(world.get::<SerializedSpriteShape2D>(instances[&11]), Some(&shape));
    assert!(world.get::<SerializedSpriteShape2D>(instances[&12]).is_none());
}
