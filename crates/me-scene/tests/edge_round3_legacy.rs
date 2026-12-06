use me_scene::{load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron, PrefabAsset};
use std::path::PathBuf;

#[test]
fn edge_round3_legacy_fixture_roundtrip() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edge-collider-round3");
    let source = load_scene_ron(&root.join("legacy-source.mscene.ron")).unwrap();
    let ron = root.join("legacy61.mscene.ron");
    let bin = root.join("legacy61.mscene.bin");
    if std::env::var_os("EDGE_WRITE_BASELINE").is_some() {
        save_scene_ron(&ron, &source).unwrap();
        save_scene_bin(&bin, &source).unwrap();
    }
    assert_eq!(&std::fs::read(&bin).unwrap()[..8], b"MSCENE61");
    let from_ron = load_scene_ron(&ron).unwrap();
    let from_bin = load_scene_bin(&bin).unwrap();
    assert_eq!(source, from_ron);
    assert_eq!(source, from_bin);
    assert_eq!(source.entities.len(), 5);
    assert!(source.entities[0].prefab_link.is_some());
    for (i, entity) in source.entities.iter().enumerate() {
        assert_eq!(entity.translation, [i as f32 * 4.0, 0.0, 0.0]);
        assert!(entity.collider_2d.is_some());
    }
    let prefab: PrefabAsset = ron::from_str(&std::fs::read_to_string(root.join("legacy.prefab.ron")).unwrap()).unwrap();
    assert_eq!(prefab.entities[0].stable_id, 91);
    let variant = me_scene::prefab_variant::PrefabVariantDocument::from_ron(&std::fs::read_to_string(root.join("legacy-variant.prefab.ron")).unwrap()).unwrap();
    let materialized = variant.materialize(&prefab).unwrap().template;
    let collider = materialized.entities[0].collider_2d.as_ref().unwrap();
    assert_eq!(collider.offset, [-0.125, 0.5]);
    assert_eq!(collider.shape, me_physics::ColliderShape2D::Ball { radius: 0.5 });
}
