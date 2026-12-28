#[test]
fn render_texture_v57_ron_and_bin_use_public_loaders() {
    use crate::{load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_ron};
    use bevy_ecs::world::World;
    use me_base::SpriteDrawMode;
    use std::{fs, path::Path};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_b42ec80f");
    fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root).unwrap();
    let ron = stage.path().join("Legacy.mscene.ron");
    let bin = stage.path().join("Legacy.mscene.bin");
    let current = stage.path().join("Saved.mscene.ron");
    let sprite_path = "assets/legacy.png";
    fs::write(&ron, include_str!("../../../../../me-scene/src/format/fixtures/render_texture_v57.ron")).unwrap();

    fs::write(&bin, include_bytes!("../../../../../me-scene/src/format/fixtures/render_texture_v57.mscene.bin")).unwrap();

    let text_scene = load_scene_ron(&ron).unwrap();
    let binary_scene = load_scene_bin(&bin).unwrap();
    assert_eq!(text_scene, binary_scene);
    assert_eq!(text_scene.schema_version, crate::format::SCENE_SCHEMA_VERSION);
    let mut world = World::new();
    let entity = restore_scene_snapshot(&mut world, &binary_scene)[&1];
    assert!(world.get::<me_render::Camera3D>(entity).is_some());
    assert!(world.get::<crate::CameraTargetTexture>(entity).is_none());
    let image = world.get::<crate::UiImage>(entity).unwrap();
    assert!(!image.has_render_texture());
    assert_eq!((image.sprite_path.as_str(), image.sprite_slice_id, image.draw_mode, image.alpha_hit_threshold),
        (sprite_path, 7, SpriteDrawMode::Sliced, Some(0.25)));
    save_scene_ron(&current, &binary_scene).unwrap();
    let saved = fs::read_to_string(current).unwrap();
    for field in ["camera_target_texture", "render_texture_guid", "render_texture_path"] {
        assert!(!saved.contains(field), "{field}");
    }
}
