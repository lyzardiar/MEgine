use super::*;
use crate::prefab_image_fill::{PrefabImageFillField as Field, PrefabImageRevert, merge_prefab_image_fill, prefab_image_fill_overrides, revert_prefab_image};
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog};
use me_base::{AssetGuid, ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_render::skinning_3d::SkinnedMesh3D;
use std::{collections::BTreeSet, fs, path::PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/image_fill_v21.ron")
}

struct TempScene(PathBuf);

impl TempScene {
    fn new(test: &str, ext: &str) -> Self {
        let root = std::env::var_os("CARGO_TARGET_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        Self(root.join(format!("mengine-image-fill-{}-{test}.{ext}", std::process::id())))
    }
}

impl Drop for TempScene {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn gauge(scene: &SceneAsset) -> &UiImage {
    scene.entities.iter().find(|rec| rec.stable_id == 23).unwrap().ui_image.as_ref().unwrap()
}

fn amount(amount: f32) -> ImageFillConfig { ImageFillConfig { amount, ..ImageFillConfig::DEFAULT } }

fn apply_image(log: &mut TransactionLog, world: &mut World, entity: Entity, edit: CanvasComponentEdit) {
    let ops = vec![SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(edit) }];
    log.apply(world, TransactionBatch { label: "Edit Image".into(), ops }).unwrap();
}

#[test]
fn image_fill_reads_original_mscene21_and_preserves_sprite_and_skin_bindings() {
    // Written by the unchanged MSCENE21 writer at af8b921 from the adjacent RON.
    let old = fixture().with_extension("bin");
    let bytes = fs::read(&old).unwrap();
    assert!(bytes.starts_with(b"MSCENE21"));
    let scene = load_scene_bin(&old).unwrap();
    assert_eq!(scene, load_scene_ron(&fixture()).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.physics_2d.gravity, [0.0, -7.5]);
    let image = gauge(&scene);
    assert_eq!(image.fill, ImageFillConfig::DEFAULT);
    assert_eq!(image.sprite_guid, Some(AssetGuid::from_bytes([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16])));
    assert_eq!((image.sprite_path.as_str(), image.sprite_slice_id, image.draw_mode), ("assets/Gauge.png", 37, SpriteDrawMode::Tiled));
    assert_eq!((image.color, image.corner_radius, image.preserve_aspect, image.clip_children, image.raycast_target), ([0.25, 0.5, 0.75, 0.875], 9.5, true, true, false));

    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(world.get::<ParentEntity>(ids[&23]).unwrap().0, ids[&11]);
    assert_eq!(world.get::<SiblingIndex>(ids[&23]).unwrap().0, 4);
    assert_eq!(world.get::<SiblingIndex>(ids[&29]).unwrap().0, 1);
    let sprite = world.get::<SpriteRenderer>(ids[&29]).unwrap();
    assert_eq!((sprite.sprite_guid, sprite.sprite_slice_id, sprite.draw_mode, sprite.size), (Some(AssetGuid::from_bytes([2; 16])), 15, SpriteDrawMode::Sliced, Some([2.0, 4.0])));
    assert_eq!((sprite.sorting_layer.as_str(), sprite.order_in_layer, sprite.light_mode, sprite.flip_y), ("Actors", -7, me_render::LightMode2D::Unlit, true));
    let arm = world.get::<SpriteSkin2D>(ids[&29]).unwrap();
    assert_eq!((arm.enabled, arm.rig_guid, arm.rig_path.as_str()), (false, Some(AssetGuid::from_bytes([3; 16])), "assets/Arm.rig.ron"));
    let robot = world.get::<SkinnedMesh3D>(ids[&31]).unwrap();
    assert_eq!((robot.model_guid, robot.model_path.as_str(), robot.skin_index, robot.clip_name.as_str()), (Some(AssetGuid::from_bytes([4; 16])), "assets/Robot.glb", 2, "Walk"));
    assert_eq!((robot.playing, robot.looping, robot.speed, robot.initial_time), (true, false, 1.25, 0.75));
    assert_eq!(fs::read(old).unwrap(), bytes);
}

#[test]
fn image_fill_ron_default_keys_and_partial_config_roundtrip_through_current_binary() {
    let old_ron = fs::read_to_string(fixture()).unwrap();
    let old: SceneAsset = ron::from_str(&old_ron).unwrap();
    assert!(gauge(&old).fill.is_default());
    let path = TempScene::new("roundtrip", "ron");
    for mode in [SpriteDrawMode::Simple, SpriteDrawMode::Sliced, SpriteDrawMode::Tiled, SpriteDrawMode::Filled] {
        let mut scene = old.clone();
        scene.entities[1].ui_image.as_mut().unwrap().draw_mode = mode;
        save_scene_ron(&path.0, &scene).unwrap();
        assert!(!fs::read_to_string(&path.0).unwrap().contains("fill:"));
        assert_eq!(gauge(&load_scene_ron(&path.0).unwrap()).draw_mode, mode);
    }

    let partial = old_ron.replace("schema_version: 21,", "schema_version: 22,")
        .replace("draw_mode: Tiled,", "draw_mode: Filled, fill: (amount: 0.25),");
    fs::write(&path.0, partial).unwrap();
    let scene = load_scene_ron(&path.0).unwrap();
    assert_eq!(gauge(&scene).fill, amount(0.25));
    assert_eq!(gauge(&scene).draw_mode, SpriteDrawMode::Filled);
    let mut hidden = scene.clone();
    hidden.entities[1].ui_image.as_mut().unwrap().draw_mode = SpriteDrawMode::Simple;
    save_scene_ron(&path.0, &hidden).unwrap();
    assert!(fs::read_to_string(&path.0).unwrap().contains("fill:"));
    assert_eq!(load_scene_ron(&path.0).unwrap(), hidden);

    let binary = TempScene::new("roundtrip", "bin");
    save_scene_bin(&binary.0, &scene).unwrap();
    assert!(fs::read(&binary.0).unwrap().starts_with(SCENE_BIN_MAGIC));
    let reloaded = load_scene_bin(&binary.0).unwrap();
    assert_eq!(reloaded, scene);
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &reloaded);
    assert_eq!(world.get::<UiImage>(ids[&23]), Some(gauge(&scene)));
    let captured = capture_scene_document(&mut world, "Captured");
    assert_eq!(gauge(&captured), gauge(&scene));
}

#[test]
fn image_fill_normalizes_invalid_values_on_ron_load_save_capture_and_spawn() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, UiImage::default())).id();
    let ron_path = TempScene::new("normalize", "ron");
    let binary_path = TempScene::new("normalize", "bin");
    for (input, expected) in [(f32::NAN, 0.0_f32), (-0.0, 0.0), (f32::NEG_INFINITY, 0.0), (f32::INFINITY, 1.0), (1.25, 1.0)] {
        let config = ImageFillConfig { method: ImageFillMethod::Horizontal, origin: u8::MAX, amount: input, clockwise: false };
        world.get_mut::<UiImage>(entity).unwrap().fill = config;
        let mut scene = capture_scene_document(&mut world, "Invalid fill");
        assert_eq!(scene.entities[0].ui_image.as_ref().unwrap().fill.amount.to_bits(), expected.to_bits());
        scene.entities[0].ui_image.as_mut().unwrap().fill = config;

        fs::write(&ron_path.0, ron::to_string(&scene).unwrap()).unwrap();
        let from_ron = load_scene_ron(&ron_path.0).unwrap();
        save_scene_ron(&ron_path.0, &scene).unwrap();
        let written_ron: SceneAsset = ron::from_str(&fs::read_to_string(&ron_path.0).unwrap()).unwrap();
        save_scene_bin(&binary_path.0, &scene).unwrap();
        let bytes = fs::read(&binary_path.0).unwrap();
        let written_bin = rkyv::from_bytes::<SceneAsset, rkyv::rancor::Error>(&bytes[8..]).unwrap();
        for saved in [from_ron, written_ron, written_bin] {
            let fill = saved.entities[0].ui_image.as_ref().unwrap().fill;
            assert_eq!((fill.method, fill.origin, fill.amount.to_bits(), fill.clockwise), (ImageFillMethod::Horizontal, 1, expected.to_bits(), false));
        }

        let mut spawned = World::new();
        let ids = restore_scene_snapshot(&mut spawned, &scene);
        let fill = spawned.get::<UiImage>(ids[&scene.entities[0].stable_id]).unwrap().fill;
        assert_eq!((fill.origin, fill.amount.to_bits(), fill.clockwise), (1, expected.to_bits(), false));
    }
}

#[test]
fn image_fill_prefab_keys_merge_independently_and_spawn_by_source_record_id() {
    let mut prefab: PrefabAsset = ron::from_str(&fs::read_to_string(fixture()).unwrap()).unwrap();
    let mut sibling = prefab.entities[1].clone();
    sibling.stable_id = 27;
    prefab.entities.push(sibling);
    let mut keys = BTreeSet::from([Field::Amount.key().to_owned(), "ui_image.color".to_owned()]);
    let local = ImageFillConfig { method: ImageFillMethod::Radial90, origin: 2, amount: 0.35, clockwise: false };
    let upstream = ImageFillConfig { method: ImageFillMethod::Radial180, origin: 3, amount: 0.8, clockwise: true };
    prefab.entities[1].ui_image.as_mut().unwrap().fill = upstream;
    let original = prefab.entities[1].ui_image.clone().unwrap();
    assert!(prefab.merge_image_fill_overrides(23, local, &mut keys));
    assert!(!prefab.merge_image_fill_overrides(11, local, &mut keys));
    let merged = prefab.entities[1].ui_image.as_ref().unwrap();
    assert_eq!(merged, &UiImage { fill: ImageFillConfig { amount: 0.35, ..upstream }, ..original.clone() });
    assert!(prefab.entities[4].ui_image.as_ref().unwrap().fill.is_default());

    let mut world = World::new();
    let spawned = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    let fills: Vec<_> = spawned.iter().filter_map(|&entity| world.get::<UiImage>(entity)).collect();
    assert_eq!(fills.len(), 2);
    assert!(fills.iter().any(|&image| image == merged));
    assert_eq!(prefab_image_fill_overrides(upstream, merged.fill).collect::<Vec<_>>(), [Field::Amount]);

    let all_keys: Vec<_> = Field::ALL.into_iter().map(Field::key).collect();
    assert_eq!(all_keys, ["ui_image.fill.method", "ui_image.fill.origin", "ui_image.fill.amount", "ui_image.fill.clockwise"]);
    assert!(Field::ALL.into_iter().all(|field| Field::from_key(field.key()) == Some(field)));
    assert_eq!(Field::from_key("ui_image.fill"), None);
    assert_eq!(prefab_image_fill_overrides(upstream, local).collect::<Vec<_>>(), Field::ALL);
    for (field, expected) in [
        (Field::Method, ImageFillConfig { method: local.method, ..upstream }),
        (Field::Origin, ImageFillConfig { origin: local.origin, ..upstream }),
        (Field::Amount, ImageFillConfig { amount: local.amount, ..upstream }),
        (Field::Clockwise, ImageFillConfig { clockwise: local.clockwise, ..upstream }),
    ] {
        let mut keys = BTreeSet::from([field.key().to_owned()]);
        assert_eq!(merge_prefab_image_fill(upstream, local, &mut keys), expected);
        assert_eq!(prefab_image_fill_overrides(upstream, expected).collect::<Vec<_>>(), [field]);
        let source = UiImage { fill: upstream, ..UiImage::default() };
        let instance = UiImage { fill: expected, ..source.clone() };
        let Some(CanvasComponentEdit::Image(Some(reverted))) = revert_prefab_image(Some(&source), Some(&instance), PrefabImageRevert::Field(field)) else {
            panic!("expected a UI Image edit for {field:?}");
        };
        assert_eq!(reverted, source);
    }
    assert_eq!(merge_prefab_image_fill(ImageFillConfig { amount: 0.35, ..upstream }, local, &mut keys).amount, 0.35);
    assert_eq!(keys, BTreeSet::from(["ui_image.color".to_owned()]));

    let source = ImageFillConfig { origin: 3, ..ImageFillConfig::DEFAULT };
    let clamped = ImageFillConfig { method: ImageFillMethod::Horizontal, origin: 1, ..ImageFillConfig::DEFAULT };
    assert_eq!(prefab_image_fill_overrides(source, clamped).collect::<Vec<_>>(), [Field::Method]);
}

#[test]
fn image_fill_prefab_revert_edits_undo_and_restore_component_presence() {
    let source = UiImage { fill: amount(0.5), ..UiImage::default() };
    let instance = UiImage { draw_mode: SpriteDrawMode::Simple, sprite_path: "assets/Missing.png".into(), sprite_slice_id: 37,
        fill: ImageFillConfig { method: ImageFillMethod::Vertical, origin: 1, amount: 0.25, clockwise: false }, ..UiImage::default() };
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, instance.clone())).id();
    let mut log = TransactionLog::default();

    let edit = revert_prefab_image(Some(&source), Some(&instance), PrefabImageRevert::Field(Field::Amount)).unwrap();
    apply_image(&mut log, &mut world, entity, edit);
    let reverted = UiImage { fill: ImageFillConfig { amount: 0.5, ..instance.fill }, ..instance.clone() };
    assert_eq!(world.get::<UiImage>(entity), Some(&reverted));
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&instance));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&reverted));
    assert!(revert_prefab_image(Some(&source), Some(&reverted), PrefabImageRevert::Field(Field::Amount)).is_none());

    let whole = revert_prefab_image(Some(&source), Some(&reverted), PrefabImageRevert::Component).unwrap();
    apply_image(&mut log, &mut world, entity, whole);
    assert_eq!(world.get::<UiImage>(entity), Some(&source));
    let remove = revert_prefab_image(None, Some(&source), PrefabImageRevert::Component).unwrap();
    apply_image(&mut log, &mut world, entity, remove);
    assert!(world.get::<UiImage>(entity).is_none());
    let add = revert_prefab_image(Some(&source), None, PrefabImageRevert::Component).unwrap();
    apply_image(&mut log, &mut world, entity, add);
    assert_eq!(world.get::<UiImage>(entity), Some(&source));
}

#[test]
fn image_fill_image_transaction_normalizes_but_keeps_hidden_authored_fields() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, UiImage::default())).id();
    let mut log = TransactionLog::default();
    let image = UiImage { draw_mode: SpriteDrawMode::Tiled, sprite_path: "assets/missing.png".into(), sprite_slice_id: 28,
        fill: ImageFillConfig { method: ImageFillMethod::Vertical, origin: 3, amount: -0.0, clockwise: false }, ..UiImage::default() };
    apply_image(&mut log, &mut world, entity, CanvasComponentEdit::Image(Some(image.clone())));
    let normalized = UiImage { fill: ImageFillConfig { origin: 1, amount: 0.0, ..image.fill }, ..image };
    assert_eq!(world.get::<UiImage>(entity), Some(&normalized));
    assert_eq!(world.get::<UiImage>(entity).unwrap().fill.amount.to_bits(), 0);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&UiImage::default()));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&normalized));

    let authoring = capture_scene_snapshot(&mut world, "Before Play");
    let history = (log.undo_labels(), log.redo_labels());
    world.get_mut::<UiImage>(entity).unwrap().fill = ImageFillConfig::DEFAULT;
    let restored = restore_scene_snapshot(&mut world, &authoring);
    log.rebind_scene_entities(&restored);
    assert_eq!((log.undo_labels(), log.redo_labels()), history);
    assert_eq!(world.get::<UiImage>(restored[&entity.to_bits()]), Some(&normalized));
}
