use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_scene::{AspectRatioFitMode, CanvasComponentEdit, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, RectTransform, SCENE_SCHEMA_VERSION,
    SceneAsset, SceneOp, TextLinkClickBinding, TransactionBatch, TransactionLog, UiText, UiTextLinks, UiTextOverflow as Mode, capture_scene_document,
    capture_scene_snapshot, capture_scene_subtree, instantiate_linked_prefab, restore_scene_snapshot, save_scene_bin};
use me_scene::prefab_diff::{PrefabDifferenceKind, PrefabFieldId, PrefabFieldValue, diff_prefab_instance};
use me_scene::transaction::{NOOP_TRANSACTION_ID, PrefabApplyScope, commit_prefab_apply, preview_prefab_apply};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

const LEGACY_RON: &str = include_str!("../../me-scene/tests/fixtures/canvas_text_overflow_v41.ron");
const LEGACY_BIN: &[u8] = include_bytes!("../../me-scene/tests/fixtures/canvas_text_overflow_v41.bin");
const PREFAB_FIELD: &str = "ui_text.overflow";

fn scratch(case: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/canvas-text-overflow/subtask_9ec542b5/{case}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn legacy_scene() -> SceneAsset {
    load_scene_ron(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/canvas_text_overflow_v41.ron")).unwrap()
}

fn edit(log: &mut TransactionLog, world: &mut World, entity: Entity, mode: Option<Mode>) -> u64 {
    log.apply(world, TransactionBatch { label: "Change text overflow".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::TextOverflow(mode)) },
    ] }).unwrap().0
}

#[test]
fn text_overflow_legacy_ron_and_original_mscene41_load_as_legacy_and_play_without_writing() {
    let root = scratch("legacy");
    let ron = root.join("legacy.mscene.ron");
    let bin = root.join("legacy.mscene.bin");
    let ron_meta = AssetMeta::sidecar_path(&ron);
    let bin_meta = AssetMeta::sidecar_path(&bin);
    fs::write(&ron, LEGACY_RON).unwrap();
    fs::write(&bin, LEGACY_BIN).unwrap();
    fs::write(&ron_meta, b"original RON meta").unwrap();
    fs::write(&bin_meta, b"original BIN meta").unwrap();
    assert_eq!(&LEGACY_BIN[..8], b"MSCENE41");
    let from_ron = load_scene_ron(&ron).unwrap();
    assert_eq!(from_ron, load_scene_bin(&bin).unwrap());
    assert_eq!(from_ron.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(from_ron.entities[0].aspect_ratio_fitter.unwrap().mode, AspectRatioFitMode::WidthControlsHeight);
    assert!(from_ron.entities.iter().all(|row| row.ui_text_overflow.is_none()));
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &from_ron);
    let label = world.get::<UiText>(entities[&10]).unwrap();
    assert_eq!(label.text, "A<link=\"claim\">中<sprite=coin>B</link>…");
    assert_eq!(label.font.as_ref().unwrap().path, "assets/fonts/primary.ttf");
    assert_eq!(label.fallback_fonts[0].path, "assets/fonts/fallback.ttf");
    assert_eq!(label.inline_sprite_bindings[0].key, "coin");
    assert_eq!(label.inline_sprite_bindings[0].alt, "金币");
    assert!(label.rich_text && label.inline_sprites_enabled);
    assert_eq!(world.get::<UiTextLinks>(entities[&10]).unwrap().on_link_click, TextLinkClickBinding::ScriptCallback { fn_name: "claim_reward".into() });
    assert!(!world.get::<UiText>(entities[&11]).unwrap().rich_text);
    let play = capture_scene_snapshot(&mut world, "Play");
    let restored = restore_scene_snapshot(&mut world, &play);
    for id in [10, 11] { assert!(world.get::<Mode>(restored[&entities[&id].to_bits()]).is_none()); }
    assert_eq!(fs::read(ron).unwrap(), LEGACY_RON.as_bytes());
    assert_eq!(fs::read(bin).unwrap(), LEGACY_BIN);
    assert_eq!(fs::read(ron_meta).unwrap(), b"original RON meta");
    assert_eq!(fs::read(bin_meta).unwrap(), b"original BIN meta");
}

#[test]
fn text_overflow_new_ron_and_binary_preserve_modes_and_canonicalize_legacy() {
    let root = scratch("reopen");
    let ron = root.join("scene.mscene.ron");
    let bin = root.join("scene.mscene.bin");
    let mut world = World::new();
    let mut original = legacy_scene();
    let entities = restore_scene_snapshot(&mut world, &original);
    world.entity_mut(entities[&10]).insert(Mode::Clip);
    world.entity_mut(entities[&11]).insert(Mode::Ellipsis);
    let captured = capture_scene_document(&mut world, &original.name);
    original.entities[0].ui_text_overflow = Some(Mode::Clip);
    original.entities[1].ui_text_overflow = Some(Mode::Ellipsis);
    assert_eq!(captured, original);
    save_scene_ron(&ron, &captured).unwrap();
    save_scene_bin(&bin, &captured).unwrap();
    assert_eq!(&fs::read(&bin).unwrap()[..8], format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes());
    for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(reopened, original);
        let ids = restore_scene_snapshot(&mut world, &reopened);
        assert_eq!(world.get::<Mode>(ids[&10]), Some(&Mode::Clip));
        assert_eq!(world.get::<Mode>(ids[&11]), Some(&Mode::Ellipsis));
    }
    let mut explicit = captured;
    explicit.entities[0].ui_text_overflow = Some(Mode::Legacy);
    save_scene_ron(&ron, &explicit).unwrap();
    save_scene_bin(&bin, &explicit).unwrap();
    let raw = fs::read_to_string(&ron).unwrap();
    assert_eq!(raw.matches("ui_text_overflow").count(), 1);
    explicit.entities[0].ui_text_overflow = None;
    assert_eq!(load_scene_ron(&ron).unwrap(), explicit);
    assert_eq!(load_scene_bin(&bin).unwrap(), explicit);
    let input = raw.replace("Some(Ellipsis)", "Some(Legacy)");
    let explicit_ron: SceneAsset = ron::from_str(&input).unwrap();
    assert!(explicit_ron.entities.iter().all(|row| row.ui_text_overflow.is_none()));
    let output = me_scene::format::encode_scene_bin(&explicit).unwrap();
    assert_eq!(fs::read(bin).unwrap(), output);
}

#[test]
fn text_overflow_undo_redo_play_restore_and_copy_keep_the_authored_mode() {
    let mut world = World::new();
    let original = legacy_scene();
    let label = restore_scene_snapshot(&mut world, &original)[&10];
    let text = world.get::<UiText>(label).unwrap().clone();
    let rect = *world.get::<RectTransform>(label).unwrap();
    let mut log = TransactionLog::default();
    for next in [None, Some(Mode::Legacy)] {
        assert_eq!(edit(&mut log, &mut world, label, next), NOOP_TRANSACTION_ID);
    }
    for next in [Mode::Clip, Mode::Ellipsis, Mode::Legacy] {
        let before = log.undo_len();
        assert_ne!(edit(&mut log, &mut world, label, Some(next)), NOOP_TRANSACTION_ID);
        assert_eq!(log.undo_len(), before + 1);
        assert_eq!(edit(&mut log, &mut world, label, Some(next)), NOOP_TRANSACTION_ID);
        assert_eq!(log.undo_len(), before + 1);
    }
    assert!(world.get::<Mode>(label).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Mode>(label), Some(&Mode::Ellipsis));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Mode>(label), Some(&Mode::Clip));
    assert_eq!(edit(&mut log, &mut world, label, Some(Mode::Clip)), NOOP_TRANSACTION_ID);
    let history = (log.undo_len(), log.redo_len());
    assert_eq!(history, (1, 2));
    let play = capture_scene_snapshot(&mut world, "Play");
    world.entity_mut(label).insert(Mode::Ellipsis);
    world.get_mut::<UiText>(label).unwrap().text.clear();
    world.get_mut::<RectTransform>(label).unwrap().size_delta = [20.0, 8.0];
    let restored = restore_scene_snapshot(&mut world, &play);
    log.rebind_scene_entities(&restored);
    let label = restored[&label.to_bits()];
    assert_eq!((log.undo_len(), log.redo_len()), history);
    assert_eq!(world.get::<Mode>(label), Some(&Mode::Clip));
    assert_eq!(world.get::<UiText>(label), Some(&text));
    assert_eq!(world.get::<RectTransform>(label), Some(&rect));
    let subtree = capture_scene_subtree(&mut world, label).unwrap();
    let mut copy_log = TransactionLog::default();
    let (_, copied) = copy_log.apply(&mut world, TransactionBatch { label: "Copy label".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] },
    ] }).unwrap();
    assert_eq!(world.get::<Mode>(copied[0]), Some(&Mode::Clip));
    assert_eq!(world.get::<UiText>(copied[0]), Some(&text));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<Mode>(label), Some(&Mode::Ellipsis));
    log.redo(&mut world).unwrap();
    assert!(world.get::<Mode>(label).is_none());
    for _ in 0..3 { log.undo(&mut world).unwrap(); }
    assert!(world.get::<Mode>(label).is_none());
    assert_eq!(world.get::<UiText>(label), Some(&text));
}

#[test]
fn text_overflow_prefab_is_one_field_and_applies_to_source_and_siblings() {
    let root = scratch("prefab");
    let relative = "assets/Label.prefab.ron";
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let meta = include_bytes!("../../../assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron.meta");
    fs::write(AssetMeta::sidecar_path(&path), meta).unwrap();
    let mut base = legacy_scene();
    base.entities.truncate(1);
    let prefab = PrefabAsset { schema_version: 41, name: base.name, entities: base.entities };
    fs::write(&path, ron::to_string(&prefab).unwrap()).unwrap();
    let guid = AssetMeta::read(&path, relative, ImporterKind::Prefab).unwrap().guid;
    let source = PrefabSourceRef { guid: Some(guid), path: relative.into() };
    let mut world = World::new();
    let left = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let right = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap()[0];
    let mut log = TransactionLog::default();
    let field: PrefabFieldId = PREFAB_FIELD.parse().unwrap();
    for mode in [Mode::Clip, Mode::Ellipsis, Mode::Legacy] {
        assert_ne!(edit(&mut log, &mut world, left, Some(mode)), NOOP_TRANSACTION_ID);
        assert_eq!(edit(&mut log, &mut world, left, Some(mode)), NOOP_TRANSACTION_ID);
        let live = capture_scene_document(&mut world, "Instances");
        let row = live.entities.iter().find(|row| row.prefab_link.as_ref().is_some_and(|link| link.overridden_fields.contains(PREFAB_FIELD))).unwrap();
        let disk: PrefabAsset = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let differences = diff_prefab_instance(row, Some(&disk.entities[0]), &HashMap::new()).unwrap();
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0].field.as_str(), PREFAB_FIELD);
        assert_eq!(differences[0].kind, PrefabDifferenceKind::Field);
        let preview = preview_prefab_apply(&mut world, &root, left, PrefabApplyScope::Field(field.clone())).unwrap();
        assert_eq!(preview.items().len(), 1);
        assert_eq!(preview.items()[0].after.as_ref().map(PrefabFieldValue::decode::<Mode>).unwrap().unwrap(), mode);
        assert_eq!(commit_prefab_apply(&mut world, &root, &preview).unwrap(), 1);
        let expected = (mode != Mode::Legacy).then_some(mode);
        let disk: PrefabAsset = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(disk.entities[0].ui_text_overflow, expected);
        assert_eq!(disk.entities[0].ui_text, prefab.entities[0].ui_text);
        assert_eq!(disk.entities[0].ui_text_links, prefab.entities[0].ui_text_links);
        for entity in [left, right] {
            assert_eq!(world.get::<Mode>(entity).copied(), expected);
            assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());
        }
    }
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta);
}
