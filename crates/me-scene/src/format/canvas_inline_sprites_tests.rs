use super::*;
use crate::{CanvasComponentEdit as Edit, InlineSpriteBinding, InlineSpriteBindingError as BindingError, InlineSpriteRef, SceneOp, TransactionBatch, TransactionLog, TxError, capture_scene_subtree, scene_record_id};
use crate::prefab_diff::{PrefabFieldId, PrefabFieldValue, read_prefab_field, write_prefab_field};
use crate::transaction::NOOP_TRANSACTION_ID;

const INLINE_LINK: &str = include_str!("../../../../assets/canvas-text-inline-sprites/assets/scenes/InlineLink.mscene.ron");

fn binding(key: &str) -> InlineSpriteBinding {
    InlineSpriteBinding { key: key.into(), sprite: InlineSpriteRef { guid: None, path: "assets/Sprites/Geometry.png".into(), slice_id: 1 },
        width_em: 0.8, height_em: 0.6, alt: "金币".into() }
}

fn edit(entity: Entity, text: UiText) -> TransactionBatch {
    TransactionBatch { label: "Inline sprite".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(Edit::Text(Some(text))) },
    ] }
}

#[test]
fn canvas_inline_sprites_default_to_literal_and_read_shared_link_fixture() {
    let literal: UiText = ron::from_str(r#"(text: "<sprite=coin>")"#).unwrap();
    assert_eq!(literal.text, "<sprite=coin>");
    assert!(!literal.inline_sprites_enabled && literal.inline_sprite_bindings.is_empty());
    assert!(!ron::to_string(&literal).unwrap().contains("inline_sprite"));

    let slot: InlineSpriteBinding = ron::from_str("(key: \"coin\")").unwrap();
    assert_eq!((slot.width_em, slot.height_em, slot.alt.as_str()), (1.0, 1.0, ""));
    let scene = decode_scene_ron(INLINE_LINK).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let row = scene.entities.iter().find(|row| row.ui_text.as_ref().is_some_and(|text| text.inline_sprites_enabled)).unwrap();
    let text = row.ui_text.as_ref().unwrap();
    assert_eq!(text.text, "<link=reward>中<sprite=coin>A</link>");
    assert!(text.rich_text && row.ui_text_links.is_some());
    assert_eq!(text.validate_inline_sprite_bindings(), Ok(()));
    let slot = &text.inline_sprite_bindings[0];
    let sprite = slot.sprite_reference();
    assert_eq!((slot.key.as_str(), slot.width_em, slot.height_em, slot.alt.as_str()), ("coin", 0.8, 0.6, "金币"));
    assert!(sprite.guid.is_some());
    assert_eq!((sprite.path.as_str(), sprite.slice_id), ("assets/Sprites/Geometry.png", 1));
    assert_eq!(InlineSpriteRef::from(sprite), slot.sprite);
}

#[test]
fn canvas_inline_sprites_roundtrip_scene_prefab_and_cross_world_paste() {
    let text = UiText { text: "A中 <sprite=coin>B".into(), rich_text: true, inline_sprites_enabled: true,
        inline_sprite_bindings: vec![binding("coin"), binding("Coin")], ..Default::default() };
    let mut world = World::new();
    let root = world.spawn((LocalTransform::IDENTITY, text.clone())).id();
    let document = capture_scene_document(&mut world, "Inline sprites");
    let id = scene_record_id(&world, root).unwrap();
    let bytes = encode_scene_bin(&document).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    let ron_path = std::env::temp_dir().join(format!("me-scene-inline-sprites-{}.mscene.ron", std::process::id()));
    save_scene_ron(&ron_path, &document).unwrap();
    let ron = load_scene_ron(&ron_path).unwrap();
    std::fs::remove_file(ron_path).unwrap();
    for reopened in [ron, binary::decode_scene_bin(&bytes).unwrap()] {
        assert_eq!(reopened, document);
        let mut target = World::new();
        let map = try_restore_scene_snapshot(&mut target, &reopened).unwrap();
        assert_eq!(target.get::<UiText>(map[&id]), Some(&text));
    }

    let mut prefab = crate::capture_prefab_subtree(&mut world, root).unwrap().prefab;
    prefab = crate::upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    let key: PrefabFieldId = "ui_text.inline_sprite_bindings".parse().unwrap();
    let toggle: PrefabFieldId = "ui_text.inline_sprites_enabled".parse().unwrap();
    assert!(read_prefab_field(&prefab.entities[0], &toggle).unwrap().unwrap().decode::<bool>().unwrap());
    let mut slots = read_prefab_field(&prefab.entities[0], &key).unwrap().unwrap().decode::<Vec<InlineSpriteBinding>>().unwrap();
    assert_eq!(slots, text.inline_sprite_bindings);
    slots[1].alt.clear();
    write_prefab_field(&mut prefab.entities[0], &key, Some(&PrefabFieldValue::new(&slots).unwrap())).unwrap();
    let mut target = World::new();
    let instances = instantiate_prefab_with_map(&mut target, &prefab, Vec3::ZERO, &[]);
    assert_eq!(target.get::<UiText>(instances[&id]).unwrap().inline_sprite_bindings, slots);
    slots[1].key = slots[0].key.clone();
    assert!(write_prefab_field(&mut prefab.entities[0], &key, Some(&PrefabFieldValue::new(&slots).unwrap())).is_err());

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut log = TransactionLog::default();
    let (_, pasted) = log.apply(&mut target, TransactionBatch { label: "Paste".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }],
    }).unwrap();
    assert_eq!(target.get::<UiText>(pasted[0]), Some(&text));
}

#[test]
fn canvas_inline_sprites_author_validation_boundaries() {
    let mut text = UiText { inline_sprite_bindings: (0..64).map(|i| binding(&format!("slot-{i}"))).collect(), ..Default::default() };
    text.inline_sprite_bindings[0].key = "A".repeat(64);
    text.inline_sprite_bindings[1].key = "a".repeat(64);
    text.inline_sprite_bindings[0].width_em = 0.25;
    text.inline_sprite_bindings[0].height_em = 4.0;
    text.inline_sprite_bindings[0].alt = "é".repeat(128);
    assert_eq!(text.validate_inline_sprite_bindings(), Ok(()));
    text.inline_sprite_bindings.push(binding("overflow"));
    assert_eq!(text.validate_inline_sprite_bindings(), Err(BindingError::TooManyBindings));
    text.inline_sprite_bindings.pop();

    let original = text.inline_sprite_bindings[0].clone();
    for (bad, expected) in [
        (InlineSpriteBinding { key: "金币".into(), ..original.clone() }, BindingError::InvalidKey { index: 0 }),
        (InlineSpriteBinding { width_em: f32::NAN, ..original.clone() }, BindingError::InvalidWidth { index: 0 }),
        (InlineSpriteBinding { height_em: 4.01, ..original.clone() }, BindingError::InvalidHeight { index: 0 }),
        (InlineSpriteBinding { alt: "é".repeat(129), ..original.clone() }, BindingError::InvalidAlt { index: 0 }),
        (InlineSpriteBinding { alt: "one\ntwo".into(), ..original.clone() }, BindingError::InvalidAlt { index: 0 }),
        (InlineSpriteBinding { key: "a".repeat(64), ..original }, BindingError::DuplicateKey { index: 1 }),
    ] {
        text.inline_sprite_bindings[0] = bad;
        assert_eq!(text.validate_inline_sprite_bindings(), Err(expected));
    }
}

#[test]
fn canvas_inline_sprites_edit_is_atomic_and_survives_play_snapshot() {
    let original = UiText { text: "A".into(), ..Default::default() };
    let authored = UiText { text: "A<sprite=coin>".into(), inline_sprites_enabled: true, inline_sprite_bindings: vec![binding("coin")], ..original.clone() };
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, original.clone())).id();
    let mut log = TransactionLog::default();
    assert_ne!(log.apply(&mut world, edit(entity, authored.clone())).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    assert_eq!(world.get::<UiText>(entity), Some(&authored));

    let mut invalid = authored.clone();
    invalid.inline_sprite_bindings.push(binding("coin"));
    let draft = edit(entity, invalid);
    assert!(!log.dry_run(&world, &draft).valid);
    assert!(matches!(log.apply(&mut world, draft), Err(TxError::InvalidInlineSpriteBinding(BindingError::DuplicateKey { index: 1 }))));
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    assert_eq!(world.get::<UiText>(entity), Some(&authored));
    assert_eq!(log.apply(&mut world, edit(entity, authored.clone())).unwrap().0, NOOP_TRANSACTION_ID);

    let snapshot = capture_scene_snapshot(&mut world, "Before Play");
    world.entity_mut(entity).insert(UiText::default());
    let map = try_restore_scene_snapshot(&mut world, &snapshot).unwrap();
    log.rebind_scene_entities(&map);
    let restored = map[&entity.to_bits()];
    assert_eq!(world.get::<UiText>(restored), Some(&authored));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(restored), Some(&original));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(restored), Some(&authored));
}
