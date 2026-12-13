use super::{AssetGuid, Collider2D, PhysicsMaterial2DPaths, TilemapCollider2D};
use crate::format::{
    SCENE_SCHEMA_VERSION, capture_scene_snapshot, decode_scene_bin, decode_scene_ron,
    encode_scene_bin, read_binary_scene_preview, restore_scene_snapshot, scene_for_save,
};
use me_ecs::{LocalTransform, World};
use me_physics::ColliderShape2D;

#[test]
fn both_bindings_survive_ron_binary_preview_and_world_restore() {
    let mut world = World::new();
    let collider = Collider2D {
        shape: ColliderShape2D::Polygon { vertices: vec![[0., 0.], [1., 0.], [0., 1.]] },
        friction: 1.625,
        material: Some(AssetGuid([0x23; 16])),
        ..Default::default()
    };
    let tilemap = TilemapCollider2D {
        restitution: 0.875,
        material: Some(AssetGuid([0x45; 16])),
        ..Default::default()
    };
    let hints = PhysicsMaterial2DPaths {
        collider: "assets/ice.pmat2d.ron".into(),
        tilemap: "assets/missing.pmat2d.ron".into(),
    };
    let owner = world.spawn((LocalTransform::IDENTITY, collider.clone(), tilemap, hints.clone())).id();
    let scene = capture_scene_snapshot(&mut world, "Both");
    let row = &scene.entities[0];
    assert_eq!(row.collider_2d_material_path, hints.collider);
    assert_eq!(row.tilemap_collider_2d_material_path, hints.tilemap);
    let text = ron::to_string(&scene).unwrap();
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(crate::format::SCENE_BIN_MAGIC));
    let mut misaligned = vec![0];
    misaligned.extend_from_slice(&bytes);
    let preview = read_binary_scene_preview(&misaligned[1..], 1, || false).unwrap();
    assert_eq!(preview[0].stable_id, owner.to_bits());
    for loaded in [decode_scene_bin(&misaligned[1..]).unwrap(), decode_scene_ron(&text).unwrap()] {
        assert_eq!(loaded, scene);
        let mut restored = World::new();
        let entity = restore_scene_snapshot(&mut restored, &loaded)[&owner.to_bits()];
        assert_eq!(restored.get::<Collider2D>(entity), Some(&collider));
        assert_eq!(restored.get::<TilemapCollider2D>(entity), Some(&tilemap));
        assert_eq!(restored.get::<PhysicsMaterial2DPaths>(entity), Some(&hints));
    }
}

#[test]
fn empty_or_orphan_hints_are_omitted_but_path_only_binding_survives() {
    let mut world = World::new();
    let owner = world.spawn((LocalTransform::IDENTITY, Collider2D::default(), TilemapCollider2D::default())).id();
    let mut scene = capture_scene_snapshot(&mut world, "Inline");
    let text = ron::to_string(&scene).unwrap();
    assert!(!text.contains("material_path"));
    assert!(!text.contains("material:"));
    assert_eq!(decode_scene_ron(&text).unwrap(), scene);
    let row = &mut scene.entities[0];
    row.collider_2d.as_mut().unwrap().material = Some(AssetGuid::ZERO);
    row.tilemap_collider_2d = None;
    row.tilemap_collider_2d_material_path = "assets/orphan.pmat2d.ron".into();
    let canonical = scene_for_save(&scene).unwrap();
    assert!(canonical.entities[0].tilemap_collider_2d_material_path.is_empty());
    assert!(canonical.entities[0].collider_2d.as_ref().unwrap().material.is_none());
    let mut restored = World::new();
    let id = restore_scene_snapshot(&mut restored, &canonical)[&owner.to_bits()];
    assert!(restored.get::<PhysicsMaterial2DPaths>(id).is_none());

    let path = "assets/first-bind.pmat2d.ron";
    scene.entities[0].collider_2d_material_path = path.into();
    let loaded = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    let row = &loaded.entities[0];
    assert!(row.collider_2d.as_ref().unwrap().material.is_none());
    assert_eq!(row.collider_2d_material_path, path);
    let id = restore_scene_snapshot(&mut restored, &loaded)[&owner.to_bits()];
    let hints = restored.get::<PhysicsMaterial2DPaths>(id).unwrap();
    assert_eq!(hints.collider, path);
    assert!(hints.tilemap.is_empty());
    restored.entity_mut(id).remove::<Collider2D>();
    let detached = capture_scene_snapshot(&mut restored, "Detached");
    assert!(detached.entities[0].collider_2d_material_path.is_empty());
}

#[test]
fn frozen_binary_fixtures_upgrade_without_inventing_bindings() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for version in [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14] {
        let bytes = std::fs::read(dir.join(format!("legacy-v{version}.bin"))).unwrap();
        let upgraded = decode_scene_bin(&bytes).unwrap();
        assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
        for row in &upgraded.entities {
            assert!(row.canvas_renderer.is_none());
            assert!(row.collider_2d.as_ref().is_none_or(|c| c.material.is_none()));
            assert!(row.tilemap_collider_2d.is_none_or(|c| c.material.is_none()));
            assert!(row.collider_2d_material_path.is_empty());
            assert!(row.tilemap_collider_2d_material_path.is_empty());
        }
    }
}
