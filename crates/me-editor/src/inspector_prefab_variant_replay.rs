use super::*;
use crate::{control_actions, project_panel::{rows::Cursor, selection}, state::AssetTypeFilter};
use me_asset::AssetMeta;

const LOCATE: &str = "PrefabVariantAssetLocateBase";
const RESCAN: &str = "PrefabVariantAssetRescan";
const ALL: &str = "PrefabVariantAssetRevertAll";

fn inspect_variant(editor: &mut Inspector) {
    editor.state.refresh_assets();
    editor.state.select_entity(None, &editor.app);
    editor.state.focus_panel = FocusPanel::Project;
    control_actions::inspect_asset(&mut editor.state, editor.project.asset(VARIANT));
}

#[test]
fn prefab_variant_asset_locate_reveals_base_and_replaces_project_target() {
    let (mut editor, _) = shared_variant();
    let base = editor.project.asset(SOURCE);
    let variant = editor.project.asset(VARIANT);
    let before = fs::read(&variant).unwrap();
    for broken in [false, true] {
        // A malformed Base still has a resolvable identity and can be located for repair.
        if broken { fs::write(&base, b"(broken:").unwrap(); }
        inspect_variant(&mut editor);
        if broken {
            editor.state.open_folder(editor.state.assets_root.clone());
            editor.state.project_search = "Variant".into();
            editor.state.project_type_filter = AssetTypeFilter::Textures;
            assert!(editor.state.project_items().is_empty());
        } else {
            // With no filter change, the old explicit row selection survives opening the same folder.
            editor.state.open_folder(variant.parent().unwrap().to_owned());
            selection::single(&editor.state, Cursor::Asset(variant.clone()));
            editor.state.project_keyboard_cursor = Some(Cursor::Asset(variant.clone()));
        }
        let tree = editor.tree(WIDTH);
        assert_eq!(find_rect(&tree, RESCAN).is_some(), broken);
        editor.click(&tree, LOCATE, MouseButton::Left);
        let state = &editor.state;
        assert_eq!(state.focus_panel, FocusPanel::Project);
        assert!(state.dock.is_tab_active("project"));
        assert_eq!(state.current_dir, base.parent().unwrap());
        assert!(state.project_search.is_empty());
        assert_eq!(state.project_type_filter, AssetTypeFilter::All);
        assert!(state.project_items().iter().any(|item| item.path == base));
        assert_eq!(state.selected_asset.as_ref(), Some(&base));
        let target = Cursor::Asset(base.clone());
        assert!(selection::highlighted(state, &target));
        assert!(!selection::has_foreign_target(state));
        assert_eq!(state.project_keyboard_cursor.as_ref(), Some(&target));
        assert_eq!(fs::read(&variant).unwrap(), before);
    }
}

#[test]
fn prefab_apply_variant_rescan_recovers_same_base_and_keeps_local_override() {
    let (mut editor, _) = shared_variant();
    let base = editor.project.asset(SOURCE);
    let meta = me_asset::AssetMeta::sidecar_path(&base);
    let base_bytes = fs::read(&base).unwrap();
    let meta_bytes = fs::read(&meta).unwrap();
    let variant = editor.project.asset(VARIANT);
    let variant_bytes = fs::read(&variant).unwrap();
    fs::remove_file(&base).unwrap();
    fs::remove_file(&meta).unwrap();
    editor.state.reload_prefab_sources(&mut editor.app);
    assert_eq!(editor.sprite(101).color, GREEN);
    assert_eq!(editor.sprite(201).color, GREEN);
    assert!(apply::scope_reason(&editor.app, &editor.state, editor.entity(101), &PrefabApplyScope::Instance).is_some());
    editor.field(101, "sprite.color", &RED);
    assert!(editor.node(101).overridden_fields.contains("sprite.color"));
    click(&mut editor, "PrefabOverridesBtn");
    let stored = editor.tree(WIDTH);
    assert!(text(&stored, "PrefabOvrItem_101_sprite.color::origin").contains("Stored → Instance"));
    assert!(find_rect(&stored, "PrefabPopupSelectBaseBtn").is_none());
    editor.press(KeyCode::Escape);

    let mut changed: me_scene::PrefabAsset = ron::from_str(std::str::from_utf8(&base_bytes).unwrap()).unwrap();
    changed.entities.iter_mut().find(|row| row.stable_id == 11).unwrap().sprite.as_mut().unwrap().order_in_layer = 9;
    let changed = ron::to_string(&changed).unwrap();
    fs::write(&base, &changed).unwrap();
    me_asset::AssetMeta::for_path("wrong-base.prefab.ron", me_asset::ImporterKind::Prefab).write(&base).unwrap();
    editor.state.reload_prefab_sources(&mut editor.app);
    assert_eq!(editor.sprite(201).order_in_layer, 0);
    assert_eq!(editor.sprite(101).color, RED);
    assert!(apply::scope_reason(&editor.app, &editor.state, editor.entity(101), &PrefabApplyScope::Instance).is_some());

    inspect_variant(&mut editor);
    let broken = editor.tree(WIDTH);
    assert!(find_rect(&broken, ALL).is_none());
    assert!(text(&broken, "PrefabVariantAsset::Stored").contains("Stored (1)"));
    assert!(!editor.state.prefab_ui.tab_order.borrow().iter().any(|id| id == LOCATE));
    let checkpoint = history(&editor);
    fs::write(&meta, &meta_bytes).unwrap();
    // Use the card that was rendered before the external repair.
    editor.click(&broken, RESCAN, MouseButton::Left);
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&variant));
    let recovered = editor.tree(WIDTH);
    assert!(find_rect(&recovered, RESCAN).is_none());
    assert!(find_rect(&recovered, ALL).is_some());
    assert!(editor.state.prefab_ui.tab_order.borrow().iter().any(|id| id == LOCATE));
    assert_eq!(editor.sprite(101).order_in_layer, 9);
    assert_eq!(editor.sprite(201).order_in_layer, 9);
    assert_eq!(editor.sprite(101).color, RED);
    assert_eq!(editor.sprite(201).color, GREEN);
    assert!(editor.node(101).overridden_fields.contains("sprite.color"));
    assert_eq!(history(&editor), checkpoint);
    assert_eq!(fs::read(&variant).unwrap(), variant_bytes);
    assert_eq!(fs::read(&base).unwrap(), changed.as_bytes());
    assert_eq!(fs::read(&meta).unwrap(), meta_bytes);
}

#[test]
fn prefab_variant_asset_confirms_member_scopes_and_all_with_exact_bytes_and_history() {
    let (mut editor, _) = shared_variant();
    let base = editor.project.asset(SOURCE);
    let variant = editor.project.asset(VARIANT);
    let protected = [base.clone(), AssetMeta::sidecar_path(&base), AssetMeta::sidecar_path(&variant)]
        .map(|path| (path.clone(), fs::read(path).unwrap()));
    // Member 11 already overrides sprite.color. Members 11 and 12 also override the same order field.
    let mut doc = PrefabVariantDocument::from_ron(&fs::read_to_string(&variant).unwrap()).unwrap();
    let order = "sprite.order_in_layer".parse().unwrap();
    for (member, value) in [(11, 7), (12, 9)] {
        let op = PrefabVariantOp::set(&PrefabFieldValue::new(&value).unwrap()).unwrap();
        doc.set_patch(member, &order, Some(op)).unwrap();
    }
    let before = doc.to_ron().unwrap().into_bytes();
    fs::write(&variant, &before).unwrap();
    editor.state.reload_prefab_sources(&mut editor.app);
    editor.field(101, "sprite.color", &RED);
    let orders = |e: &Inspector| [101, 102, 201, 202].map(|id| e.sprite(id).order_in_layer);
    assert_eq!(orders(&editor), [7, 9, 7, 9]);
    let checkpoint = editor.undo_len();

    // Each action starts from the same three overrides, restored through normal Undo.
    for (id, count, expected_orders, color) in [
        ("PrefabVariantAssetField_11/sprite.order_in_layer", 1, [0, 9, 0, 9], GREEN),
        ("PrefabVariantAssetComponent_11/sprite", 2, [0, 9, 0, 9], BLUE),
        (ALL, 3, [0, 2, 0, 2], BLUE),
    ] {
        inspect_variant(&mut editor);
        editor.tree(WIDTH);
        let controls = editor.state.prefab_ui.tab_order.borrow().len();
        for _ in 0..controls {
            editor.press(KeyCode::Tab);
            if editor.state.prefab_ui.keyboard.as_deref() == Some(id) { break; }
        }
        assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(id));
        click(&mut editor, id);
        let card = editor.tree(WIDTH);
        assert!(text(&card, "PrefabApplyDetails::line").contains(&format!("{count} overrides to clear")));
        assert_eq!(fs::read(&variant).unwrap(), before);
        confirm(&mut editor);
        assert_eq!(history(&editor), (checkpoint + 1, 0));
        let mut expected = doc.clone();
        match count {
            1 => expected.set_patch(11, &order, None).unwrap(),
            2 => expected.patches.retain(|patch| patch.source_entity_id != 11),
            _ => expected.patches.clear(),
        }
        let after = expected.to_ron().unwrap().into_bytes();
        assert_eq!(fs::read(&variant).unwrap(), after);
        assert_eq!(orders(&editor), expected_orders);
        assert_eq!(editor.sprite(201).color, color);
        assert_eq!(editor.sprite(101).color, RED);
        assert!(editor.node(101).overridden_fields.contains("sprite.color"));
        let updated = editor.tree(WIDTH);
        assert_eq!(find_rect(&updated, ALL).is_none(), id == ALL);
        assert_eq!(find_rect(&updated, "PrefabVariantAsset::NoPatches::0").is_some(), id == ALL);

        assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Revert Prefab Variant Overrides"));
        assert_eq!(fs::read(&variant).unwrap(), before);
        assert_eq!(orders(&editor), [7, 9, 7, 9]);
        assert_eq!(editor.sprite(201).color, GREEN);
        if id == ALL {
            assert!(editor.state.redo(&mut editor.app).is_some());
            assert_eq!(fs::read(&variant).unwrap(), after);
            assert_eq!(orders(&editor), expected_orders);
            assert_eq!(editor.sprite(101).color, RED);
        }
        for (path, bytes) in &protected { assert_eq!(&fs::read(path).unwrap(), bytes); }
    }
}
