use super::*;
use crate::{asset_db::CREATE_PREFAB_VARIANT, control_actions, controls_ctx::hover_name, menu_engine::MenuEntry, workspace::find_rect};
use me_asset::{AssetMeta, create_prefab_asset};
use me_base::Vec3;
use me_project::StagingDir;
use me_scene::{PrefabInstanceNode, PrefabSourceRef, prefab_diff::PrefabFieldValue, prefab_variant::PrefabVariantDocument};
use std::fs;

const BASE: &str = "assets/Prefabs/Very Long Base Prefab Name That Wraps In A Narrow Inspector.prefab.ron";
const PAYLOAD: &str = r#"(schema_version: 114, name: "Base", entities: [
    (stable_id: 1, name: "Root", tag: "", translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0)),
    (stable_id: 11, name: "Image", tag: "", parent_id: Some(1), translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0), sprite: Some((order_in_layer: 1))),
])"#;

fn fixture() -> (StagingDir, EditorState) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let base = create_prefab_asset(&root, BASE, PAYLOAD.as_bytes()).unwrap();
    let mut state = EditorState::default();
    state.project_root = root;
    state.assets_root = state.project_root.join("assets");
    state.current_dir = state.assets_root.clone();
    state.focus_panel = FocusPanel::Project;
    control_actions::inspect_asset(&mut state, base.path);
    (stage, state)
}

fn creation_command(state: &EditorState) -> (String, bool, String) {
    crate::context_menus::build_project_context_menu(state).into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, enabled, shortcut, .. } if id.starts_with(CREATE_PREFAB_VARIANT) => Some((id, enabled, shortcut)),
        _ => None,
    }).unwrap()
}

fn creation(state: &EditorState) -> (bool, String) {
    let (_, enabled, reason) = creation_command(state);
    (enabled, reason)
}

fn create(state: &mut EditorState) -> Result<(), String> {
    let (id, _, _) = creation_command(state);
    state.create_prefab_variant(id.strip_prefix(CREATE_PREFAB_VARIANT).and_then(|value| value.parse().ok()))
}

fn layout(app: &App, state: &EditorState) -> UiTree {
    super::super::clear_frame(state);
    let mut tree = UiTree::new();
    let panel = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, 280.0);
    tree.set_root(panel);
    tree.compute_layout(200.0, 280.0);
    if super::super::place_focus(&mut tree, app, state) { tree.compute_layout(200.0, 280.0); }
    tree
}

fn patched_variant(state: &mut EditorState) -> (std::path::PathBuf, PrefabFieldId) {
    create(state).unwrap();
    let path = state.selected_asset.clone().unwrap();
    let mut document = PrefabVariantDocument::from_ron(&fs::read_to_string(&path).unwrap()).unwrap();
    let field: PrefabFieldId = "sprite.order_in_layer".parse().unwrap();
    document.set_patch(11, &field, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&3).unwrap()).unwrap())).unwrap();
    fs::write(&path, document.to_ron().unwrap()).unwrap();
    state.refresh_assets();
    (path, field)
}

#[test]
fn prefab_variant_asset_create_select_and_instantiate_multiple_layers() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let base = state.selected_asset.clone().unwrap();
    let base_meta = fs::read(AssetMeta::sidecar_path(&base)).unwrap();
    let base_guid = AssetMeta::read(&base, BASE, me_asset::ImporterKind::Prefab).unwrap().guid;
    assert_eq!(creation(&state), (true, String::new()));
    assert!(control_actions::handle_unity_command(&creation_command(&state).0, &mut state, &mut app, None));
    let variant = state.selected_asset.clone().unwrap();
    assert_ne!(variant, base);
    assert_eq!(state.current_dir, base.parent().unwrap());
    let doc = PrefabVariantDocument::from_ron(&fs::read_to_string(&variant).unwrap()).unwrap();
    assert_eq!(doc.base, PrefabSourceRef { guid: Some(base_guid), path: BASE.into() });
    assert!(doc.patches.is_empty());
    let guid = AssetMeta::read(&variant, &state.rel_path(&variant), me_asset::ImporterKind::Prefab).unwrap().guid;
    assert_ne!(guid, base_guid);
    let parent_before = fs::read(&variant).unwrap();
    let parent_meta = fs::read(AssetMeta::sidecar_path(&variant)).unwrap();
    assert_eq!(creation(&state), (true, String::new()));
    create(&mut state).unwrap();
    let child = state.selected_asset.clone().unwrap();
    let child_doc = PrefabVariantDocument::from_ron(&fs::read_to_string(&child).unwrap()).unwrap();
    assert_eq!(child_doc.base, PrefabSourceRef { guid: Some(guid), path: state.rel_path(&variant) });
    assert!(child_doc.patches.is_empty());
    let child_guid = AssetMeta::read(&child, &state.rel_path(&child), me_asset::ImporterKind::Prefab).unwrap().guid;
    assert_ne!(child_guid, guid);
    assert_ne!(child_guid, base_guid);
    let tree = layout(&app, &state);
    assert!(find_rect(&tree, "PrefabVariantAsset::Ancestor1::0").is_some());
    assert_eq!(fs::read(&variant).unwrap(), parent_before);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&variant)).unwrap(), parent_meta);
    assert_eq!(fs::read(&base).unwrap(), PAYLOAD.as_bytes());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&base)).unwrap(), base_meta);
    state.open_prefab_asset(&variant, &mut app, Vec3::ZERO).unwrap();
    let node = app.world.get::<PrefabInstanceNode>(state.selected.unwrap()).unwrap();
    assert_eq!(node.source.guid, Some(guid));
    assert_eq!(node.source_entity_id, 1);
    state.open_prefab_asset(&child, &mut app, Vec3::ZERO).unwrap();
    let node = app.world.get::<PrefabInstanceNode>(state.selected.unwrap()).unwrap();
    assert_eq!(node.source.guid, Some(child_guid));
    assert_eq!(node.source_entity_id, 1);
    let instance = node.instance_root;
    control_actions::inspect_asset(&mut state, base);
    assert!(control_actions::handle_unity_command("AssetFindRefsBtn", &mut state, &mut app, None));
    let hits = crate::asset_db::scene_refs::entities(&app, &state).unwrap();
    let inherited: Vec<_> = hits.into_iter().filter(|&entity| app.world.get::<PrefabInstanceNode>(entity).is_some_and(|link| link.instance_root == instance)).collect();
    assert_eq!(inherited, [instance]);
}

#[test]
fn prefab_variant_asset_reverts_the_inline_scaler_without_removing_canvas_patches() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let base = state.selected_asset.clone().unwrap();
    let mut template: me_scene::PrefabAsset = ron::from_str(PAYLOAD).unwrap();
    template.entities[0].ui_canvas = Some(Default::default());
    template.entities[0].rect_transform = Some(Default::default());
    let bytes = ron::to_string(&template).unwrap();
    fs::write(&base, &bytes).unwrap();
    create(&mut state).unwrap();
    let path = state.selected_asset.clone().unwrap();
    let read = || PrefabVariantDocument::from_ron(&fs::read_to_string(&path).unwrap()).unwrap();
    let mut doc = read();
    for (field, value) in [("ui_canvas.scale_factor", PrefabFieldValue::new(&2.5_f32)), ("ui_canvas.sorting_order", PrefabFieldValue::new(&7_i32))] {
        doc.set_patch(1, &field.parse().unwrap(), Some(PrefabVariantOp::set(&value.unwrap()).unwrap())).unwrap();
    }
    fs::write(&path, doc.to_ron().unwrap()).unwrap();
    state.refresh_assets();
    let tree = layout(&app, &state);
    let scaler = format!("{COMPONENT}1/canvas_scaler");
    assert!(find_rect(&tree, &scaler).is_some() && find_rect(&tree, &format!("{COMPONENT}1/ui_canvas")).is_some());
    assert_eq!(fields::title("ui_canvas.scale_factor"), "Canvas Scaler · Scale Factor");
    assert!(click(&scaler, &mut state, &mut app));
    assert!(apply::command(apply::CONFIRM, &mut state, &mut app));
    assert!(apply::writing(&state));
    apply::finish_write(&mut state, &mut app);
    let next = read();
    assert_eq!(next.patches.len(), 1);
    assert_eq!(next.patches[0].fields.len(), 1);
    assert_eq!(next.patches[0].fields[0].key, "ui_canvas.sorting_order");
    assert_eq!(fs::read(&base).unwrap(), bytes.as_bytes());
}

#[test]
fn prefab_variant_asset_narrow_panel_wraps_and_reveals_each_scope() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let (_, field) = patched_variant(&mut state);
    let tree = layout(&app, &state);
    assert_eq!(find_rect(&tree, ANCHOR).unwrap().width, 200.0);
    assert!(tree.iter().filter(|(_, node)| node.name.starts_with("PrefabVariantAsset::BasePath::")).count() > 1);
    let field_id = format!("{FIELD}11/sprite.order_in_layer");
    let component_id = format!("{COMPONENT}11/sprite");
    assert_eq!(scope(ALL), Some((None, PrefabApplyScope::Instance)));
    assert_eq!(scope(&field_id), Some((Some(11), PrefabApplyScope::Field(field))));
    assert_eq!(scope(&component_id), Some((Some(11), PrefabApplyScope::Component("sprite".parse().unwrap()))));
    for id in [LOCATE, ALL, &field_id, &component_id] {
        assert!(key(KeyCode::Tab, false, false, &mut state, &mut app));
        assert_eq!(state.prefab_ui.keyboard.as_deref(), Some(id));
        let tree = layout(&app, &state);
        let body = find_rect(&tree, "InspectorBody").unwrap();
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.height >= 24.0 && rect.x >= body.x && rect.x + rect.width <= body.x + body.width);
        assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
    }
}

#[test]
fn prefab_variant_asset_200px_actions_open_shared_confirmation_and_cancel_cleanly() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let (path, _) = patched_variant(&mut state);
    let revision = fs::read(&path).unwrap();
    for id in ["PrefabVariantAssetField_11/sprite.order_in_layer", "PrefabVariantAssetComponent_11/sprite", ALL] {
        layout(&app, &state);
        assert!(click(id, &mut state, &mut app));
        let mut tree = UiTree::new();
        let root = tree.spawn("TestWindow", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        let panel = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 200.0, 640.0);
        tree.set_style(panel, UiStyle { absolute_pos: Some([680.0, 0.0]), ..tree.get(panel).unwrap().style });
        tree.add_child(root, panel);
        tree.set_root(root);
        tree.compute_layout(880.0, 640.0);
        crate::menus::attach_active_popover(&mut tree, root, &mut app, &state, 880.0, 640.0);
        tree.compute_layout(880.0, 640.0);
        let popup = find_rect(&tree, "PrefabOverridesPopup").unwrap();
        let cancel = find_rect(&tree, apply::CANCEL).unwrap();
        let confirm = find_rect(&tree, apply::CONFIRM).unwrap();
        assert_eq!(popup.width, 192.0);
        assert!(cancel.height >= 24.0 && confirm.height >= 24.0 && cancel.y + cancel.height <= confirm.y);
        for (button, rect) in [(apply::CANCEL, cancel), (apply::CONFIRM, confirm)] {
            assert!(rect.x >= popup.x && rect.x + rect.width <= popup.x + popup.width);
            assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), button);
        }
        assert_eq!(state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
        assert!(apply::key(Some(KeyCode::Escape), true, false, [false; 3], &mut state, &mut app));
        assert_eq!(state.selected_asset.as_ref(), Some(&path));
        assert_eq!(fs::read(&path).unwrap(), revision);
    }
}

#[test]
fn prefab_variant_asset_rejects_multi_selection_and_foreign_inspection() {
    use crate::project_panel::{rows::Cursor, selection};

    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let base = state.selected_asset.clone().unwrap();
    let other = create_prefab_asset(&state.project_root, "assets/Prefabs/Other.prefab.ron", PAYLOAD.as_bytes()).unwrap();
    let base_cursor = Cursor::Asset(base.clone());
    selection::single(&state, base_cursor.clone());
    let original_command = creation_command(&state).0;
    let other_cursor = Cursor::Asset(other.path.clone());
    selection::modified_click(&mut state, other_cursor.clone(), true, false);
    assert_eq!(selection::count(&state), 2);
    assert_eq!(creation(&state), (false, "Select one Base Prefab in Project".into()));
    assert!(control_actions::handle_unity_command(&original_command, &mut state, &mut app, None));
    assert_eq!(state.selected_asset.as_ref(), Some(&base));

    selection::modified_click(&mut state, base_cursor, true, false);
    assert_eq!(selection::count(&state), 1);
    assert!(!creation(&state).0);
    assert!(control_actions::handle_unity_command(&original_command, &mut state, &mut app, None));
    assert_eq!(state.selected_asset.as_ref(), Some(&base));
    assert_eq!(fs::read_dir(base.parent().unwrap()).unwrap().count(), 4);

    control_actions::inspect_asset(&mut state, other.path.clone());
    selection::single(&state, other_cursor);
    let (fresh_command, enabled, _) = creation_command(&state);
    assert!(enabled);
    assert_ne!(fresh_command, original_command);
    assert!(control_actions::handle_unity_command(&original_command, &mut state, &mut app, None));
    control_actions::handle_unity_command("AssetCreate_PrefabVariant", &mut state, &mut app, None);
    assert!(state.create_prefab_variant(None).is_err());
    assert_eq!(state.selected_asset.as_ref(), Some(&other.path));
    assert_eq!(fs::read_dir(base.parent().unwrap()).unwrap().count(), 4);
    assert!(control_actions::handle_unity_command(&fresh_command, &mut state, &mut app, None));
    assert_ne!(state.selected_asset.as_ref(), Some(&other.path));
}

#[test]
fn prefab_variant_asset_rejects_moved_base_even_when_original_path_is_reused() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let base = state.selected_asset.clone().unwrap();
    let (original_command, enabled, _) = creation_command(&state);
    assert!(enabled);
    let moved_folder = state.assets_root.join("Moved");
    fs::create_dir(&moved_folder).unwrap();
    let moved = moved_folder.join(base.file_name().unwrap());
    fs::rename(&base, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&base), AssetMeta::sidecar_path(&moved)).unwrap();
    assert!(!creation(&state).0);
    assert!(create(&mut state).is_err());
    create_prefab_asset(&state.project_root, BASE, PAYLOAD.as_bytes()).unwrap();

    assert!(!creation(&state).0);
    assert!(create(&mut state).is_err());
    state.refresh_assets();
    assert!(creation(&state).0);
    assert!(control_actions::handle_unity_command(&original_command, &mut state, &mut app, None));
    assert_eq!(state.selected_asset.as_ref(), Some(&base));
    assert_eq!(fs::read_dir(moved_folder).unwrap().count(), 2);
    assert_eq!(fs::read_dir(base.parent().unwrap()).unwrap().count(), 2);
}

#[test]
fn prefab_variant_asset_rejects_changed_base_identity_and_shows_chain_failure() {
    let (_stage, mut state) = fixture();
    let app = crate::build_editor_app(true);
    let base = state.selected_asset.clone().unwrap();
    assert!(creation(&state).0);
    let meta = AssetMeta::sidecar_path(&base);
    let original = fs::read(&meta).unwrap();
    let mut replacement = AssetMeta::read(&base, BASE, me_asset::ImporterKind::Prefab).unwrap();
    replacement.guid = me_base::AssetGuid::from_hash(b"Prefab base replaced");
    replacement.write(&base).unwrap();
    assert!(create(&mut state).is_err());
    assert_eq!(state.selected_asset.as_ref(), Some(&base));
    fs::write(meta, original).unwrap();
    create(&mut state).unwrap();
    let path = state.selected_asset.clone().unwrap();
    let variant = state.inspect_prefab_asset(&path).entry.as_ref().unwrap().state.resolved_source().unwrap();
    let mut document = PrefabVariantDocument::from_ron(&fs::read_to_string(&path).unwrap()).unwrap();
    document.base = variant;
    fs::write(path, document.to_ron().unwrap()).unwrap();
    state.refresh_assets();
    assert!(!creation(&state).0);
    let tree = layout(&app, &state);
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "PrefabVariantCycle")));
    assert!(find_rect(&tree, RESCAN).is_some());
    assert!(find_rect(&tree, ALL).is_none());
    assert!(create(&mut state).is_err());
}
