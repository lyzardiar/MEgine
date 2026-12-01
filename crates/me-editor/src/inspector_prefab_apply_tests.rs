use super::{changed_instances, fs, rect, Inspector, MouseButton, KeyCode, SOURCE, GREEN};
use crate::{controls_ctx::hover_name, inspector_panel::prefab::{apply, prefab_ops}, state::OpenMenu, workspace::find_rect};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::{UiTree, WidgetKind};

const WIDTH: f32 = 200.0;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

fn click(editor: &mut Inspector, id: &str) {
    let tree = editor.tree(WIDTH);
    editor.click(&tree, id, MouseButton::Left);
}

fn field(editor: &mut Inspector, control: &str) {
    let inspector = editor.tree(WIDTH);
    editor.click(&inspector, control, MouseButton::Right);
    assert_eq!(editor.state.open_menu, OpenMenu::PrefabFieldContext);
    click(editor, "FieldCtx_ApplyField");
}

fn confirm(editor: &mut Inspector) {
    click(editor, apply::CONFIRM);
    assert!(apply::writing(&editor.state));
    editor.press(KeyCode::Escape);
    assert!(apply::writing(&editor.state));
    apply::finish_write(&mut editor.state, &mut editor.app);
}

fn text(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn narrow_actions(tree: &UiTree, controls: &[&str]) {
    let popup = rect(tree, "PrefabOverridesPopup");
    let confirm = rect(tree, "PrefabApplyConfirm");
    assert_eq!((popup.width, confirm.width), (192.0, 180.0));
    assert!((confirm.x - popup.x - 6.0).abs() < 0.01);
    let mut bottom = 0.0;
    for id in controls {
        let button = rect(tree, id);
        assert_eq!(button.width, 180.0);
        assert!(button.height >= 24.0 && button.y >= bottom && button.y + button.height <= popup.y + popup.height);
        assert_eq!(hover_name(tree, button.x + button.width * 0.5, button.y + button.height * 0.5), *id);
        bottom = button.y + button.height;
    }
}

#[test]
fn prefab_apply_field_confirmation_is_scoped_and_safe_by_default() {
    let mut editor = changed_instances();
    editor.select(101);
    let history = editor.undo_len();
    let source = editor.project.asset(SOURCE);
    let original = fs::read(&source).unwrap();
    let meta = me_asset::AssetMeta::sidecar_path(&source);
    let sidecar = fs::read(&meta).unwrap();
    field(&mut editor, "OpenColor_Sprite");
    let popup = editor.tree(WIDTH);
    narrow_actions(&popup, &[apply::CANCEL, apply::CONFIRM]);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    assert_eq!(text(&popup, "PrefabApplyConfirm::title"), "Apply Field");
    let details = text(&popup, "PrefabApplyDetails::line");
    for label in ["BannerUnit.prefab.ron", "Sprite · Color", "1 overrides to write", "retain local overrides"] {
        assert!(details.contains(label), "{details}");
    }
    assert!(!details.contains("Order in Layer"));
    editor.press(KeyCode::Enter);
    assert!(find_rect(&editor.tree(WIDTH), "PrefabApplyConfirm").is_none());
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("OpenColor_Sprite"));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(editor.undo_len(), history);
    field(&mut editor, "OpenColor_Sprite");
    editor.tree(WIDTH);
    editor.press(KeyCode::Tab);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CONFIRM));
    editor.press(KeyCode::Space);
    assert!(text(&editor.tree(WIDTH), "PrefabApplyFeedback::").contains("Applying"));
    assert_eq!(fs::read(&source).unwrap(), original);
    apply::finish_write(&mut editor.state, &mut editor.app);
    assert_ne!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(meta).unwrap(), sidecar);
    assert_eq!(editor.sprite(101).color, RED);
    assert_eq!(editor.sprite(201).color, GREEN);
    assert_eq!(editor.sprite(101).order_in_layer, 5);
    assert!(!editor.node(101).overridden_fields.contains("sprite.color"));
    assert!(editor.node(101).overridden_fields.contains("sprite.order_in_layer"));
    assert_eq!(editor.undo_len(), history);
    assert!(text(&editor.tree(WIDTH), "InspPrefabBanner::applied").contains("Applied 1 overrides"));
}

#[test]
fn prefab_apply_component_ghost_and_all_share_the_same_confirmation() {
    let mut editor = changed_instances();
    editor.select(101);
    click(&mut editor, "CompMenu_Sprite");
    click(&mut editor, apply::COMPONENT);
    assert_eq!(text(&editor.tree(WIDTH), "PrefabApplyConfirm::title"), "Apply Component");
    assert_eq!(editor.state.prefab_ui.apply.session.as_ref().unwrap().preview.as_ref().unwrap().items().len(), 2);
    editor.press(KeyCode::Escape);
    editor.tree(WIDTH);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("CompMenu_Sprite"));
    let entity_bits = editor.entity(101).to_bits();
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Remove Sprite".into(), ops: vec![
        SceneOp::SetPrefabField { entity_bits, field_key: "sprite".into(), value: None },
    ] }).unwrap();
    let ghost = apply::ghost_menu("sprite");
    click(&mut editor, &ghost);
    click(&mut editor, apply::COMPONENT);
    assert!(text(&editor.tree(WIDTH), "PrefabApplyDetails::line").contains("Remove Sprite"));
    click(&mut editor, apply::CANCEL);
    editor.tree(WIDTH);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some(ghost.as_str()));

    editor.select(100);
    click(&mut editor, "PrefabOverridesBtn");
    click(&mut editor, apply::ALL);
    let popup = editor.tree(WIDTH);
    narrow_actions(&popup, &[apply::CANCEL, apply::CONFIRM]);
    assert_eq!(text(&popup, "PrefabApplyConfirm::title"), "Apply All");
    let session = editor.state.prefab_ui.apply.session.as_ref().unwrap();
    assert!(session.preview.as_ref().unwrap().kept().iter().any(|item| item == "Root placement and name"));
    confirm(&mut editor);
    assert!(editor.app.world.get::<me_render::SpriteRenderer>(editor.entity(201)).is_none());
}

#[test]
fn prefab_apply_conflict_review_and_retry_keep_unwritten_state() {
    let mut editor = changed_instances();
    editor.select(101);
    editor.state.scene_dirty = false;
    let history = editor.undo_len();
    let source = editor.project.asset(SOURCE);
    field(&mut editor, "OpenColor_Sprite");
    let mut external = fs::read(&source).unwrap();
    external.push(b'\n');
    fs::write(&source, &external).unwrap();
    confirm(&mut editor);
    assert_eq!(fs::read(&source).unwrap(), external);
    let review = editor.tree(WIDTH);
    narrow_actions(&review, &[apply::CANCEL, apply::REVIEW]);
    assert!(text(&review, "PrefabApplyFeedback::").contains("Prefab or overrides changed"));
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    assert!(!editor.state.scene_dirty);
    click(&mut editor, apply::REVIEW);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    let mut readonly = fs::metadata(&source).unwrap().permissions();
    let writable = readonly.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&source, readonly).unwrap();
    confirm(&mut editor);
    fs::set_permissions(&source, writable).unwrap();
    let error = editor.tree(WIDTH);
    narrow_actions(&error, &[apply::CANCEL, apply::RETRY]);
    assert!(text(&error, "PrefabApplyFeedback::").contains("Couldn’t write"));
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::FEEDBACK));
    assert_eq!(fs::read(&source).unwrap(), external);
    assert_eq!(editor.undo_len(), history);
    assert!(!editor.state.scene_dirty);
    click(&mut editor, apply::RETRY);
    apply::finish_write(&mut editor.state, &mut editor.app);
    assert_ne!(fs::read(&source).unwrap(), external);
    assert!(!editor.node(101).overridden_fields.contains("sprite.color"));
}

#[test]
fn prefab_apply_written_source_freezes_siblings_until_rescan() {
    let mut editor = changed_instances();
    editor.select(101);
    editor.state.scene_dirty = false;
    let source = editor.project.asset(SOURCE);
    let original = fs::read(&source).unwrap();
    let meta = me_asset::AssetMeta::sidecar_path(&source);
    let sidecar = fs::read(&meta).unwrap();
    field(&mut editor, "CanvasEdit_OrderInLayer");
    apply::fail_next_refresh_after_write(&mut editor.state, "Injected scene refresh failure");
    confirm(&mut editor);
    let saved = fs::read(&source).unwrap();
    assert_ne!(saved, original);
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.sprite(201).order_in_layer, 0);
    assert_eq!(editor.node(101).overridden_fields.contains("sprite.order_in_layer"), true);
    let pending = editor.tree(WIDTH);
    assert!(text(&pending, "PrefabApplyFeedback::").contains("Scene refresh failed"));
    narrow_actions(&pending, &[apply::CANCEL, apply::RESCAN]);

    editor.state.reload_prefab_sources(&mut editor.app);
    assert_eq!(editor.sprite(201).order_in_layer, 0);
    editor.select(201);
    assert!(text(&editor.tree(WIDTH), "PrefabApplyPendingRow::label").contains("refresh pending"));
    click(&mut editor, "PrefabOverridesBtn");
    let list = editor.tree(WIDTH);
    assert!(!editor.state.prefab_ui.apply.actions.borrow().contains(&apply::ALL));
    editor.click(&list, apply::ALL, MouseButton::Left);
    assert!(editor.state.prefab_ui.apply.session.is_none());
    editor.press(KeyCode::Escape);
    fs::write(&source, b"malformed external replacement").unwrap();
    click(&mut editor, apply::RESCAN);
    assert!(apply::pending_refresh(&editor.state));
    assert_eq!(editor.sprite(201).order_in_layer, 0);
    fs::write(&source, &saved).unwrap();
    let saved_time = fs::metadata(&source).unwrap().modified().unwrap();
    click(&mut editor, apply::RESCAN);
    assert_eq!(fs::read(&source).unwrap(), saved);
    assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(), saved_time);
    assert_eq!(fs::read(meta).unwrap(), sidecar);
    assert_eq!(editor.sprite(201).order_in_layer, 5);
    assert!(!editor.node(101).overridden_fields.contains("sprite.order_in_layer"));
    assert!(!apply::pending_refresh(&editor.state));
    assert!(editor.state.scene_dirty);
}

#[test]
fn prefab_apply_narrow_long_path_outside_click_and_play_gate() {
    let mut editor = changed_instances();
    let original_path = editor.project.asset(SOURCE);
    let source = original_path.with_file_name(format!("{}BannerUnit.prefab.ron", "LongAuthoringPath".repeat(6)));
    let original_meta = me_asset::AssetMeta::sidecar_path(&original_path);
    let meta = me_asset::AssetMeta::sidecar_path(&source);
    fs::rename(&original_path, &source).unwrap();
    fs::rename(original_meta, &meta).unwrap();
    editor.project.files.extend([source.clone(), meta]);
    editor.state.reload_prefab_sources(&mut editor.app);
    editor.select(101);
    let original = fs::read(&source).unwrap();
    let history = editor.undo_len();
    let dirty = editor.state.scene_dirty;
    field(&mut editor, "OpenColor_Sprite");
    let popup = editor.tree(WIDTH);
    narrow_actions(&popup, &[apply::CANCEL, apply::CONFIRM]);
    let viewport = rect(&popup, "PrefabApplyDetails");
    for (_, node) in popup.iter().filter(|(_, node)| node.name.starts_with("PrefabApplyDetails::line")) {
        let bounds = node.computed_rect;
        assert!(bounds.x >= viewport.x && bounds.x + bounds.width <= viewport.x + viewport.width + 0.01);
    }
    assert!(text(&popup, "PrefabApplyDetails::line").replace(' ', "").contains(source.file_name().unwrap().to_str().unwrap()));
    assert!(!apply::pointer(&popup, [450.0, 320.0], true, &mut editor.state, &mut editor.app));
    assert!(editor.state.prefab_ui.apply.session.is_none());
    assert_eq!(editor.undo_len(), history);
    assert_eq!(editor.state.scene_dirty, dirty);

    field(&mut editor, "OpenColor_Sprite");
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert!(editor.state.prefab_ui.apply.session.is_none());
    let entity = editor.state.inspected_entity().unwrap();
    let scope = me_scene::transaction::PrefabApplyScope::Field("sprite.color".parse().unwrap());
    assert_eq!(apply::scope_reason(&editor.app, &editor.state, entity, &scope), Some("Apply disabled in Play Mode"));
    apply::open(&mut editor.state, &mut editor.app, entity, scope);
    assert!(editor.state.prefab_ui.apply.session.is_none());
    assert_eq!(fs::read(&source).unwrap(), original);
}
