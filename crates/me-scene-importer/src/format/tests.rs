use super::*;
use me_base::{AssetGuid, SpriteDrawMode};
use me_render::{CameraClearFlags, CameraProjection, PixelPerfectCamera2D};
use me_scene::{
    ButtonClickBinding, CanvasCameraBinding, CanvasRenderMode, CanvasScaleMode, HierarchyOrder,
    SceneActive, SceneName, ScenePlugin, UiTextAlignH,
};
use me_ecs::World;
use std::path::Path;

#[test]
fn directional_shadow_values_roundtrip_and_restore_play_snapshot() {
    let source = format!(
        r#"(
    schema_version: {SCENE_SCHEMA_VERSION}, name: "Sun", entities: [
        (stable_id: 1, name: "Sun", tag: "", translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
         dir_light: Some((color: (0.75,0.5,0.25), intensity: 2.0, cast_shadows: false))),
    ],
)"#
    );
    let mut scene = decode_scene_ron(&source).unwrap();
    let named = source.replace("dir_light: Some((", "dir_light: Some(SerializedDirLight(");
    assert_eq!(decode_scene_ron(&named).unwrap(), scene);
    let old = scene.entities[0].dir_light.unwrap();
    assert_eq!(old, me_render::DirectionalLight { color: [0.75, 0.5, 0.25], intensity: 2.0, cast_shadows: false, ..Default::default() });
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let ron = ron::to_string(scene_for_save(&scene).unwrap().as_ref()).unwrap();
    assert!(!ron.contains("shadow_strength"));

    let authored = me_render::DirectionalLight { shadow_strength: Some(0.0), shadow_distance: Some(0.0), shadow_bias: Some(0.025), shadow_normal_bias: Some(0.5), ..old };
    scene.entities[0].dir_light = Some(authored);
    let ron = ron::to_string(scene_for_save(&scene).unwrap().as_ref()).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    let mut world = World::new();
    let entity = restore_scene_snapshot(&mut world, &scene)[&1];
    assert_eq!(world.get::<me_render::DirectionalLight>(entity), Some(&authored));

    let snapshot = capture_scene_snapshot(&mut world, "Sun");
    assert_eq!(snapshot.entities[0].dir_light, Some(authored));
    let binary = encode_scene_bin(&snapshot).unwrap();
    assert!(binary.starts_with(SCENE_BIN_MAGIC));
    let binary = decode_scene_bin(&binary).unwrap();
    assert_eq!(binary, snapshot);
    world.entity_mut(entity).remove::<me_render::DirectionalLight>();
    let restored = restore_scene_snapshot(&mut world, &binary)[&snapshot.entities[0].stable_id];
    assert_eq!(world.get::<me_render::DirectionalLight>(restored), Some(&authored));

    let invalid = me_render::DirectionalLight { shadow_strength: Some(f32::NAN), shadow_distance: Some(200.0), shadow_bias: Some(0.1), shadow_normal_bias: Some(-0.1), ..old };
    let normalized = me_render::DirectionalLight { shadow_strength: None, shadow_distance: Some(160.0), shadow_bias: Some(0.05), shadow_normal_bias: Some(0.0), ..old };
    scene.entities[0].dir_light = Some(invalid);
    let ron = ron::to_string(&scene).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap().entities[0].dir_light, Some(normalized));
    assert_eq!(scene_for_save(&scene).unwrap().entities[0].dir_light, Some(normalized));
}

#[test]
fn scene_roundtrip_and_play_restore_preserve_authored_components_and_order() {
    let mut world = World::new();
    let guid = AssetGuid::from_hash(b"sprite");
    let mut canvas = me_scene::UiCanvas {
        render_mode: CanvasRenderMode::ScreenSpaceCamera, sorting_order: -4, pixel_perfect: false,
        plane_distance: 2.5, world_pixels_per_unit: 64.0, ..me_scene::UiCanvas::default()
    };
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1.25, ..CanvasScaler::default() };
    let root = world.spawn((SceneName("Canvas".into()), SiblingIndex(2), canvas, scaler)).id();
    let rect = RectTransform { anchored_position: [12.0, -6.0], size_delta: [216.0, 40.0], rotation_degrees: 45.0, ..RectTransform::default() };
    let image = UiImage { sprite_guid: Some(guid), sprite_path: "assets/Textures/Badge.png".into(), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Tiled, preserve_aspect: true, clip_children: true, ..UiImage::default() };
    let text = UiText { text: "点击次数 Clicks: 0".into(), h_align: UiTextAlignH::Center, ..UiText::default() };
    let button = me_scene::UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: "onBadge".into() }, ..me_scene::UiButton::default() };
    let child = world.spawn((SceneName("Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(2), rect, image.clone(), text.clone(), button.clone())).id();
    let sprite = SpriteRenderer { sprite_guid: Some(guid), sprite_path: image.sprite_path.clone(), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Sliced, size: Some([2.0, 3.0]), order_in_layer: -7, flip_y: true, ..SpriteRenderer::default() };
    let sibling = world.spawn((SceneName("First Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(1), sprite.clone(), SceneActive(false))).id();
    let camera = me_render::Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, clear_flags: CameraClearFlags::SolidColor,
        pixel_perfect_2d: Some(PixelPerfectCamera2D { reference_resolution: [320, 181], assets_pixels_per_unit: 32 }), ..me_render::Camera3D::default() };
    let camera_entity = world.spawn((SceneName("Camera".into()), LocalTransform::IDENTITY, camera, SiblingIndex(0))).id();
    canvas.camera_binding = me_scene::RuntimeCanvasCameraBinding::bind(camera_entity);
    *world.get_mut::<me_scene::UiCanvas>(root).unwrap() = canvas;
    let expected = capture_scene_snapshot(&mut world, "Canvas 2D");
    assert_eq!(expected.schema_version, SCENE_SCHEMA_VERSION);
    let root_record = expected.entities.iter().find(|record| record.stable_id == root.to_bits()).unwrap();
    assert_eq!(root_record.ui_canvas.unwrap().camera_binding, CanvasCameraBinding::Entity(camera_entity.to_bits()));
    let mut unnormalized = expected.clone();
    unnormalized.entities.iter_mut().find(|record| record.stable_id == child.to_bits()).unwrap().rect_transform.as_mut().unwrap().rotation_degrees = 405.0;

    let path = std::env::temp_dir().join(format!("mengine-canvas-v114-{}.mscene.ron", std::process::id()));
    save_scene_ron(&path, &unnormalized).unwrap();
    let ron_scene = load_scene_ron(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(ron_scene, expected);
    let path = path.with_extension("bin");
    save_scene_bin(&path, &unnormalized).unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(SCENE_BIN_MAGIC));
    let binary_scene = load_scene_bin(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(binary_scene, expected);

    world.get_mut::<UiText>(child).unwrap().text = "Play changed text".into();
    world.get_mut::<me_scene::UiButton>(child).unwrap().interactable = false;
    world.get_mut::<SpriteRenderer>(sibling).unwrap().order_in_layer = 10;
    world.get_mut::<SpriteRenderer>(sibling).unwrap().sprite_slice_id = 0;
    world.get_mut::<me_render::Camera3D>(camera_entity).unwrap().pixel_perfect_2d = None;
    world.get_mut::<me_scene::UiCanvas>(root).unwrap().camera_binding = me_scene::RuntimeCanvasCameraBinding::Missing(999);
    world.entity_mut(child).remove::<ParentEntity>();
    let runtime_only = world.spawn((SceneName("Runtime only".into()), LocalTransform::IDENTITY)).id();
    let restored = restore_scene_snapshot(&mut world, &binary_scene);
    assert!(world.get_entity(runtime_only).is_err());
    let original_camera_id = camera_entity.to_bits();
    let [root, child, sibling, camera_entity] = [root, child, sibling, camera_entity].map(|entity| restored[&entity.to_bits()]);
    canvas.camera_binding = me_scene::RuntimeCanvasCameraBinding::Entity { entity: camera_entity, stable_id: original_camera_id };
    assert_eq!(world.get::<me_render::Camera3D>(camera_entity), Some(&camera));
    assert_eq!(world.get::<me_scene::UiCanvas>(root), Some(&canvas));
    assert_eq!(world.get::<CanvasScaler>(root), Some(&scaler));
    assert_eq!(world.get::<SiblingIndex>(child), Some(&SiblingIndex(1)));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, root);
    assert_eq!(world.get::<RectTransform>(child), Some(&rect));
    assert_eq!(world.get::<UiImage>(child), Some(&image));
    assert_eq!(world.get::<UiText>(child), Some(&text));
    assert_eq!(world.get::<me_scene::UiButton>(child), Some(&button));
    assert_eq!(world.get::<SpriteRenderer>(sibling), Some(&sprite));
    assert_eq!(world.get::<SceneActive>(sibling), Some(&SceneActive(false)));
    assert_eq!(world.get::<HierarchyOrder>(sibling), Some(&HierarchyOrder(2)));
    for entity in [camera_entity, root, child] { assert!(world.get::<HierarchyOrder>(entity).is_none()); }
    let recaptured = capture_scene_snapshot(&mut world, "Canvas 2D");
    assert_eq!(recaptured.entities.iter().map(|r| &r.name).collect::<Vec<_>>(), expected.entities.iter().map(|r| &r.name).collect::<Vec<_>>());
}

#[test]
fn scene_binary_and_ron_reject_legacy_and_unknown_headers() {
    for header in [
        b"MSCENE03".as_slice(), b"MSCENE33", b"MSCENE69", b"MSCENE96", b"MSCENE98",
        b"MSCEN113", SCENE_BIN_MAGIC, b"MSCENEXX",
    ] {
        assert!(decode_scene_bin(header).is_err(), "{header:?}");
    }
    for ver in [2u32, 40, 70, 96, 113] {
        let text = format!(r#"(schema_version: {ver}, name: "Old", entities: [])"#);
        assert!(matches!(decode_scene_ron(&text), Err(SceneFormatError::UnsupportedVersion(v)) if v == ver));
    }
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
    assert!(world.get::<me_scene::UiCanvas>(restored[&10]).is_some());
    assert_eq!(world.get::<CanvasScaler>(restored[&10]).unwrap().reference_resolution, [1920.0, 1080.0]);
}

#[test]
fn missing_camera_ids_and_live_entities_roundtrip() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-render-modes/scenes/Main.mscene.ron");
    let mut fixture = load_scene_ron(&path).unwrap();
    for (name, binding) in [("WorldNear", CanvasCameraBinding::Missing(1)), ("WorldBack", CanvasCameraBinding::Entity(999))] {
        fixture.entities.iter_mut().find(|record| record.name == name).unwrap().ui_canvas.as_mut().unwrap().camera_binding = binding;
    }
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &fixture);
    assert_eq!(world.get::<me_scene::UiCanvas>(entities[&20]).unwrap().camera_binding, me_scene::RuntimeCanvasCameraBinding::Missing(1));
    assert_eq!(world.get::<me_scene::UiCanvas>(entities[&30]).unwrap().camera_binding, me_scene::RuntimeCanvasCameraBinding::Missing(999));
    let camera = entities[&1];
    let canvas = entities[&40];
    world.entity_mut(camera).insert(SceneActive(false)).remove::<me_render::Camera3D>();
    let snapshot_binding = |world: &mut World| {
        capture_scene_snapshot(world, "Missing camera").entities.into_iter()
            .find(|record| record.stable_id == canvas.to_bits()).unwrap().ui_canvas.unwrap().camera_binding
    };
    assert_eq!(snapshot_binding(&mut world), CanvasCameraBinding::Entity(camera.to_bits()));
    let recycled = world.despawn_no_free(camera).unwrap();
    world.spawn_at(recycled, (LocalTransform::IDENTITY, me_render::Camera3D::default())).unwrap();
    assert_eq!(recycled.index_u32(), camera.index_u32());
    assert_ne!(recycled, camera);
    assert_eq!(snapshot_binding(&mut world), CanvasCameraBinding::Missing(1));
    let saved = capture_scene_snapshot(&mut world, "Missing camera");
    let restored = restore_scene_snapshot(&mut world, &saved);
    assert_eq!(world.get::<me_scene::UiCanvas>(restored[&canvas.to_bits()]).unwrap().camera_binding, me_scene::RuntimeCanvasCameraBinding::Missing(1));
}
