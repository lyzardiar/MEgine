use super::*;
use me_base::{AssetGuid, SpriteDrawMode, SpriteTileMode};
use me_render::{LightMode2D, SpriteMaskInteraction};

fn sprite_scene_ron(fields: &str) -> String {
    format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Tiling", entities: [(
        stable_id: 1, name: "Sprite", tag: "", parent_id: None, translation: (0.0, 0.0, 0.0),
        rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        sprite: Some((draw_mode: Tiled, size: Some((21.5, 14.0)), {fields})),
    )])"#)
}

#[test]
fn sprite_adaptive_archive_defaults_are_independent() {
    for (fields, expected) in [
        ("", (SpriteTileMode::Continuous, 0.5)),
        ("tile_mode: Adaptive", (SpriteTileMode::Adaptive, 0.5)),
        ("adaptive_threshold: 0.75", (SpriteTileMode::Continuous, 0.75)),
        ("tile_mode: Adaptive, adaptive_threshold: -1.0", (SpriteTileMode::Adaptive, 0.0)),
        ("tile_mode: Adaptive, adaptive_threshold: 2.0", (SpriteTileMode::Adaptive, 1.0)),
        ("tile_mode: Adaptive, adaptive_threshold: NaN", (SpriteTileMode::Adaptive, 0.5)),
    ] {
        let scene = decode_scene_ron(&sprite_scene_ron(fields)).unwrap();
        let sprite = scene.entities[0].sprite.as_ref().unwrap();
        assert_eq!((sprite.tile_mode, sprite.adaptive_threshold), expected, "{fields}");
        assert_eq!(sprite.draw_mode, SpriteDrawMode::Tiled);
        assert_eq!(sprite.size, Some([21.5, 14.0]));
    }
}

#[test]
fn sprite_adaptive_archive_preserves_hidden_fields_and_normalizes_saved_values() {
    let mut scene = decode_scene_ron(&sprite_scene_ron("")).unwrap();
    let author = SpriteRenderer {
        enabled: false, sprite_guid: Some(AssetGuid::from_bytes([14; 16])), sprite_path: "Sprites/Panel.png".into(),
        sprite_slice_id: 9, draw_mode: SpriteDrawMode::Sliced, size: Some([21.5, 14.0]), color: [0.25, 0.5, 0.75, 1.0],
        flip_x: true, flip_y: true, sorting_layer: "Foreground".into(), order_in_layer: -3, light_mode: LightMode2D::Unlit,
        normal_scale: 1.25, mask_interaction: SpriteMaskInteraction::VisibleInside,
        tile_mode: SpriteTileMode::Adaptive, adaptive_threshold: 0.75,
    };
    for (threshold, expected) in [(0.75, 0.75), (-1.0, 0.0), (2.0, 1.0), (f32::NAN, 0.5)] {
        scene.entities[0].sprite = Some(SpriteRenderer { adaptive_threshold: threshold, ..author.clone() });
        let mut expected_scene = scene.clone();
        expected_scene.entities[0].sprite.as_mut().unwrap().adaptive_threshold = expected;
        let saved = scene_for_save(&scene).unwrap();
        assert_eq!(saved.as_ref(), &expected_scene);
        let text = ron::to_string(saved.as_ref()).unwrap();
        assert_eq!(decode_scene_ron(&text).unwrap(), expected_scene);
        let bin = encode_scene_bin(&scene).unwrap();
        assert!(bin.starts_with(super::binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&bin).unwrap(), expected_scene);
    }
}

#[test]
fn sprite_adaptive_archive_reads_frozen_sprite_atlas_v4() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let ron = load_scene_ron(&fixtures.join("legacy-v4.ron")).unwrap();
    let bin = load_scene_bin(&fixtures.join("legacy-v4.bin")).unwrap();
    let sprite = |scene: &SceneAsset| scene.entities.iter().find_map(|row| row.sprite.clone()).unwrap();
    let from_bin = sprite(&bin);
    assert_eq!(from_bin, sprite(&ron));
    assert_eq!(from_bin.sprite_slice_id, 9);
    assert_eq!((from_bin.tile_mode, from_bin.adaptive_threshold), (SpriteTileMode::Continuous, 0.5));
    assert_eq!(from_bin.draw_mode, SpriteDrawMode::Sliced);
    let image = bin.entities.iter().find_map(|row| row.ui_image.as_ref()).unwrap();
    assert_eq!((image.draw_mode, image.sprite_slice_id), (SpriteDrawMode::Tiled, 17));
}

#[test]
fn sprite_adaptive_archive_reads_tiled_sprite_from_v72_editor() {
    let archive = include_bytes!("../../../me-scene/tests/fixtures/sprite-adaptive-v72.bin");
    assert!(archive.starts_with(b"MSCENE72"));
    let scene = decode_scene_bin(archive).unwrap();
    let row = scene.entities.iter().find(|row| row.name == "GemWest_FlipX").unwrap();
    let sprite = row.sprite.as_ref().unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(sprite.draw_mode, SpriteDrawMode::Tiled);
    assert_eq!(sprite.size, Some([31.0, 21.0]));
    assert_eq!(sprite.sprite_path, "assets/sprite-normal-lighting-2d/Textures/BevelGem.png");
    assert_eq!(sprite.sorting_layer, "Gameplay");
    assert!(sprite.flip_x);
    assert_eq!((sprite.tile_mode, sprite.adaptive_threshold), (SpriteTileMode::Continuous, 0.5));
}
