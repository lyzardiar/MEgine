use super::*;
use crate::{CanvasSpriteRef, CanvasSpriteSlots, SelectableTransition, SerializedUiToggle};
use crate::prefab_diff::{diff_prefab_instance, write_prefab_field};
use me_base::{AssetGuid, FontAssetRef};

const FIELDS: [&str; 7] = [
    "ui_text.font", "ui_text.fallback_fonts", "ui_button.transition", "ui_button.sprites",
    "ui_toggle.transition", "ui_toggle.sprites", "ui_toggle.on_sprites",
];

fn font(path: &str) -> FontAssetRef {
    FontAssetRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path: path.into() }
}

fn sprite(path: &str, slice_id: u32) -> CanvasSpriteRef {
    CanvasSpriteRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path: path.into(), slice_id }
}

fn widgets() -> EntityRecord {
    let mut root = record(10, "Widgets", "rect_transform: Some(())");
    root.ui_text = Some(UiText {
        font: Some(font("heading.ttf")), fallback_fonts: vec![font("latin.ttf"), font("cjk.ttf")], ..Default::default()
    });
    root.ui_button = Some(UiButton {
        sprites: CanvasSpriteSlots { normal: Some(sprite("button.png", 1)), ..Default::default() }, ..Default::default()
    });
    root.ui_toggle = Some(SerializedUiToggle {
        sprites: CanvasSpriteSlots { normal: Some(sprite("toggle.png", 2)), ..Default::default() },
        on_sprites: CanvasSpriteSlots { disabled: Some(sprite("toggle.png", 3)), ..Default::default() },
        ..Default::default()
    });
    root
}

fn prefab(root: EntityRecord) -> (PrefabAsset, crate::PrefabSourceRef) {
    (PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Widgets".into(), entities: vec![root] },
        crate::PrefabSourceRef { guid: None, path: "assets/Widgets.prefab.ron".into() })
}

fn component_edits(entity: Entity, record: EntityRecord) -> Vec<SceneOp> {
    vec![edit(entity, CanvasComponentEdit::Text(record.ui_text)), edit(entity, CanvasComponentEdit::Button(record.ui_button)),
        edit(entity, CanvasComponentEdit::Toggle(record.ui_toggle.map(|toggle| toggle.map_bindings(|_| Default::default()))))]
}

fn payloads(record: &EntityRecord) -> [String; 7] {
    FIELDS.map(|key| read_prefab_field(record, &key.parse().unwrap()).unwrap().unwrap().as_ron().to_owned())
}

fn live_payloads(world: &mut World, entity: Entity) -> [String; 7] {
    payloads(&capture_document_record(world, entity).unwrap())
}

#[test]
fn canvas_asset_legacy_defaults_follow_only_fields_absent_from_the_archive() {
    let mut source = widgets();
    source.ui_button.as_mut().unwrap().transition = SelectableTransition::SpriteSwap;
    source.ui_toggle.as_mut().unwrap().transition = SelectableTransition::SpriteSwap;
    let (_, reference) = prefab(source.clone());
    for schema in [25, 29, 30, 53, 54, 94] {
        let mut local = source.clone();
        local.ui_text = Some(UiText::default());
        local.ui_button = Some(UiButton::default());
        local.ui_toggle = Some(SerializedUiToggle::default());
        let mut link = crate::SerializedPrefabLink { source: reference.clone(), instance_root_id: 10, source_entity_id: 10, overridden_fields: BTreeSet::new() };
        crate::prefab_diff::legacy::mark(&mut link, schema);
        local.prefab_link = Some(link);
        crate::prefab_diff::merge::inherit_with_keys(&mut local, &source, false).unwrap();
        let count = if schema < 30 { 0 } else if schema < 54 { 2 } else { 7 };
        let expected: BTreeSet<_> = FIELDS[..count].iter().map(|key| key.to_string()).collect();
        assert_eq!(local.prefab_link.unwrap().overridden_fields, expected, "schema {schema}");
        assert_eq!(local.ui_text.unwrap().font.is_some(), schema < 30);
        assert_eq!(local.ui_toggle.unwrap().on_sprites.disabled.is_some(), schema < 54);
    }
}

#[test]
fn canvas_asset_fields_compare_identity_and_keep_typed_payloads() {
    let mut source = widgets();
    source.ui_text.as_mut().unwrap().fallback_fonts[1].guid = Some(AssetGuid::ZERO);
    source.ui_button.as_mut().unwrap().sprites.hovered = Some(CanvasSpriteRef { guid: Some(AssetGuid::ZERO), path: "hover.png".into(), slice_id: 4 });
    let mut local = source.clone();
    let text = local.ui_text.as_mut().unwrap();
    text.font.as_mut().unwrap().path = "renamed-heading.ttf".into();
    text.fallback_fonts[0].path = "renamed-latin.ttf".into();
    text.fallback_fonts[1].guid = None;
    let button = local.ui_button.as_mut().unwrap();
    button.sprites.normal.as_mut().unwrap().path = "renamed-button.png".into();
    button.sprites.hovered.as_mut().unwrap().guid = None;
    let toggle = local.ui_toggle.as_mut().unwrap();
    toggle.sprites.normal.as_mut().unwrap().path = "renamed-toggle.png".into();
    toggle.on_sprites.disabled.as_mut().unwrap().path = "renamed-toggle.png".into();
    assert!(diff_prefab_instance(&local, Some(&source), &HashMap::new()).unwrap().is_empty());

    let key = "ui_button.sprites".parse().unwrap();
    let slots = read_prefab_field(&local, &key).unwrap().unwrap();
    let decoded: CanvasSpriteSlots = slots.decode().unwrap();
    assert_eq!(decoded.normal.as_ref().unwrap().path, "renamed-button.png");
    assert_eq!(decoded.hovered.as_ref().unwrap().slice_id, 4);
    write_prefab_field(&mut source, &key, Some(&slots)).unwrap();
    assert_eq!(source.ui_button.as_ref().unwrap().sprites, decoded);

    let key = "ui_text.font".parse().unwrap();
    let no_font = PrefabFieldValue::new(&None::<FontAssetRef>).unwrap();
    write_prefab_field(&mut local, &key, Some(&no_font)).unwrap();
    assert_eq!(read_prefab_field(&local, &key).unwrap().unwrap().decode::<Option<FontAssetRef>>().unwrap(), None);
    let mut missing = local.clone();
    missing.ui_text = None;
    assert!(read_prefab_field(&missing, &key).unwrap().is_none());
    assert!(matches!(write_prefab_field(&mut missing, &key, Some(&no_font)), Err(crate::prefab_diff::PrefabDiffError::ComponentMissing)));

    local.ui_text.as_mut().unwrap().fallback_fonts.swap(0, 1);
    local.ui_button.as_mut().unwrap().sprites.normal.as_mut().unwrap().slice_id += 1;
    let toggle = local.ui_toggle.as_mut().unwrap();
    toggle.on_sprites.pressed = toggle.on_sprites.disabled.take();
    let differences: BTreeSet<_> = diff_prefab_instance(&local, Some(&source), &HashMap::new()).unwrap()
        .into_iter().map(|difference| difference.field.to_string()).collect();
    assert_eq!(differences, [FIELDS[0], FIELDS[1], FIELDS[3], FIELDS[6]].map(str::to_owned).into());
}

#[test]
fn canvas_asset_overrides_survive_source_refresh_and_revert_independently() {
    let original = widgets();
    let (mut prefab, source) = prefab(original.clone());
    let (mut world, a, b) = instantiate_pair(&prefab, source.clone());
    let (root, peer) = (a[0], b[0]);
    let mut local = original.clone();
    let text = local.ui_text.as_mut().unwrap();
    text.font = None;
    text.fallback_fonts.swap(0, 1);
    let button = local.ui_button.as_mut().unwrap();
    button.transition = SelectableTransition::SpriteSwap;
    button.sprites.normal.as_mut().unwrap().slice_id = 11;
    let toggle = local.ui_toggle.as_mut().unwrap();
    toggle.transition = SelectableTransition::SpriteSwap;
    toggle.sprites.normal.as_mut().unwrap().slice_id = 12;
    toggle.on_sprites.disabled.as_mut().unwrap().slice_id = 13;
    let local_payloads = payloads(&local);
    let original_payloads = payloads(&original);
    let all_keys = BTreeSet::from(FIELDS.map(str::to_owned));
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(component_edits(root, local))).unwrap();
    assert_eq!(keys(&world, root), &all_keys);
    assert_eq!(live_payloads(&mut world, root), local_payloads);
    assert_eq!(live_payloads(&mut world, peer), original_payloads);
    log.undo(&mut world).unwrap();
    assert!(keys(&world, root).is_empty());
    assert_eq!(live_payloads(&mut world, root), original_payloads);
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, root), &all_keys);
    assert_eq!(live_payloads(&mut world, root), local_payloads);

    let upstream = &mut prefab.entities[0];
    let text = upstream.ui_text.as_mut().unwrap();
    text.text = "Refreshed label".into();
    text.font = Some(font("new-heading.ttf"));
    text.fallback_fonts = vec![font("new-fallback.ttf")];
    upstream.ui_button.as_mut().unwrap().sprites.normal.as_mut().unwrap().slice_id = 21;
    let toggle = upstream.ui_toggle.as_mut().unwrap();
    toggle.sprites.normal.as_mut().unwrap().slice_id = 22;
    toggle.on_sprites.disabled.as_mut().unwrap().slice_id = 23;
    let upstream_payloads = payloads(upstream);
    let state = world.resource::<PrefabSourceRegistry>().get(&source).unwrap().state.clone();
    world.resource_mut::<PrefabSourceRegistry>().remember(source, state, prefab);
    assert!(reconcile_live_prefabs(&mut world).unwrap().has_effective_change);
    assert_eq!(keys(&world, root), &all_keys);
    assert_eq!(world.get::<UiText>(root).unwrap().text, "Refreshed label");
    assert_eq!(live_payloads(&mut world, root), local_payloads);
    assert_eq!(live_payloads(&mut world, peer), upstream_payloads);

    for (index, key) in FIELDS.into_iter().enumerate() {
        one(&mut log, &mut world, field(root, key));
        let mut expected = local_payloads.clone();
        expected[index].clone_from(&upstream_payloads[index]);
        let mut expected_keys = all_keys.clone();
        expected_keys.remove(key);
        assert_eq!(keys(&world, root), &expected_keys);
        assert_eq!(live_payloads(&mut world, root), expected);
        log.undo(&mut world).unwrap();
        assert_eq!(keys(&world, root), &all_keys);
        assert_eq!(live_payloads(&mut world, root), local_payloads);
        log.redo(&mut world).unwrap();
        assert_eq!(keys(&world, root), &expected_keys);
        assert_eq!(live_payloads(&mut world, root), expected);
        log.undo(&mut world).unwrap();
    }
}

#[test]
fn canvas_asset_path_repairs_keep_overrides_and_round_trip_history() {
    let original = widgets();
    let (prefab, source) = prefab(original.clone());
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let (root, peer) = (a[0], b[0]);
    let mut log = TransactionLog::default();
    let mut text = world.get::<UiText>(root).unwrap().clone();
    text.font = Some(font("local-heading.ttf"));
    one(&mut log, &mut world, edit(root, CanvasComponentEdit::Text(Some(text))));
    let expected_keys = BTreeSet::from([FIELDS[0].to_owned()]);
    assert_eq!(keys(&world, root), &expected_keys);
    let mut repaired = capture_document_record(&mut world, root).unwrap();
    let before = payloads(&repaired);
    let text = repaired.ui_text.as_mut().unwrap();
    text.font.as_mut().unwrap().path = "repaired-heading.ttf".into();
    text.fallback_fonts[0].path = "repaired-latin.ttf".into();
    repaired.ui_button.as_mut().unwrap().sprites.normal.as_mut().unwrap().path = "repaired-button.png".into();
    let toggle = repaired.ui_toggle.as_mut().unwrap();
    toggle.sprites.normal.as_mut().unwrap().path = "repaired-toggle-off.png".into();
    toggle.on_sprites.disabled.as_mut().unwrap().path = "repaired-toggle-on.png".into();
    let after = payloads(&repaired);
    assert_ne!(log.apply(&mut world, batch(component_edits(root, repaired))).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(keys(&world, root), &expected_keys);
    assert_eq!(live_payloads(&mut world, root), after);
    log.undo(&mut world).unwrap();
    assert_eq!(keys(&world, root), &expected_keys);
    assert_eq!(live_payloads(&mut world, root), before);
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, root), &expected_keys);
    assert_eq!(live_payloads(&mut world, root), after);
    assert_eq!(live_payloads(&mut world, peer), payloads(&original));
    assert!(keys(&world, peer).is_empty());

    let mut slots = world.get::<crate::UiToggle>(root).unwrap().on_sprites.clone();
    slots.disabled.as_mut().unwrap().path = "direct-toggle-on.png".into();
    let op = SceneOp::SetPrefabField { entity_bits: root.to_bits(), field_key: FIELDS[6].into(), value: Some(PrefabFieldValue::new(&slots).unwrap()) };
    assert_ne!(one(&mut log, &mut world, op), NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<crate::UiToggle>(root).unwrap().on_sprites, slots);
    assert_eq!(keys(&world, root), &expected_keys);
    log.undo(&mut world).unwrap();
    assert_eq!(live_payloads(&mut world, root), after);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<crate::UiToggle>(root).unwrap().on_sprites, slots);
    assert_eq!(keys(&world, root), &expected_keys);
}
