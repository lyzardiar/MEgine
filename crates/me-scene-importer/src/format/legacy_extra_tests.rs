//! Legacy archive unit tests migrated out of `me-scene` non-format modules.

use super::{SCENE_SCHEMA_VERSION, decode_scene_bin, decode_scene_ron};

#[test]
fn raw_image_legacy_archive_has_no_raw_component() {
    let archive = include_bytes!("../../../../assets/canvas-image-gradient/assets/Legacy65.mscene.bin");
    let scene = decode_scene_bin(archive).unwrap();
    assert!(scene.entities.iter().any(|entity| entity.ui_image.is_some()));
    assert!(scene.entities.iter().all(|entity| entity.ui_raw_image.is_none()));
}

#[test]
fn frozen_binary_fixtures_upgrade_without_inventing_bindings() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    for version in [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14] {
        let bytes = std::fs::read(dir.join(format!("legacy-v{version}.bin"))).unwrap();
        let upgraded = decode_scene_bin(&bytes).unwrap();
        assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
        for row in &upgraded.entities {
            assert!(row.canvas_renderer.is_none());
            assert!(row.collider_2d.as_ref().is_none_or(|c| c.material.is_none()));
            assert!(row.tilemap_collider_2d.as_ref().is_none_or(|c| c.material.is_none()));
            assert!(row.collider_2d_material_path.is_empty());
            assert!(row.tilemap_collider_2d_material_path.is_empty());
        }
    }
}

#[test]
fn previous_ron_omits_absent_animation_components() {
    let old = r#"(schema_version:80,name:"Old",entities:[(stable_id:1,name:"Root",tag:"",parent_id:None,
        translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.))])"#;
    let scene = decode_scene_ron(old).unwrap();
    let text = ron::to_string(&scene).unwrap();
    assert!(!text.contains("timeline_player") && !text.contains("animator_controller") && !text.contains("collider_material_3d"));
}
