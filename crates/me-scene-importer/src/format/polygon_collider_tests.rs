use super::*;
use crate::prefab_variant::PrefabVariantDocument;
use crate::{TransactionBatch, TransactionLog, prefab_diff::{PrefabFieldId, read_prefab_field}, upgrade_prefab};
use me_app::App;
use me_base::Vec2;
use me_physics::{ColliderShape2D, PhysicsPlugin, QueryFilter2D, sync_bodies_and_colliders_2d};

const PC08_RON: &str = include_str!("../../../me-scene/tests/fixtures/polygon-collider-pc08-v33.mscene.ron");
const PC08_BIN: &[u8] = include_bytes!("../../../me-scene/tests/fixtures/polygon-collider-pc08-v33.mscene.bin");
const FIELDS_RON: &str = include_str!("../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.ron");
const FIELDS_BIN: &[u8] = include_bytes!("../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.bin");

fn legacy_shapes() -> [ColliderShape2D; 4] {
    [
        ColliderShape2D::Cuboid { half_extents: [0.5, 0.5] },
        ColliderShape2D::Ball { radius: 0.5 },
        ColliderShape2D::CapsuleX { half_height: 0.5, radius: 0.5 },
        ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 },
    ]
}

fn assert_pc08_queries(scene: &SceneAsset) {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let entities = restore_scene_snapshot(&mut app.world, scene);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    for (i, (row, (shape, toi))) in scene.entities.iter().zip(legacy_shapes().into_iter().zip([2.5, 2.5, 2.5, 2.0])).enumerate() {
        let collider = app.world.get::<Collider2D>(entities[&row.stable_id]).unwrap();
        assert_eq!(Some(collider), row.collider_2d.as_ref());
        assert_eq!(collider.shape, shape);
        assert_eq!(collider.offset, [0.0; 2]);
        let x = i as f32 * 4.0;
        assert_eq!(row.translation, [x, 0.0, 0.0]);
        let hit = physics.raycast(Vec2::new(x, 3.0), Vec2::NEG_Y, 4.0, true, QueryFilter2D::default()).unwrap();
        assert_eq!(hit.entity, entities[&row.stable_id]);
        assert!((hit.toi - toi).abs() <= 1e-4, "{shape:?}: expected {toi}, got {}", hit.toi);
    }
}

#[test]
fn polygon_collider_legacy_pc08_reads_original_mscene33_and_resaves() {
    assert_eq!(&PC08_BIN[..8], b"MSCENE33");
    let old_ron = decode_scene_ron(PC08_RON).unwrap();
    let old_bin = binary::decode_scene_bin(PC08_BIN).unwrap();
    assert_eq!(old_bin, old_ron);
    assert_eq!(old_bin.entities.len(), 4);
    assert_eq!(old_bin.schema_version, SCENE_SCHEMA_VERSION);
    let resaved = encode_scene_bin(&old_bin).unwrap();
    assert!(resaved.starts_with(binary::SCENE_BIN_MAGIC));
    let current_bin = binary::decode_scene_bin(&resaved).unwrap();
    let current_ron = decode_scene_ron(&ron::to_string(&old_ron).unwrap()).unwrap();
    assert_eq!(current_bin, old_bin);
    assert_eq!(current_ron, old_ron);
    for scene in [old_ron, old_bin, current_bin, current_ron] { assert_pc08_queries(&scene); }
}

#[test]
fn polygon_collider_legacy_fields_and_prefab_overrides_keep_values() {
    assert_eq!(&FIELDS_BIN[..8], b"MSCENE33");
    let scene = binary::decode_scene_bin(FIELDS_BIN).unwrap();
    assert_eq!(scene, decode_scene_ron(FIELDS_RON).unwrap());
    assert_eq!(scene.entities.len(), 4);
    let offsets = [[0.125, -0.25], [-0.125, 0.5], [0.375, -0.5], [-0.75, 0.25]];
    for (i, (row, shape)) in scene.entities.iter().zip(legacy_shapes()).enumerate() {
        let expected = Collider2D {
            enabled: i % 2 == 0, shape, offset: offsets[i],
            friction: [0.125, 0.25, 0.375, 0.5][i], restitution: [0.0, 0.125, 0.25, 0.375][i], density: [0.5, 0.75, 1.25, 1.5][i],
            is_sensor: i % 2 == 0, collision_mask: [1, 5, 1 << 31, u32::MAX][i], material: None,
        };
        assert_eq!(row.collider_2d.as_ref(), Some(&expected));
    }
    let link = scene.entities[0].prefab_link.as_ref().unwrap();
    assert_eq!((link.instance_root_id, link.source_entity_id), (1, 91));
    assert_eq!(link.overridden_fields, std::collections::BTreeSet::from(["@components-before-95.33".to_owned(), "collider_2d.offset".to_owned(), "collider_2d.shape".to_owned()]));
    assert_eq!(binary::decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);

    let prefab: PrefabAsset = ron::from_str(r#"(
        schema_version: 33, name: "Collider base",
        entities: [(
            stable_id: 1, name: "Box", tag: "", parent_id: None, sibling_index: 0,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            collider_2d: Some((enabled: true, shape: Cuboid(half_extents: (0.5, 0.5)), offset: (0.125, -0.25),
                friction: 0.125, restitution: 0.0, density: 0.5, is_sensor: true, collision_mask: 1)),
        )],
    )"#).unwrap();
    let base = upgrade_prefab(prefab.clone()).unwrap();
    assert_eq!(base.entities[0].collider_2d, scene.entities[0].collider_2d);
    let variant = PrefabVariantDocument::from_ron(r#"(
        schema_version: 33, name: "Collider override", base: (path: "assets/physics-2d/PC08.prefab.ron"),
        patches: [(source_entity_id: 1, fields: [
            (key: "collider_2d", op: Set((enabled: false, shape: Ball(radius: 0.5), offset: (-0.125, 0.5),
                friction: 0.25, restitution: 0.125, density: 0.75, is_sensor: false, collision_mask: 5))),
            (key: "collider_2d.shape", op: Set(CapsuleX(half_height: 0.5, radius: 0.5))),
        ])],
    )"#).unwrap();
    let mut expected = scene.entities[1].collider_2d.clone().unwrap();
    expected.shape = legacy_shapes()[2].clone();
    let template = variant.materialize(&prefab).unwrap().template;
    assert_eq!(template.entities[0].collider_2d.as_ref(), Some(&expected));
    let key: PrefabFieldId = "collider_2d".parse().unwrap();
    assert_eq!(read_prefab_field(&template.entities[0], &key).unwrap().unwrap().decode::<Collider2D>().unwrap(), expected);
    let mut world = World::new();
    let map = instantiate_prefab_with_map(&mut world, &template, Vec3::ZERO, &[]);
    assert_eq!(world.get::<Collider2D>(map[&1]), Some(&expected));
}

#[test]
fn polygon_collider_legacy_and_current_reject_unknown_and_truncated_archives() {
    let current = encode_scene_bin(&decode_scene_ron(PC08_RON).unwrap()).unwrap();
    for bytes in [PC08_BIN, current.as_slice()] {
        for truncated in [&bytes[..8], &bytes[..bytes.len() / 2]] {
            assert!(matches!(binary::decode_scene_bin(truncated), Err(SceneFormatError::Binary(_))));
        }
    }
    let mut unknown = PC08_BIN.to_vec();
    unknown[..8].copy_from_slice(b"MSCENEXX");
    assert!(matches!(binary::decode_scene_bin(&unknown), Err(SceneFormatError::Binary(reason)) if reason.contains("unknown MSCENE")));
    let unknown = PC08_RON.replacen("schema_version: 33", "schema_version: 999", 1);
    assert!(matches!(decode_scene_ron(&unknown), Err(SceneFormatError::UnsupportedVersion(999))));
}

#[test]
fn polygon_collider_current_ron_and_bin_preserve_order_and_invalid_geometry() {
    let text = PC08_RON.replacen("schema_version: 33", &format!("schema_version: {SCENE_SCHEMA_VERSION}"), 1)
        .replacen("Cuboid(half_extents: (0.5, 0.5))", "Polygon(vertices: [(4.0, 4.0), (4.0, -0.0), (0.0, 0.0), (0.0, 4.0)])", 1)
        .replacen("Ball(radius: 0.5)", "Polygon(vertices: [(0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)])", 1);
    let raw: SceneAsset = ron::from_str(&text).unwrap();
    let scene = decode_scene_ron(&text).unwrap();
    assert_eq!(scene, raw);
    assert!(scene.entities[0].collider_2d.as_ref().unwrap().shape.is_valid());
    assert!(!scene.entities[1].collider_2d.as_ref().unwrap().shape.is_valid());
    let prefab = upgrade_prefab(PrefabAsset { schema_version: scene.schema_version, name: "Invalid author outline".into(), entities: vec![scene.entities[1].clone()] }).unwrap();
    assert_eq!(prefab.entities[0].collider_2d, scene.entities[1].collider_2d);
    let current = encode_scene_bin(&scene).unwrap();
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &binary::decode_scene_bin(&current).unwrap());
    let resaved = capture_scene_document(&mut world, &scene.name);
    assert_eq!(resaved, scene);
    let reopened = decode_scene_ron(&ron::to_string(&resaved).unwrap()).unwrap();
    for i in 0..2 {
        assert_eq!(ron::to_string(&reopened.entities[i].collider_2d).unwrap(), ron::to_string(&raw.entities[i].collider_2d).unwrap());
    }

    let entity = entities[&2];
    let replacement = scene.entities[0].collider_2d.clone();
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Polygon repair".into(), ops: vec![crate::SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(crate::CanvasComponentEdit::Collider2D(replacement.clone())),
    }] }).unwrap();
    assert_eq!(world.get::<Collider2D>(entity), replacement.as_ref());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Collider2D>(entity), scene.entities[1].collider_2d.as_ref());
}
