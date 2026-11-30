use super::*;
use crate::{ButtonClickBinding, CanvasScaleMode, HierarchyOrder, ScenePlugin, UiTextAlignH};
use me_base::AssetGuid;
use me_render::{CameraClearFlags, CameraProjection};

#[test]
fn v3_roundtrip_and_play_restore_preserve_authored_components_and_order() {
    let mut world = World::new();
    let guid = AssetGuid::from_hash(b"sprite");
    let canvas = UiCanvas { sorting_order: -4, pixel_perfect: false, ..UiCanvas::default() };
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1.25, ..CanvasScaler::default() };
    let root = world.spawn((SceneName("Canvas".into()), SiblingIndex(2), canvas, scaler)).id();
    let rect = RectTransform { anchored_position: [12.0, -6.0], size_delta: [216.0, 40.0], ..RectTransform::default() };
    let image = UiImage { sprite_guid: Some(guid), sprite_path: "assets/Textures/Badge.png".into(), preserve_aspect: true, clip_children: true, ..UiImage::default() };
    let text = UiText { text: "点击次数 Clicks: 0".into(), h_align: UiTextAlignH::Center, ..UiText::default() };
    let button = UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: "onBadge".into() }, ..UiButton::default() };
    let child = world.spawn((SceneName("Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(2), rect, image.clone(), text.clone(), button.clone())).id();
    let sprite = SpriteRenderer { sprite_guid: Some(guid), sprite_path: image.sprite_path.clone(), order_in_layer: -7, flip_y: true, ..SpriteRenderer::default() };
    let sibling = world.spawn((SceneName("First Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(1), sprite.clone(), SceneActive(false))).id();
    let camera = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, clear_flags: CameraClearFlags::SolidColor, ..Camera3D::default() };
    let camera_entity = world.spawn((SceneName("Camera".into()), LocalTransform::IDENTITY, camera, SiblingIndex(0))).id();
    let expected = capture_scene_snapshot(&mut world, "Canvas 2D");
    assert_eq!(expected.schema_version, SCENE_SCHEMA_VERSION);

    let path = std::env::temp_dir().join(format!("mengine-canvas-v3-{}.mscene.ron", std::process::id()));
    save_scene_ron(&path, &expected).unwrap();
    let ron_scene = load_scene_ron(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(ron_scene, expected);
    let path = path.with_extension("bin");
    save_scene_bin(&path, &expected).unwrap();
    let binary_scene = load_scene_bin(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(binary_scene, expected);

    world.get_mut::<UiText>(child).unwrap().text = "Play changed text".into();
    world.get_mut::<UiButton>(child).unwrap().interactable = false;
    world.get_mut::<SpriteRenderer>(sibling).unwrap().order_in_layer = 10;
    world.entity_mut(child).remove::<ParentEntity>();
    let runtime_only = world.spawn((SceneName("Runtime only".into()), LocalTransform::IDENTITY)).id();
    let restored = restore_scene_snapshot(&mut world, &binary_scene);
    assert!(world.get_entity(runtime_only).is_err());
    let [root, child, sibling, camera_entity] = [root, child, sibling, camera_entity].map(|entity| restored[&entity.to_bits()]);
    assert_eq!(world.get::<Camera3D>(camera_entity), Some(&camera));
    assert_eq!(world.get::<UiCanvas>(root), Some(&canvas));
    assert_eq!(world.get::<CanvasScaler>(root), Some(&scaler));
    assert_eq!(world.get::<SiblingIndex>(child), Some(&SiblingIndex(1)));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, root);
    assert_eq!(world.get::<RectTransform>(child), Some(&rect));
    assert_eq!(world.get::<UiImage>(child), Some(&image));
    assert_eq!(world.get::<UiText>(child), Some(&text));
    assert_eq!(world.get::<UiButton>(child), Some(&button));
    assert_eq!(world.get::<SpriteRenderer>(sibling), Some(&sprite));
    assert_eq!(world.get::<SceneActive>(sibling), Some(&SceneActive(false)));
    assert_eq!(world.get::<HierarchyOrder>(sibling), Some(&HierarchyOrder(2)));
    for entity in [camera_entity, root, child] { assert!(world.get::<HierarchyOrder>(entity).is_none()); }
    let recaptured = capture_scene_snapshot(&mut world, "Canvas 2D");
    assert_eq!(recaptured.entities.iter().map(|r| &r.name).collect::<Vec<_>>(), expected.entities.iter().map(|r| &r.name).collect::<Vec<_>>());
}

#[test]
fn v2_ron_preserves_the_legacy_camera_and_assigns_order_per_parent() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pbr-showcase/scenes/Main.mscene.ron");
    let original: SceneAsset = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(original.schema_version, 2);
    let upgraded = load_scene_ron(&path).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    let mut counters = HashMap::new();
    for (old, new) in original.entities.iter().zip(&upgraded.entities) {
        let mut expected = old.clone();
        let next = counters.entry(old.parent_id).or_insert(0);
        expected.sibling_index = *next;
        *next += 1;
        assert_eq!(*new, expected);
    }
    let camera = upgraded.entities[0].camera.unwrap();
    assert_eq!(camera.projection, CameraProjection::Perspective);
    assert_eq!(camera.clear_flags, CameraClearFlags::Skybox);
    assert_eq!(camera.orthographic_size, 5.0);
    assert_eq!(camera.fov_y_degrees, 55.0);
    assert_eq!(camera.clear_color, [0.14, 0.22, 0.34, 1.0]);
    assert!(camera.active);
}

#[test]
fn scene_plugin_updates_preorder_after_reordering_and_unparenting() {
    let mut app = me_app::App::new();
    app.add_plugin(ScenePlugin);
    let parent = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(2))).id();
    let first = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), SiblingIndex(0))).id();
    let second = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), SiblingIndex(1), SpriteRenderer::default())).id();
    app.tick_edit_only();
    assert!(app.world.get::<HierarchyOrder>(first).is_none());
    assert_eq!(app.world.get::<HierarchyOrder>(second), Some(&HierarchyOrder(2)));
    app.world.entity_mut(first).insert(SpriteRenderer::default());
    app.tick_edit_only();
    assert_eq!(app.world.get::<HierarchyOrder>(first), Some(&HierarchyOrder(1)));
    app.world.entity_mut(first).insert(SiblingIndex(3));
    app.tick_edit_only();
    assert_eq!(app.world.get::<HierarchyOrder>(first), Some(&HierarchyOrder(2)));
    app.world.entity_mut(second).remove::<ParentEntity>();
    app.tick_edit_only();
    assert_eq!(app.world.get::<HierarchyOrder>(second), Some(&HierarchyOrder(0)));
    assert!(app.world.get::<HierarchyOrder>(parent).is_none());
    assert_eq!(app.world.get::<HierarchyOrder>(first), Some(&HierarchyOrder(2)));
}

#[test]
fn canvas_sample_uses_authored_sprite_sidecars() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sample = load_scene_ron(&root.join("assets/canvas-2d-mvp/scenes/Main.mscene.ron")).unwrap();
    assert_eq!(sample.schema_version, SCENE_SCHEMA_VERSION);
    let sprites: Vec<_> = sample.entities.iter().filter_map(|record| record.sprite.as_ref()).collect();
    assert_eq!(sprites.len(), 4);
    for sprite in sprites {
        let asset = root.join(&sprite.sprite_path);
        assert!(me_asset::AssetMeta::sidecar_path(&asset).is_file());
        let meta = me_asset::AssetMeta::load_or_create(&asset, &sprite.sprite_path, me_asset::ImporterKind::Sprite).unwrap();
        assert_eq!(sprite.sprite_guid, Some(meta.guid));
        assert_eq!(meta.importer, me_asset::ImporterKind::Sprite);
    }
    let mut world = World::new();
    let restored = restore_scene_snapshot(&mut world, &sample);
    assert!(world.get::<UiCanvas>(restored[&10]).is_some());
    assert_eq!(world.get::<CanvasScaler>(restored[&10]).unwrap().reference_resolution, [1920.0, 1080.0]);
}
