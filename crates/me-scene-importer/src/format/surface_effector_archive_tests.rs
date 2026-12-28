use super::*;
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog};
use me_asset::{AssetMeta, ImporterKind};
use std::fs;

const OLD_RON: &str = include_str!("../../../me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.ron");
const OLD_BIN: &[u8] = include_bytes!("../../../me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.bin");
const PREDECESSOR_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/surface_effector_legacy_v65.bin");
const MAINLINE_TRIGGER_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/surface_effector_mainline_v66.bin");
const MAINLINE_GRADIENT_TRIGGER_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/surface_effector_mainline_v67.bin");

fn artifact_dir(label: &str) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/task_d11feff4/{label}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

fn edit(entity: Entity, label: &str, value: Option<SurfaceEffector2D>) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::SurfaceEffector2D(value)),
    }] }
}

#[test]
fn surface_effector_archive_opens_frozen_scenes_and_preserves_source_and_meta() {
    let root = artifact_dir("legacy");
    let source = root.join("legacy.mscene.ron");
    fs::write(&source, OLD_RON).unwrap();
    let meta = AssetMeta::for_path("legacy.mscene.ron", ImporterKind::Scene);
    meta.write(&source).unwrap();
    let meta_path = AssetMeta::sidecar_path(&source);
    let meta_bytes = fs::read(&meta_path).unwrap();
    assert!(PREDECESSOR_BIN.starts_with(b"MSCENE65"));
    assert!(OLD_BIN.starts_with(b"MSCENE61"));
    let ron = load_scene_ron(&source).unwrap();
    assert_eq!(ron.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(ron.entities.len(), 5);
    assert!(ron.entities.iter().all(|entity| entity.surface_effector_2d.is_none()));
    let mut world = World::new();
    let play = |world: &mut World, scene: &SceneAsset| {
        try_restore_scene_snapshot(world, scene).unwrap();
        let play = capture_scene_snapshot(world, &scene.name);
        try_restore_scene_snapshot(world, &play).unwrap();
        assert_eq!(world.query::<&SurfaceEffector2D>().iter(world).count(), 0);
    };
    play(&mut world, &ron);
    for (name, bytes, schema) in [("legacy61.mscene.bin", OLD_BIN, 61u32), ("legacy65.mscene.bin", PREDECESSOR_BIN, 65u32)] {
        let path = root.join(name);
        fs::write(&path, bytes).unwrap();
        let migrated = binary::load_scene_bin(&path).unwrap();
        let mut expected = ron.clone();
        if schema != 61 {
            for row in &mut expected.entities {
                if let Some(link) = &mut row.prefab_link {
                    link.overridden_fields.remove("@components-before-95.61");
                    link.overridden_fields.insert(format!("@components-before-95.{schema}"));
                }
            }
        }
        assert_eq!(migrated, expected);
        play(&mut world, &migrated);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(fs::read(&source).unwrap(), OLD_RON.as_bytes());
    assert_eq!(fs::read(&meta_path).unwrap(), meta_bytes);
    save_scene_ron(&source, &ron).unwrap();
    let saved = fs::read_to_string(&source).unwrap();
    assert_eq!(ron::from_str::<SceneAsset>(&saved).unwrap().schema_version, SCENE_SCHEMA_VERSION);
    assert!(!saved.contains("surface_effector_2d"));
    assert_eq!(load_scene_ron(&source).unwrap(), ron);
    assert_eq!(fs::read(&meta_path).unwrap(), meta_bytes);
    assert_eq!(AssetMeta::read(&source, "legacy.mscene.ron", ImporterKind::Scene).unwrap().guid, meta.guid);
}

#[test]
fn surface_effector_archive_reads_mainline_event_trigger_and_roundtrips_combined_layout() {
    use crate::{UiImageGradientDirection, UiImageLinearGradient};

    let gradient = UiImageLinearGradient {
        direction: UiImageGradientDirection::Vertical, reverse: true,
        start_color: [0.125, 0.25, 0.5, 0.75], end_color: [0.625, 0.875, 0.375, 0.5],
    };
    for (label, magic, bytes, expected_gradient) in [
        ("mainline-v66", b"MSCENE66", MAINLINE_TRIGGER_BIN, None),
        ("mainline-v67", b"MSCENE67", MAINLINE_GRADIENT_TRIGGER_BIN, Some(gradient)),
    ] {
        assert!(bytes.starts_with(magic));
        assert_mainline_bindings_roundtrip(label, bytes, expected_gradient);
    }
}

fn assert_mainline_bindings_roundtrip(label: &str, bytes: &[u8], expected_gradient: Option<crate::UiImageLinearGradient>) {
    use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, UiEventTrigger};

    let mut scene = binary::decode_scene_bin(bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|record| record.surface_effector_2d.is_none()));
    let owner = scene.entities.iter_mut().find(|record| record.stable_id == 101).unwrap();
    assert_eq!(owner.ui_image.as_ref().and_then(|image| image.linear_gradient), expected_gradient);
    let trigger = owner.ui_event_trigger.clone().unwrap();
    assert!(trigger.click_to_focus);
    assert_eq!(trigger.pointer_click.len(), 3);
    assert_eq!((trigger.pointer_click[0].target, trigger.pointer_click[0].slot_id, trigger.pointer_click[0].method.as_str()),
        (CanvasEntityBinding::Entity(202), Some(3), "third"));
    assert_eq!(trigger.pointer_click[1], Default::default());
    assert_eq!(trigger.pointer_click[2].target, CanvasEntityBinding::Entity(101));
    assert_eq!(trigger.focus_gained[0].target, CanvasEntityBinding::Missing(202));
    let authored = SurfaceEffector2D { enabled: true, speed: -1.25, affect_layers: 0x8000_0002 };
    owner.surface_effector_2d = Some(authored);

    let root = artifact_dir(label);
    let ron = root.join("combined.mscene.ron");
    save_scene_ron(&ron, &scene).unwrap();
    let reopened = load_scene_ron(&ron).unwrap();
    assert_eq!(reopened, scene);
    let bytes = binary::encode_scene_bin(&reopened).unwrap();
    assert!(bytes.starts_with(SCENE_BIN_MAGIC));
    let cooked = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(cooked, scene);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &cooked).unwrap();
    assert_eq!(world.get::<SurfaceEffector2D>(ids[&101]), Some(&authored));
    assert_eq!(world.get::<UiImage>(ids[&101]).and_then(|image| image.linear_gradient), expected_gradient);
    let live = world.get::<UiEventTrigger>(ids[&101]).unwrap();
    assert_eq!(live.pointer_click[0].target.resolve(&world), Some(ids[&202]));
    assert_eq!(live.pointer_click[2].target.resolve(&world), Some(ids[&101]));
    assert_eq!(live.focus_gained[0].target, RuntimeCanvasEntityBinding::Missing(202));
}

#[test]
fn surface_effector_archive_roundtrips_author_fields_through_cook_and_play_snapshot() {
    let root = artifact_dir("roundtrip");
    let source = root.join("surface.mscene.ron");
    let cooked = root.join("surface.mscene.bin");
    let mut scene = decode_scene_ron(OLD_RON).unwrap();
    let authored = SurfaceEffector2D { enabled: false, speed: -1.25, affect_layers: 0x8000_0002 };
    scene.entities[0].surface_effector_2d = Some(authored);
    scene.entities[1].surface_effector_2d = Some(SurfaceEffector2D { enabled: true, speed: f32::INFINITY, affect_layers: 0 });
    save_scene_ron(&source, &scene).unwrap();
    let reopened = load_scene_ron(&source).unwrap();
    assert_eq!(reopened.entities[0].surface_effector_2d, Some(authored));
    assert_eq!(reopened.entities[1].surface_effector_2d, Some(SurfaceEffector2D { enabled: true, speed: 0.0, affect_layers: 0 }));
    binary::save_scene_bin(&cooked, &reopened).unwrap();
    let cooked_bytes = fs::read(&cooked).unwrap();
    assert!(cooked_bytes.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(binary::decode_scene_bin(&binary::encode_scene_bin(&scene).unwrap()).unwrap(), reopened);
    assert_eq!(binary::load_scene_bin(&cooked).unwrap(), reopened);
    for scene in [reopened, binary::load_scene_bin(&cooked).unwrap()] {
        let mut world = World::new();
        let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
        let entity = ids[&1];
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&authored));
        let mut history = TransactionLog::default();
        let edited = SurfaceEffector2D { enabled: true, ..authored };
        history.apply(&mut world, edit(entity, "Enable", Some(edited))).unwrap();
        let play = capture_scene_snapshot(&mut world, "Play");
        world.entity_mut(entity).insert(SurfaceEffector2D { speed: 7.0, ..edited });
        let restored = try_restore_scene_snapshot(&mut world, &play).unwrap();
        history.rebind_scene_entities(&restored);
        let entity = restored[&entity.to_bits()];
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&edited));
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&authored));
        history.redo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&edited));
    }
}

#[test]
fn surface_effector_archive_transactions_restore_fields_and_deleted_subtree() {
    let mut world = World::new();
    let parent = world.spawn((SceneName("Root".into()), LocalTransform::IDENTITY)).id();
    let child = world.spawn((SceneName("Belt".into()), LocalTransform::IDENTITY, ParentEntity(parent))).id();
    let mut history = TransactionLog::default();
    let add = SurfaceEffector2D::default();
    let speed = SurfaceEffector2D { speed: -1000.0, ..add };
    let mask = SurfaceEffector2D { affect_layers: 0x8000_0000, ..speed };
    for (label, input, before, after) in [
        ("Add", Some(add), None, Some(add)),
        ("Speed", Some(SurfaceEffector2D { speed: -1500.0, ..add }), Some(add), Some(speed)),
        ("Layers", Some(mask), Some(speed), Some(mask)),
        ("Remove", None, Some(mask), None),
    ] {
        history.apply(&mut world, edit(child, label, input)).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), after);
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), before);
        history.redo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), after);
    }
    history.undo(&mut world).unwrap();
    history.apply(&mut world, TransactionBatch { label: "Delete subtree".into(), ops: [child, parent].map(|entity| SceneOp::Despawn { entity_bits: entity.to_bits() }).into() }).unwrap();
    assert!(world.get_entity(child).is_err() && world.get_entity(parent).is_err());
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    let belt = *restored.iter().find(|&&entity| world.get::<SurfaceEffector2D>(entity).is_some()).unwrap();
    let root = world.get::<ParentEntity>(belt).unwrap().0;
    assert!(restored.contains(&root));
    assert_eq!(world.get::<SurfaceEffector2D>(belt), Some(&mask));
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(belt).is_err() && world.get_entity(root).is_err());
}
