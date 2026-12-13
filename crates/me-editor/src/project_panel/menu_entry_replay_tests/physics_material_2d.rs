use super::*;
use me_asset::physics_material_2d::{MaterialIndex, PhysicsMaterial2DAsset, load};
use me_scene::TransactionLog;

const COMMAND: &str = "AssetCreate_PhysicsMaterial2D";
const KIND: ImporterKind = ImporterKind::PhysicsMaterial2D;
const FIRST: &str = "New Physics Material 2D.pmat2d.ron";

#[test]
fn project_create_physics_material_2d_from_each_menu() {
    use crate::menu_engine::MenuEntry;
    let entries = crate::context_menus::create_asset_entries(false);
    let children = entries.iter().find_map(|entry| match entry {
        MenuEntry::Submenu { id, children, .. } if id == "assets-create-2d" => Some(children),
        _ => None,
    }).expect("2D asset submenu");
    let ids: Vec<_> = children.iter().map(|entry| match entry {
        MenuEntry::Item { id, enabled: true, .. } => id.as_str(),
        _ => panic!("expected an enabled Edit mode command"),
    }).collect();
    assert_eq!(ids, [
        "AssetCreate_SpriteAtlas", "ProjCreate_SpriteRig2D", "AssetCreate_RuleTile",
        "AssetCreate_RuleTileVariant", "AssetCreate_AnimatedTile", COMMAND,
    ]);

    let mut ui = Project::new();
    let reserved = ui.state.current_dir.join("New Physics Material 2D 1.pmat2d.ron");
    let orphan = AssetMeta::sidecar_path(&reserved);
    fs::write(&orphan, b"occupied sidecar").unwrap();
    let undo = ui.app.world.resource::<TransactionLog>().undo_len();

    ui.assets_create();
    ui.click("MenuNestedSub_assets-create-2d");
    ui.click(COMMAND);
    let (first, first_meta) = ui.pair(FIRST, KIND);
    let first_bytes = fs::read(&first).unwrap();
    assert_eq!(first_meta.schema_version, 2);
    assert_eq!(load(&first).unwrap(), PhysicsMaterial2DAsset::default());

    ui.click("ProjCreateBtn");
    ui.click("MenuSub_assets-create-2d");
    ui.click(COMMAND);
    let (second, second_meta) = ui.pair("New Physics Material 2D 2.pmat2d.ron", KIND);

    ui.context(&first);
    ui.click("MenuSub_create");
    ui.click("MenuNestedSub_assets-create-2d");
    ui.click(COMMAND);
    let (third, third_meta) = ui.pair("New Physics Material 2D 3.pmat2d.ron", KIND);

    for path in [first, second, third] {
        assert_eq!(fs::read(path).unwrap(), first_bytes);
    }
    assert_ne!(first_meta.guid, second_meta.guid);
    assert_ne!(first_meta.guid, third_meta.guid);
    assert_ne!(second_meta.guid, third_meta.guid);
    assert!(!reserved.exists());
    assert_eq!(fs::read(orphan).unwrap(), b"occupied sidecar");
    assert_eq!(ui.app.world.resource::<TransactionLog>().undo_len(), undo);
    assert!(!ui.state.scene_dirty);
    let mut tree = UiTree::new();
    crate::inspector_panel::build_inspector(&mut tree, &ui.app, &ui.state, 320.0, 520.0);
    assert!(tree.iter().any(|(_, node)| node.name == "PMat2DAssetInspector"));
}

#[test]
fn project_create_physics_material_2d_is_disabled_while_playing() {
    let mut ui = Project::new();
    ui.state.is_playing = true;
    ui.click("ProjCreateBtn");
    ui.click("MenuSub_assets-create-2d");
    let tree = ui.tree();
    assert!(find_rect(&tree, COMMAND).is_none());
    let disabled = tree.iter().find_map(|(_, node)| {
        if !node.name.contains("_Disabled_") { return None; }
        let labels: Vec<_> = node.children.iter().filter_map(|child| match &tree.get(*child)?.kind {
            WidgetKind::Label { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        (labels.contains(&"Physics Material 2D") && labels.contains(&"Read-only while playing"))
            .then(|| node.name.clone())
    }).expect("read-only menu item");
    ui.click(&disabled);
    assert!(crate::control_actions::handle_unity_command(COMMAND, &mut ui.state, &mut ui.app, None));
    assert_eq!(fs::read_dir(&ui.state.current_dir).unwrap().count(), 0);
}

#[test]
fn project_create_physics_material_2d_uses_assets_root_when_current_folder_is_missing() {
    let mut ui = Project::new();
    ui.state.current_dir = ui.state.current_dir.join("Missing");
    assert!(crate::control_actions::handle_unity_command(COMMAND, &mut ui.state, &mut ui.app, None));
    let path = ui.state.assets_root.join(FIRST);
    assert_eq!(ui.state.selected_asset.as_deref(), Some(path.as_path()));
    assert_eq!(ui.state.current_dir, ui.state.assets_root);
    assert!(AssetMeta::sidecar_path(&path).is_file());
}

#[test]
fn project_physics_material_2d_duplicate_rename_and_drag_preserve_pair_identity() {
    let mut ui = Project::new();
    let destination = ui.state.current_dir.join("Materials");
    fs::create_dir(&destination).unwrap();
    ui.assets_create();
    ui.click("MenuNestedSub_assets-create-2d");
    ui.click(COMMAND);
    let (first, first_meta) = ui.pair(FIRST, KIND);

    ui.context(&first);
    ui.click("AssetDupBtn");
    let (copy, copy_meta) = ui.pair("New Physics Material 2D_Copy1.pmat2d.ron", KIND);
    let sidecar = fs::read(AssetMeta::sidecar_path(&copy)).unwrap();
    let copied_hint = ui.state.rel_path(&copy);
    assert_ne!(first_meta.guid, copy_meta.guid);
    assert_eq!(load(&copy).unwrap(), load(&first).unwrap());

    ui.context(&copy);
    ui.click("AssetRenameBtn");
    ui.state.asset_rename_draft = "Ice".into();
    for pressed in [true, false] {
        ui.input.route_key(
            crate::keyboard::EditorKeyInput {
                code: Some(winit::keyboard::KeyCode::Enter),
                pressed, repeat: false, text: None,
            },
            &mut ui.state, &mut ui.app, None,
        );
    }
    let (renamed, _) = ui.pair("Ice.pmat2d.ron", KIND);
    assert!(!copy.exists() && !AssetMeta::sidecar_path(&copy).exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&renamed)).unwrap(), sidecar);
    let items = ui.state.project_items();
    let id = |path: &Path| format!("ProjItem_{}", items.iter().position(|e| e.path == path).unwrap());
    let tree = ui.tree();
    let at = |path: &Path| {
        let rect = find_rect(&tree, &id(path)).unwrap();
        (rect.x + 65.0, rect.y + rect.height * 0.5)
    };
    let (x, y) = at(&renamed);
    ui.input.handle_cursor_moved(x, y, Some(&tree), &mut ui.state, &mut ui.app);
    ui.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut ui.state, &mut ui.app, None);
    let (x, y) = at(&destination);
    ui.input.handle_cursor_moved(x, y, Some(&tree), &mut ui.state, &mut ui.app);
    ui.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut ui.state, &mut ui.app, None);

    let moved = destination.join("Ice.pmat2d.ron");
    assert!(!renamed.exists() && !AssetMeta::sidecar_path(&renamed).exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), sidecar);
    let index = MaterialIndex::scan(&ui.state.project_root).unwrap();
    let (guid, path, asset) = index.resolve(Some(copy_meta.guid), &copied_hint).unwrap();
    assert_eq!(guid, copy_meta.guid);
    assert_eq!(path, ui.state.rel_path(&moved));
    assert_eq!(asset, PhysicsMaterial2DAsset::default());
    assert!(!ui.state.scene_dirty);
}

#[test]
fn project_physics_material_2d_shows_invalid_diagnostic_and_shared_icon() {
    let mut ui = Project::new();
    ui.assets_create();
    ui.click("MenuNestedSub_assets-create-2d");
    ui.click(COMMAND);
    let (path, _) = ui.pair(FIRST, KIND);
    let item = &ui.state.project_items()[0];
    assert_eq!(crate::panels::asset_icon(item, false), (
        me_ui::icons::lucide::SHAPES, crate::theme_ext::pk::IC_PHYSICS,
    ));

    fs::write(&path, "(schema_version: 9)").unwrap();
    ui.state.refresh_assets();
    let tree = ui.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "ProjItem_0::badge"));
    let rect = find_rect(&tree, "ProjItem_0").unwrap();
    ui.state.hovered = hover_name(&tree, rect.x + 65.0, rect.y + rect.height * 0.5);
    assert_eq!(ui.state.hovered, "ProjItem_0");
    assert!(ui.tree().iter().any(|(_, node)| {
        node.name == "StatusMsg" && matches!(&node.kind, WidgetKind::Label { text, .. }
            if text.contains("UnsupportedVersion"))
    }));
}
