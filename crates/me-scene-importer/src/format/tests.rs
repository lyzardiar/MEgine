use super::*;
use crate::{ButtonClickBinding, CanvasCameraBinding, CanvasRenderMode, CanvasScaleMode, HierarchyOrder, RuntimeCanvasCameraBinding, ScenePlugin, UiTextAlignH};
use me_base::{AssetGuid, SpriteDrawMode};
use me_render::{CameraClearFlags, CameraProjection, PixelPerfectCamera2D};

#[test]
fn original_mscene96_writer_archive_upgrades_in_full_and_preview_readers() {
    // Saved by the pre-97 Editor's 2D scene creation workflow.
    let bytes = include_bytes!("../../../me-scene/tests/fixtures/legacy-v96.bin");
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = super::decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, scene.schema_version), (96, SCENE_SCHEMA_VERSION));
    assert_eq!(scene.name, "NewScene2D");
    let [row] = scene.entities.as_slice() else { panic!("expected one camera") };
    assert_eq!(row.name, "Main Camera 2D");
    assert_eq!(row.camera.as_ref().unwrap().projection, CameraProjection::Orthographic);
    assert!(row.collider_geometry_3d.is_none() && row.character_controller_3d.is_none());
    assert!(row.mesh_surface_shader.is_none() && row.particle_modules_3d.is_none());
    assert!(row.rig_3d.is_none());
    let preview = read_binary_scene_preview(bytes, 1, || false).unwrap();
    assert_eq!((preview.len(), preview[0].stable_id), (1, row.stable_id));
    assert!(matches!(me_scene::format::decode_scene_bin(bytes), Err(SceneFormatError::UnsupportedVersion(96))));
    assert_eq!(me_scene::format::decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);
}

const LEGACY_DIRECTIONAL_LIGHT_RON: &str = r#"(
    schema_version: 95, name: "Sun", entities: [
        (stable_id: 1, name: "Sun", tag: "", translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
         dir_light: Some((color: (0.75,0.5,0.25), intensity: 2.0, cast_shadows: false))),
    ],
)"#;

#[test]
fn directional_shadow_values_roundtrip_and_restore_play_snapshot() {
    let mut scene = decode_scene_ron(LEGACY_DIRECTIONAL_LIGHT_RON).unwrap();
    let named = LEGACY_DIRECTIONAL_LIGHT_RON.replace("dir_light: Some((", "dir_light: Some(SerializedDirLight(");
    assert_eq!(decode_scene_ron(&named).unwrap(), scene);
    let old = scene.entities[0].dir_light.unwrap();
    assert_eq!(old, DirectionalLight { color: [0.75, 0.5, 0.25], intensity: 2.0, cast_shadows: false, ..Default::default() });
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let ron = ron::to_string(scene_for_save(&scene).unwrap().as_ref()).unwrap();
    assert!(!ron.contains("shadow_strength"));

    let authored = DirectionalLight { shadow_strength: Some(0.0), shadow_distance: Some(0.0), shadow_bias: Some(0.025), shadow_normal_bias: Some(0.5), ..old };
    scene.entities[0].dir_light = Some(authored);
    let ron = ron::to_string(scene_for_save(&scene).unwrap().as_ref()).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    let mut world = World::new();
    let entity = restore_scene_snapshot(&mut world, &scene)[&1];
    assert_eq!(world.get::<DirectionalLight>(entity), Some(&authored));

    let snapshot = capture_scene_snapshot(&mut world, "Sun");
    assert_eq!(snapshot.entities[0].dir_light, Some(authored));
    let binary = encode_scene_bin(&snapshot).unwrap();
    assert!(binary.starts_with(SCENE_BIN_MAGIC));
    let binary = decode_scene_bin(&binary).unwrap();
    assert_eq!(binary, snapshot);
    world.entity_mut(entity).remove::<DirectionalLight>();
    let restored = restore_scene_snapshot(&mut world, &binary)[&snapshot.entities[0].stable_id];
    assert_eq!(world.get::<DirectionalLight>(restored), Some(&authored));

    let invalid = DirectionalLight { shadow_strength: Some(f32::NAN), shadow_distance: Some(200.0), shadow_bias: Some(0.1), shadow_normal_bias: Some(-0.1), ..old };
    let normalized = DirectionalLight { shadow_strength: None, shadow_distance: Some(160.0), shadow_bias: Some(0.05), shadow_normal_bias: Some(0.0), ..old };
    scene.entities[0].dir_light = Some(invalid);
    let ron = ron::to_string(&scene).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap().entities[0].dir_light, Some(normalized));
    assert_eq!(scene_for_save(&scene).unwrap().entities[0].dir_light, Some(normalized));
}

#[test]
fn directional_shadow_prefab_fields_and_component_replay() {
    use crate::prefab_diff::{PrefabDifferenceKind, PrefabFieldValue, copy_prefab_field, diff_prefab_instance, read_prefab_field, write_prefab_field};

    let base = decode_scene_ron(LEGACY_DIRECTIONAL_LIGHT_RON).unwrap().entities.remove(0);
    let mut updated = base.clone();
    let ids = Default::default();
    let fields = [("dir_light.shadow_bias", 0.025_f32), ("dir_light.shadow_distance", 0.0), ("dir_light.shadow_normal_bias", 0.5), ("dir_light.shadow_strength", 0.0)];
    for (name, value) in fields {
        let field = name.parse().unwrap();
        write_prefab_field(&mut updated, &field, Some(&PrefabFieldValue::new(&Some(value)).unwrap())).unwrap();
        assert_eq!(read_prefab_field(&updated, &field).unwrap().unwrap().decode::<Option<f32>>().unwrap(), Some(value));
    }
    let diffs = diff_prefab_instance(&updated, Some(&base), &ids).unwrap();
    assert_eq!(diffs.iter().map(|diff| (diff.field.as_str(), diff.kind)).collect::<Vec<_>>(), fields.map(|(name, _)| (name, PrefabDifferenceKind::Field)));
    assert!(!updated.dir_light.unwrap().cast_shadows);

    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, base.dir_light.unwrap())).id();
    let apply_ids = [(base.stable_id, entity)].into();
    me_scene::format::apply_record_patch(&mut world, entity, &base, &updated, &apply_ids, None);
    assert_eq!(world.get::<DirectionalLight>(entity).copied(), updated.dir_light);

    let mut reset = updated.clone();
    for (name, _) in fields { copy_prefab_field(&mut reset, &base, &ids, &name.parse().unwrap()).unwrap(); }
    assert_eq!(reset.dir_light, base.dir_light);
    assert!(diff_prefab_instance(&reset, Some(&base), &ids).unwrap().is_empty());

    let component = "dir_light".parse().unwrap();
    let mut removed = updated.clone();
    write_prefab_field(&mut removed, &component, None).unwrap();
    let diffs = diff_prefab_instance(&removed, Some(&updated), &ids).unwrap();
    assert_eq!((diffs.len(), &diffs[0].field, diffs[0].kind), (1, &component, PrefabDifferenceKind::RemovedComponent));
    me_scene::format::apply_record_patch(&mut world, entity, &updated, &removed, &apply_ids, None);
    assert!(world.get::<DirectionalLight>(entity).is_none());

    let mut added = removed.clone();
    let value = read_prefab_field(&updated, &component).unwrap();
    write_prefab_field(&mut added, &component, value.as_ref()).unwrap();
    let diffs = diff_prefab_instance(&added, Some(&removed), &ids).unwrap();
    assert_eq!((diffs.len(), &diffs[0].field, diffs[0].kind), (1, &component, PrefabDifferenceKind::AddedComponent));
    me_scene::format::apply_record_patch(&mut world, entity, &removed, &added, &apply_ids, None);
    assert_eq!(world.get::<DirectionalLight>(entity).copied(), updated.dir_light);
}

#[test]
fn scene_roundtrip_and_play_restore_preserve_authored_components_and_order() {
    let mut world = World::new();
    let guid = AssetGuid::from_hash(b"sprite");
    let mut canvas = UiCanvas {
        render_mode: CanvasRenderMode::ScreenSpaceCamera, sorting_order: -4, pixel_perfect: false,
        plane_distance: 2.5, world_pixels_per_unit: 64.0, ..UiCanvas::default()
    };
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1.25, ..CanvasScaler::default() };
    let root = world.spawn((SceneName("Canvas".into()), SiblingIndex(2), canvas, scaler)).id();
    let rect = RectTransform { anchored_position: [12.0, -6.0], size_delta: [216.0, 40.0], rotation_degrees: 45.0, ..RectTransform::default() };
    let image = UiImage { sprite_guid: Some(guid), sprite_path: "assets/Textures/Badge.png".into(), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Tiled, preserve_aspect: true, clip_children: true, ..UiImage::default() };
    let text = UiText { text: "点击次数 Clicks: 0".into(), h_align: UiTextAlignH::Center, ..UiText::default() };
    let button = UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: "onBadge".into() }, ..UiButton::default() };
    let child = world.spawn((SceneName("Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(2), rect, image.clone(), text.clone(), button.clone())).id();
    let sprite = SpriteRenderer { sprite_guid: Some(guid), sprite_path: image.sprite_path.clone(), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Sliced, size: Some([2.0, 3.0]), order_in_layer: -7, flip_y: true, ..SpriteRenderer::default() };
    let sibling = world.spawn((SceneName("First Child".into()), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(1), sprite.clone(), SceneActive(false))).id();
    let camera = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, clear_flags: CameraClearFlags::SolidColor,
        pixel_perfect_2d: Some(PixelPerfectCamera2D { reference_resolution: [320, 181], assets_pixels_per_unit: 32 }), ..Camera3D::default() };
    let camera_entity = world.spawn((SceneName("Camera".into()), LocalTransform::IDENTITY, camera, SiblingIndex(0))).id();
    canvas.camera_binding = RuntimeCanvasCameraBinding::bind(camera_entity);
    *world.get_mut::<UiCanvas>(root).unwrap() = canvas;
    let expected = capture_scene_snapshot(&mut world, "Canvas 2D");
    assert_eq!(expected.schema_version, SCENE_SCHEMA_VERSION);
    let root_record = expected.entities.iter().find(|record| record.stable_id == root.to_bits()).unwrap();
    assert_eq!(root_record.ui_canvas.unwrap().camera_binding, CanvasCameraBinding::Entity(camera_entity.to_bits()));
    let mut unnormalized = expected.clone();
    unnormalized.entities.iter_mut().find(|record| record.stable_id == child.to_bits()).unwrap().rect_transform.as_mut().unwrap().rotation_degrees = 405.0;

    let path = std::env::temp_dir().join(format!("mengine-canvas-v7-{}.mscene.ron", std::process::id()));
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
    world.get_mut::<UiButton>(child).unwrap().interactable = false;
    world.get_mut::<SpriteRenderer>(sibling).unwrap().order_in_layer = 10;
    world.get_mut::<SpriteRenderer>(sibling).unwrap().sprite_slice_id = 0;
    world.get_mut::<Camera3D>(camera_entity).unwrap().pixel_perfect_2d = None;
    world.get_mut::<UiCanvas>(root).unwrap().camera_binding = RuntimeCanvasCameraBinding::Missing(999);
    world.entity_mut(child).remove::<ParentEntity>();
    let runtime_only = world.spawn((SceneName("Runtime only".into()), LocalTransform::IDENTITY)).id();
    let restored = restore_scene_snapshot(&mut world, &binary_scene);
    assert!(world.get_entity(runtime_only).is_err());
    let original_camera_id = camera_entity.to_bits();
    let [root, child, sibling, camera_entity] = [root, child, sibling, camera_entity].map(|entity| restored[&entity.to_bits()]);
    canvas.camera_binding = RuntimeCanvasCameraBinding::Entity { entity: camera_entity, stable_id: original_camera_id };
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
fn frozen_v2_v3_v4_archives_match_ron_migrations() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (version, ron_path) in [(2, "../me-scene/tests/fixtures/legacy-v2.ron"), (3, "../../assets/canvas-2d-mvp/scenes/Main.mscene.ron"), (4, "../me-scene/tests/fixtures/legacy-v4.ron")] {
        let binary = load_scene_bin(&root.join(format!("../me-scene/tests/fixtures/legacy-v{version}.bin"))).unwrap();
        let ron = load_scene_ron(&root.join(ron_path)).unwrap();
        assert_eq!(binary, ron);
        assert_eq!(binary.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(binary.physics_2d, PhysicsSettings2D::default());
        assert!(binary.entities.iter().all(|record| record.rigid_body_2d.is_none() && record.collider_2d.is_none() && record.tilemap_collider_2d.is_none()));
        assert!(binary.entities.iter().all(|record| record.layout_group.is_none() && record.layout_element.is_none()));
        assert!(binary.entities.iter().filter_map(|entity| entity.ui_canvas).all(|canvas| {
            canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay && canvas.camera_binding == CanvasCameraBinding::Unassigned
                && canvas.plane_distance == 1.0 && canvas.world_pixels_per_unit == 100.0
        }));
        assert!(binary.entities.iter().filter_map(|entity| entity.rect_transform).all(|rect| rect.rotation_degrees == 0.0));
        if version == 4 {
            let camera = binary.entities.iter().find_map(|entity| entity.camera).unwrap();
            assert_eq!(camera.pixel_perfect_2d, Some(PixelPerfectCamera2D { reference_resolution: [320, 181], assets_pixels_per_unit: 32 }));
            let sprite = binary.entities.iter().find_map(|entity| entity.sprite.as_ref()).unwrap();
            assert_eq!((sprite.sprite_guid, sprite.sprite_slice_id, sprite.draw_mode, sprite.size), (Some(AssetGuid::from_bytes([7; 16])), 9, SpriteDrawMode::Sliced, Some([2.0, 3.0])));
            let image = binary.entities.iter().find_map(|entity| entity.ui_image.as_ref()).unwrap();
            assert_eq!((image.sprite_slice_id, image.draw_mode), (17, SpriteDrawMode::Tiled));
        } else {
            assert!(binary.entities.iter().filter_map(|entity| entity.camera).all(|camera| camera.pixel_perfect_2d.is_none()));
            assert!(binary.entities.iter().filter_map(|entity| entity.sprite.as_ref()).all(|sprite| sprite.sprite_slice_id == 0 && sprite.draw_mode == SpriteDrawMode::Simple && sprite.size.is_none()));
            assert!(binary.entities.iter().filter_map(|entity| entity.ui_image.as_ref()).all(|image| image.sprite_slice_id == 0 && image.draw_mode == SpriteDrawMode::Simple));
        }
    }
}

#[test]
fn frozen_v5_archive_keeps_projected_canvas_fields() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let binary = load_scene_bin(&root.join("../me-scene/tests/fixtures/legacy-v5.bin")).unwrap();
    let ron = load_scene_ron(&root.join("../me-scene/tests/fixtures/legacy-v5.ron")).unwrap();
    assert_eq!(binary, ron);
    assert_eq!(binary.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(binary.entities.len(), 19);
    assert_eq!(binary.physics_2d, PhysicsSettings2D::default());
    assert!(binary.entities.iter().all(|record| record.rigid_body_2d.is_none() && record.collider_2d.is_none() && record.tilemap_collider_2d.is_none()));
    assert!(binary.entities.iter().all(|record| record.layout_group.is_none() && record.layout_element.is_none()));

    assert!(binary.entities.iter().all(|record| record.animation_player_2d.is_none()));

    let canvas = binary.entities.iter().find(|record| record.name == "CameraCanvas").unwrap().ui_canvas.unwrap();
    assert_eq!(canvas.render_mode, CanvasRenderMode::ScreenSpaceCamera);
    assert_eq!(canvas.camera_binding, CanvasCameraBinding::Entity(1));
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &binary);
    assert_eq!(world.get::<UiCanvas>(entities[&40]).unwrap().camera_binding.target(), Some(entities[&1]));
    let clip = binary.entities.iter().find(|record| record.name == "OuterClip").unwrap();
    assert_eq!(world.get::<RectTransform>(entities[&clip.stable_id]).unwrap().rotation_degrees, 45.0);
}

#[test]
fn scene_binary_rejects_unknown_headers_and_truncated_known_archives() {
    let path = std::env::temp_dir().join(format!("mengine-canvas-invalid-{}.mscene.bin", std::process::id()));
    for header in [b"MSCENE03", b"MSCENE04", b"MSCENE05", b"MSCENE06", binary::SCENE_BIN_MAGIC_V7, binary::SCENE_BIN_MAGIC_V8, binary::SCENE_BIN_MAGIC_V9, binary::SCENE_BIN_MAGIC_V10, binary::SCENE_BIN_MAGIC_V11, binary::SCENE_BIN_MAGIC_V12, binary::SCENE_BIN_MAGIC_V13, binary::SCENE_BIN_MAGIC_V14, binary::SCENE_BIN_MAGIC_V15, binary::SCENE_BIN_MAGIC_V16, binary::SCENE_BIN_MAGIC_V17, binary::SCENE_BIN_MAGIC_V18, binary::SCENE_BIN_MAGIC_V19, b"MSCENE20", b"MSCENE21", b"MSCENE22", binary::SCENE_BIN_MAGIC_V23, binary::SCENE_BIN_MAGIC_V24, binary::SCENE_BIN_MAGIC_V98, SCENE_BIN_MAGIC, b"MSCENEXX"] {
        std::fs::write(&path, header).unwrap();
        assert!(matches!(load_scene_bin(&path), Err(SceneFormatError::Binary(_))));
    }
    std::fs::remove_file(path).unwrap();
}

fn render_modes_fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-render-modes/scenes/Main.mscene.ron")
}

#[test]
fn missing_camera_ids_never_resolve_and_live_entities_need_not_have_camera_components() {
    let mut fixture = load_scene_ron(&render_modes_fixture()).unwrap();
    for (name, binding) in [("WorldNear", CanvasCameraBinding::Missing(1)), ("WorldBack", CanvasCameraBinding::Entity(999))] {
        fixture.entities.iter_mut().find(|record| record.name == name).unwrap().ui_canvas.as_mut().unwrap().camera_binding = binding;
    }
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &fixture);
    assert_eq!(world.get::<UiCanvas>(entities[&20]).unwrap().camera_binding, RuntimeCanvasCameraBinding::Missing(1));
    assert_eq!(world.get::<UiCanvas>(entities[&30]).unwrap().camera_binding, RuntimeCanvasCameraBinding::Missing(999));
    let camera = entities[&1];
    let canvas = entities[&40];
    world.entity_mut(camera).insert(SceneActive(false)).remove::<Camera3D>();
    let snapshot_binding = |world: &mut World| {
        capture_scene_snapshot(world, "Missing camera").entities.into_iter()
            .find(|record| record.stable_id == canvas.to_bits()).unwrap().ui_canvas.unwrap().camera_binding
    };
    assert_eq!(snapshot_binding(&mut world), CanvasCameraBinding::Entity(camera.to_bits()));
    let recycled = world.despawn_no_free(camera).unwrap();
    world.spawn_at(recycled, (LocalTransform::IDENTITY, Camera3D::default())).unwrap();
    assert_eq!(recycled.index_u32(), camera.index_u32());
    assert_ne!(recycled, camera);
    assert_eq!(snapshot_binding(&mut world), CanvasCameraBinding::Missing(1));
    let saved = capture_scene_snapshot(&mut world, "Missing camera");
    let restored = restore_scene_snapshot(&mut world, &saved);
    assert_eq!(world.get::<UiCanvas>(restored[&canvas.to_bits()]).unwrap().camera_binding, RuntimeCanvasCameraBinding::Missing(1));
}

#[test]
fn fixed_render_modes_fixture_has_exact_bindings_and_visible_toggle_markers() {
    let path = render_modes_fixture();
    let fixture = load_scene_ron(&path).unwrap();
    let meta: me_asset::AssetMeta = ron::from_str(&std::fs::read_to_string(me_asset::AssetMeta::sidecar_path(&path)).unwrap()).unwrap();
    assert_eq!(meta.importer, me_asset::ImporterKind::Scene);
    assert!(!meta.guid.is_zero());
    let find = |name: &str| fixture.entities.iter().find(|record| record.name == name).unwrap();
    assert_eq!(find("MainCamera").stable_id, 1);
    let camera = find("MainCamera").camera.unwrap();
    assert_eq!((camera.orthographic_size, camera.clear_color, camera.pixel_perfect_2d), (3.6, [0.0, 0.0, 0.0, 1.0], None));
    assert_eq!(find("CameraCanvas").ui_canvas.unwrap().camera_binding, CanvasCameraBinding::Entity(1));
    assert_eq!(find("WorldCenter").ui_canvas.unwrap().camera_binding, CanvasCameraBinding::Unassigned);
    assert!(find("WorldNear").sibling_index < find("WorldBack").sibling_index);
    assert_eq!(find("WorldNear").translation, [-3.0, 0.0, 2.0]);
    assert_eq!(find("OuterClip").rect_transform.unwrap().rotation_degrees, 45.0);
    for clip in ["OuterClip", "InnerClip"] {
        let image = find(clip).ui_image.as_ref().unwrap();
        assert!(image.clip_children && !image.raycast_target && image.color[3] == 0.0);
    }
    let mut targets = std::collections::HashSet::new();
    for prefix in ["Center", "Back", "Near", "Camera", "Overlay"] {
        let name = format!("{prefix}Button");
        let button = find(&name).ui_button.as_ref().unwrap();
        assert_eq!([button.normal_color, button.hovered_color, button.pressed_color, button.disabled_color], [[1.0; 4]; 4]);
        let ButtonClickBinding::ToggleEntityActive { target_name } = &button.on_click else { panic!("missing marker action for {name}") };
        assert!(targets.insert(target_name));
        let marker = find(target_name);
        assert!(!marker.active);
        assert_eq!(marker.parent_id, Some(find("OverlayCanvas").stable_id));
        let rect = marker.rect_transform.unwrap();
        let image = marker.ui_image.as_ref().unwrap();
        assert_eq!(rect.anchor_min, [0.0, 1.0]);
        assert_eq!(rect.anchor_max, [0.0, 1.0]);
        assert!(rect.anchored_position[0] - rect.size_delta[0] * 0.5 >= 0.0);
        assert!(rect.anchored_position[0] + rect.size_delta[0] * 0.5 < 160.0);
        assert!(-rect.anchored_position[1] - rect.size_delta[1] * 0.5 >= 0.0);
        assert!(-rect.anchored_position[1] + rect.size_delta[1] * 0.5 < 64.0);
        assert!(!image.raycast_target && image.color[3] == 1.0);
    }
}

#[test]
fn v2_ron_preserves_the_legacy_camera_and_assigns_order_per_parent() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/legacy-v2.ron");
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
