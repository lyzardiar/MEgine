use super::{changed_instances, fs, rect, Inspector, MouseButton, KeyCode, SCENE, SOURCE, BLUE, GREEN};
use crate::{controls_ctx::hover_name, inspector_panel::prefab::{apply, prefab_ops}, state::{FocusPanel, OpenMenu}, workspace::find_rect};
use me_scene::{PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, prefab_diff::PrefabFieldValue,
    prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantOp}, transaction::PrefabApplyScope};
use me_ui::{UiTree, WidgetKind};

const WIDTH: f32 = 200.0;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const VARIANT: &str = "Prefabs/Banner Variant.prefab.ron";

fn click(editor: &mut Inspector, id: &str) {
    let tree = editor.tree(WIDTH);
    editor.click(&tree, id, MouseButton::Left);
}

fn field(editor: &mut Inspector, control: &str) {
    let mut inspector = editor.tree(WIDTH);
    let target = rect(&inspector, control);
    let body = rect(&inspector, "InspectorBody");
    if target.y < body.y || target.y + target.height > body.y + body.height {
        crate::inspector_panel::prefab::focus(&mut editor.state, control.into());
        inspector = editor.tree(WIDTH);
    }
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

const NESTED_PARENT: &str = "Prefabs/P.prefab.ron";
const NESTED_CHILD: &str = "Prefabs/C.prefab.ron";
const NESTED_SCENE: &str = "scenes/TwoInstances.mscene.ron";
const NESTED_COLOR: &str = "ui_image.color";
const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];

fn nested_inspector() -> Inspector {
    let project = super::Project::stage_fixture("assets/prefab-nested-instances", &[NESTED_PARENT, NESTED_CHILD, NESTED_SCENE]);
    let mut editor = Inspector::open(project, NESTED_SCENE);
    let child = editor.project.asset(NESTED_CHILD);
    let source = fs::read_to_string(&child).unwrap();
    assert!(source.contains("color: (1.0, 0.0, 0.0, 1.0)"));
    fs::write(&child, source.replace("color: (1.0, 0.0, 0.0, 1.0)", "color: (0.0, 0.0, 1.0, 1.0)")).unwrap();
    prefab_ops::rescan_sources(&mut editor.state, &mut editor.app);
    editor.select(221);
    if find_rect(&editor.tree(WIDTH), "OpenColor_UiImage").is_none() { nested_click(&mut editor, "Fold_UiImage"); }
    editor
}

fn nested_click(editor: &mut Inspector, id: &str) {
    crate::inspector_panel::prefab::focus(&mut editor.state, id.into());
    click(editor, id);
}

fn nested_colors(editor: &Inspector) -> [[f32; 4]; 4] {
    [121, 131, 221, 231].map(|id| editor.app.world.get::<me_scene::UiImage>(editor.entity(id)).unwrap().color)
}

#[test]
fn prefab_nested_locked_sibling_blocks_only_its_position_and_whole_instance_actions() {
    let mut editor = nested_inspector();
    let before = nested_colors(&editor);
    let history = editor.undo_len();
    editor.select(220);
    let locked = editor.entity(221);
    editor.state.locked_entities.insert(locked.to_bits());
    for action in ["PrefabRevertNestedPositionBtn", "PrefabUnpackBtn", "HierPrefabUnpack", "PrefabRevertAllBtn"] {
        assert!(prefab_ops::click(action, &mut editor.state, &mut editor.app));
        assert_eq!(nested_colors(&editor), before);
        assert_eq!(editor.undo_len(), history);
        assert!(editor.app.world.get::<me_scene::PrefabInstanceNode>(locked).is_some());
    }
    // Moving the lock to another position in this instance must not lock #20.
    editor.state.locked_entities.clear();
    let other = editor.entity(231);
    editor.state.locked_entities.insert(other.to_bits());
    nested_click(&mut editor, "PrefabRevertNestedPositionBtn");
    assert_eq!(nested_colors(&editor), [GREEN, BLUE, GREEN, BLUE]);
    assert_eq!(editor.undo_len(), history + 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(nested_colors(&editor), before);
}

#[test]
fn prefab_nested_scene_revert_and_rescan_at_200px() {
    let mut editor = nested_inspector();
    let unchanged = [GREEN, BLUE, YELLOW, BLUE];
    let reverted = [GREEN, BLUE, GREEN, BLUE];
    let scene_ids = [121, 131, 221, 231].map(|id| editor.entity(id));
    let tree = editor.tree(WIDTH);
    assert!(text(&tree, "PrefabNestedOrigin::").contains("C → P → Scene"));
    assert!(text(&tree, "PrefabNestedPosition::").contains("Position #20"));
    editor.click(&tree, "PrefabSelectAssetBtn", MouseButton::Left);
    assert_eq!(editor.state.focus_panel, FocusPanel::Project);
    assert_eq!(editor.state.selected_asset, Some(editor.project.asset(NESTED_PARENT)));
    editor.select(221);
    nested_click(&mut editor, "PrefabSelectNestedChildBtn");
    assert_eq!(editor.state.selected_asset, Some(editor.project.asset(NESTED_CHILD)));
    editor.select(221);

    let color = "OpenColor_UiImage";
    crate::inspector_panel::prefab::focus(&mut editor.state, color.into());
    let tree = editor.tree(WIDTH);
    editor.click(&tree, color, MouseButton::Right);
    click(&mut editor, "FieldCtx_RevertField");
    assert_eq!(nested_colors(&editor), reverted);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(nested_colors(&editor), unchanged);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(nested_colors(&editor), reverted);
    editor.state.undo(&mut editor.app).unwrap();

    let entries = crate::inspector_panel::prefab::inspector_prefab_popup::component_entries(&editor.app, &editor.state, scene_ids[2], "ui_image");
    assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: true, shortcut, .. }
        if id == apply::COMPONENT && shortcut.is_empty())));
    let history = editor.undo_len();
    nested_click(&mut editor, "CompMenu_UiImage");
    click(&mut editor, "CompCtx_RevertComp");
    assert_eq!(editor.undo_len(), history + 1);
    assert_eq!(nested_colors(&editor), reverted);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(nested_colors(&editor), unchanged);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(nested_colors(&editor), reverted);
    editor.state.undo(&mut editor.app).unwrap();
    nested_click(&mut editor, "PrefabOverridesBtn");
    let list = editor.tree(WIDTH);
    assert!(editor.state.prefab_ui.apply.actions.borrow().contains(&apply::ALL));
    assert!(text(&list, "PrefabOvrItem_221_ui_image.color::origin").contains("P → Instance"));
    editor.press(KeyCode::Escape);

    editor.field(231, NESTED_COLOR, &YELLOW);
    let placement = editor.app.world.get::<me_scene::RectTransform>(editor.entity(220)).unwrap().anchored_position;
    for (action, result) in [("PrefabRevertNestedPositionBtn", [GREEN, BLUE, GREEN, YELLOW]), ("PrefabRevertAllBtn", reverted)] {
        let history = editor.undo_len();
        nested_click(&mut editor, action);
        assert_eq!(editor.undo_len(), history + 1);
        assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(action));
        assert_eq!(nested_colors(&editor), result);
        assert_eq!(editor.app.world.get::<me_scene::RectTransform>(editor.entity(220)).unwrap().anchored_position, placement);
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(nested_colors(&editor), [GREEN, BLUE, YELLOW, YELLOW]);
        editor.state.redo(&mut editor.app).unwrap();
        assert_eq!(nested_colors(&editor), result);
        editor.state.undo(&mut editor.app).unwrap();
    }
    editor.state.undo(&mut editor.app).unwrap();

    let child = editor.project.asset(NESTED_CHILD);
    let bytes = fs::read(&child).unwrap();
    fs::remove_file(&child).unwrap();
    prefab_ops::rescan_sources(&mut editor.state, &mut editor.app);
    let broken = editor.tree(WIDTH);
    assert!(text(&broken, "PrefabOverridesBtn").contains("Stored (1)"));
    assert!(text(&broken, "PrefabNestedIssue::").contains("Position #20"));
    assert_eq!(nested_colors(&editor), unchanged);
    fs::write(&child, &bytes).unwrap();
    nested_click(&mut editor, "PrefabRescanSourceBtn");
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some("PrefabOverridesBtn"));
    assert!(matches!(editor.node(221).source_state, me_scene::PrefabSourceState::Resolved { .. }));
    for (image, control) in scene_ids.into_iter().zip([122, 132, 222, 232]) {
        assert_eq!(editor.app.world.get::<me_scene::UiSlider>(editor.entity(control)).unwrap().target_graphic.target(), Some(image));
    }
}

fn nested_apply_all(editor: &mut Inspector) {
    nested_click(editor, "PrefabOverridesBtn");
    nested_click(editor, apply::ALL);
}

#[test]
fn prefab_nested_apply_all_publishes_owned_and_nested_fields_in_one_history_step() {
    let mut editor = nested_inspector();
    editor.field(121, NESTED_COLOR, &RED);
    editor.field(131, "ui_image.raycast_target", &true);
    editor.field(231, "ui_image.raycast_target", &true);
    editor.field(231, NESTED_COLOR, &YELLOW);
    editor.field(200, "rect_transform.size_delta", &[124.0_f32, 32.0]);
    editor.select(200);

    let files = [NESTED_PARENT, NESTED_CHILD, NESTED_SCENE].map(|file| editor.project.asset(file));
    let file_bytes = || files.each_ref().map(|path| fs::read(path).unwrap());
    let before = file_bytes();
    let history = editor.undo_len();
    let before_scene = me_scene::capture_scene_document(&mut editor.app.world, "");
    let placements = [100, 120, 130, 200, 220, 230].map(|id| editor.app.world.get::<me_scene::RectTransform>(editor.entity(id)).unwrap().anchored_position);
    nested_apply_all(&mut editor);
    let card = editor.tree(WIDTH);
    narrow_actions(&card, &[apply::CANCEL, apply::CONFIRM]);
    let details = text(&card, "PrefabApplyDetails::");
    for label in ["Write target P", "Position #20", "Position #30", "Inherited source C"] {
        assert!(details.contains(label), "{details}");
    }
    let preview = editor.state.prefab_ui.apply.session.as_ref().unwrap().preview.as_ref().unwrap();
    assert_eq!(preview.nested_positions().iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![20, 30]);
    assert_eq!(preview.items().iter().map(|item| (item.source_entity_id, item.nested_position)).collect::<Vec<_>>(), vec![(10, None), (21, Some(20)), (31, Some(30)), (31, Some(30))]);
    assert_eq!(preview.impact().siblings_with_retained_overrides, 1);
    assert_eq!(file_bytes(), before);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));

    confirm(&mut editor);
    let after = file_bytes();
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1..], before[1..]);
    let after_scene = me_scene::capture_scene_document(&mut editor.app.world, "");
    assert_eq!(editor.undo_len(), history + 1);
    assert_eq!(nested_colors(&editor), [RED, YELLOW, YELLOW, YELLOW]);
    assert!(editor.node(121).overridden_fields.contains(NESTED_COLOR));
    assert!(editor.node(131).overridden_fields.contains("ui_image.raycast_target"));
    for id in [200, 221, 231] { assert!(editor.node(id).overridden_fields.is_empty()); }
    assert_eq!([100, 120, 130, 200, 220, 230].map(|id| editor.app.world.get::<me_scene::RectTransform>(editor.entity(id)).unwrap().anchored_position), placements);
    for (image, control) in [(121, 122), (131, 132), (221, 222), (231, 232)] {
        assert_eq!(editor.app.world.get::<me_scene::UiSlider>(editor.entity(control)).unwrap().target_graphic.target(), Some(editor.entity(image)));
    }
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Apply Prefab Overrides"));
    assert_eq!(file_bytes(), before);
    assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, ""), before_scene);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(file_bytes(), after);
    assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, ""), after_scene);
}

#[test]
fn prefab_nested_apply_all_guards_confirmation_and_history_against_disk_edits() {
    let mut editor = nested_inspector();
    editor.field(231, NESTED_COLOR, &YELLOW);
    let files = [NESTED_PARENT, NESTED_CHILD, NESTED_SCENE].map(|file| editor.project.asset(file));
    let file_bytes = || files.each_ref().map(|path| fs::read(path).unwrap());
    let history = editor.undo_len();
    let before_scene = me_scene::capture_scene_document(&mut editor.app.world, "");
    nested_apply_all(&mut editor);
    for path in &files {
        let mut external = fs::read(path).unwrap();
        external.push(b'\n');
        fs::write(path, &external).unwrap();
        let changed = file_bytes();
        confirm(&mut editor);
        assert_eq!(file_bytes(), changed);
        assert_eq!(editor.undo_len(), history);
        assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, ""), before_scene);
        click(&mut editor, apply::REVIEW);
    }
    confirm(&mut editor);
    assert_eq!(editor.undo_len(), history + 1);

    let after = file_bytes();
    let after_scene = me_scene::capture_scene_document(&mut editor.app.world, "");
    let mut changed_child = after[1].clone();
    changed_child.push(b'\n');
    fs::write(&files[1], &changed_child).unwrap();
    assert!(editor.state.undo(&mut editor.app).is_none());
    assert_eq!(file_bytes(), [after[0].clone(), changed_child, after[2].clone()]);
    assert_eq!(editor.undo_len(), history + 1);
    assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, ""), after_scene);
    fs::write(&files[1], &after[1]).unwrap();
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Apply Prefab Overrides"));
}

#[test]
fn prefab_nested_apply_all_blocks_component_removal_that_would_drop_a_sibling_override() {
    let mut editor = nested_inspector();
    editor.field(121, NESTED_COLOR, &RED);
    let entity_bits = editor.entity(221).to_bits();
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Remove Image".into(), ops: vec![
        SceneOp::SetPrefabField { entity_bits, field_key: "ui_image".into(), value: None },
    ] }).unwrap();
    let parent = editor.project.asset(NESTED_PARENT);
    let original = fs::read(&parent).unwrap();
    let history = editor.undo_len();
    nested_apply_all(&mut editor);
    let session = editor.state.prefab_ui.apply.session.as_ref().unwrap();
    assert!(matches!(&session.phase, apply::Phase::Review(reason) if reason.contains("would overwrite local override ui_image.color")));
    assert!(session.preview.is_none());
    assert_eq!(fs::read(parent).unwrap(), original);
    assert_eq!(editor.undo_len(), history);
    assert_eq!(editor.app.world.get::<me_scene::UiImage>(editor.entity(121)).unwrap().color, RED);
}

#[test]
fn prefab_nested_component_writes_two_fields_only_to_the_selected_parent_position() {
    let mut editor = nested_inspector();
    let parent = editor.project.asset(NESTED_PARENT);
    let child = editor.project.asset(NESTED_CHILD);
    let scene = editor.project.asset(NESTED_SCENE);
    let before = [&parent, &child, &scene].map(|path| fs::read(path).unwrap());
    let raycast = |editor: &Inspector| [121, 131, 221, 231].map(|id| editor.app.world.get::<me_scene::UiImage>(editor.entity(id)).unwrap().raycast_target);
    let [initial, second, local, peer] = raycast(&editor);
    assert_eq!(initial, local);
    editor.field(221, "ui_image.raycast_target", &!initial);
    nested_click(&mut editor, "CompMenu_UiImage");
    click(&mut editor, apply::COMPONENT);
    assert_eq!(text(&editor.tree(WIDTH), "PrefabApplyConfirm::title"), "Apply Component");
    let preview = editor.state.prefab_ui.apply.session.as_ref().unwrap().preview.as_ref().unwrap();
    assert_eq!(preview.items().len(), 2);
    assert_eq!(preview.nested_position(), Some(20));
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    assert_eq!(fs::read(&parent).unwrap(), before[0]);
    confirm(&mut editor);
    assert_ne!(fs::read(&parent).unwrap(), before[0]);
    assert_eq!(fs::read(&child).unwrap(), before[1]);
    assert_eq!(fs::read(&scene).unwrap(), before[2]);
    assert_eq!(nested_colors(&editor), [YELLOW, BLUE, YELLOW, BLUE]);
    assert_eq!(raycast(&editor), [!initial, second, !initial, peer]);
    assert!(editor.node(221).overridden_fields.is_empty());
}

#[test]
fn prefab_nested_scene_confirmation_binds_scene_and_both_sources_at_200px() {
    let mut editor = nested_inspector();
    let parent = editor.project.asset(NESTED_PARENT);
    let child = editor.project.asset(NESTED_CHILD);
    let scene = editor.project.asset(NESTED_SCENE);
    let scene_bytes = fs::read(&scene).unwrap();
    let history = editor.undo_len();
    let snapshot = me_scene::capture_scene_document(&mut editor.app.world, "");
    field(&mut editor, "OpenColor_UiImage");
    let card = editor.tree(WIDTH);
    narrow_actions(&card, &[apply::CANCEL, apply::CONFIRM]);
    let details = text(&card, "PrefabApplyDetails::");
    assert!(details.contains("Write target P") && details.contains("Position #20") && details.contains("Inherited source C"));

    let files = [&parent, &child, &scene];
    for changed in files {
        let mut bytes = fs::read(changed).unwrap();
        bytes.push(b'\n');
        fs::write(changed, bytes).unwrap();
        let before = files.map(|path| fs::read(path).unwrap());
        confirm(&mut editor);
        assert_eq!(files.map(|path| fs::read(path).unwrap()), before);
        assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, ""), snapshot);
        assert_eq!(editor.undo_len(), history);
        assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
        if changed == &scene { fs::write(&scene, &scene_bytes).unwrap(); }
        click(&mut editor, apply::REVIEW);
    }
    let child_bytes = fs::read(&child).unwrap();
    let parent_bytes = fs::read(&parent).unwrap();
    confirm(&mut editor);
    assert_eq!(nested_colors(&editor), [YELLOW, BLUE, YELLOW, BLUE]);
    assert!(!editor.node(221).overridden_fields.contains(NESTED_COLOR));
    assert_ne!(fs::read(&parent).unwrap(), parent_bytes);
    assert_eq!(fs::read(&child).unwrap(), child_bytes);
    assert_eq!(fs::read(&scene).unwrap(), scene_bytes);
}

#[test]
fn prefab_apply_rechecks_locks_and_pause_before_writing() {
    for lock in [true, false] {
        let mut editor = changed_instances();
        editor.select(101);
        let source = editor.project.asset(SOURCE);
        let original = fs::read(&source).unwrap();
        let history = editor.undo_len();
        field(&mut editor, "OpenColor_Sprite");
        click(&mut editor, apply::CONFIRM);
        assert!(apply::writing(&editor.state));
        if lock { editor.state.locked_entities.insert(editor.entity(101).to_bits()); } else { editor.state.is_paused = true; }
        apply::finish_write(&mut editor.state, &mut editor.app);
        assert!(!apply::writing(&editor.state));
        assert_eq!(fs::read(&source).unwrap(), original);
        assert_eq!(editor.undo_len(), history);
        assert_eq!(editor.sprite(101).color, RED);
        assert!(editor.node(101).overridden_fields.contains("sprite.color"));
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
fn prefab_apply_agent_override_from_narrow_list_by_keyboard_can_cancel() {
    const FIELD: &str = "nav_agent_3d.speed";
    const ITEM: &str = "PrefabOvrItem_101_nav_agent_3d.speed";
    const APPLY: &str = "PrefabOvrApply_101_nav_agent_3d.speed";
    let project = super::Project::stage();
    let source = project.asset(SOURCE);
    let mut prefab: me_scene::PrefabAsset = ron::from_str(&fs::read_to_string(&source).unwrap()).unwrap();
    prefab.entities.iter_mut().find(|row| row.stable_id == 11).unwrap().nav_agent_3d = Some(Default::default());
    fs::write(&source, ron::to_string(&prefab).unwrap()).unwrap();
    let original = fs::read(&source).unwrap();
    let mut editor = Inspector::open(project, SCENE);
    editor.field(101, FIELD, &13.0_f32);
    let history = editor.undo_len();

    editor.select(100);
    click(&mut editor, "PrefabOverridesBtn");
    let tree = editor.tree(WIDTH);
    let button = rect(&tree, APPLY);
    assert_eq!(hover_name(&tree, button.x + button.width * 0.5, button.y + button.height * 0.5), APPLY);
    crate::inspector_panel::prefab::focus(&mut editor.state, ITEM.into());
    editor.press(KeyCode::Tab);
    editor.press(KeyCode::Tab);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(APPLY));
    editor.press(KeyCode::Enter);
    let popup = editor.tree(WIDTH);
    narrow_actions(&popup, &[apply::CANCEL, apply::CONFIRM]);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    assert_eq!(editor.state.inspected_entity(), Some(editor.entity(101)));
    assert_eq!(text(&popup, "PrefabApplyConfirm::title"), "Apply Field");

    editor.press(KeyCode::Enter);
    assert!(find_rect(&editor.tree(WIDTH), "PrefabApplyConfirm").is_none());
    let target = format!("NavAgent_Speed@{}", editor.entity(101).to_bits());
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some(target.as_str()));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(editor.undo_len(), history);
    assert!(editor.node(101).overridden_fields.contains(FIELD));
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

fn shared_variant() -> (Inspector, PrefabSourceRef) {
    let mut editor = Inspector::new();
    let base = editor.project.asset(SOURCE);
    let base_path = editor.state.rel_path(&base);
    let base_meta = me_asset::AssetMeta::read(&base, &base_path, me_asset::ImporterKind::Prefab).unwrap();
    let mut variant = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name: "Banner Variant".into(),
        base: PrefabSourceRef { guid: Some(base_meta.guid), path: base_path }, patches: Vec::new() };
    variant.set_patch(11, &"sprite.color".parse().unwrap(), Some(PrefabVariantOp::set(&PrefabFieldValue::new(&GREEN).unwrap()).unwrap())).unwrap();
    let asset = editor.project.asset(VARIANT);
    let location = me_asset::create_prefab_asset(&editor.state.project_root, &editor.state.rel_path(&asset), variant.to_ron().unwrap().as_bytes()).unwrap();
    let source = PrefabSourceRef::from(&location);
    editor.project.files.extend([asset.clone(), me_asset::AssetMeta::sidecar_path(&asset)]);
    let scene_path = editor.project.asset(SCENE);
    let mut scene = me_scene::load_scene_ron(&scene_path).unwrap();
    for row in &mut scene.entities {
        if let Some(link) = &mut row.prefab_link { link.source = source.clone(); }
    }
    me_scene::save_scene_ron(&scene_path, &scene).unwrap();
    editor.state.open_scene_document(&scene_path, &mut editor.app).unwrap();
    editor.select(101);
    assert_eq!(editor.sprite(101).color, GREEN);
    assert_eq!(editor.sprite(201).color, GREEN);
    (editor, source)
}

fn history(editor: &Inspector) -> (usize, usize) {
    let transactions = editor.app.world.resource::<TransactionLog>();
    (transactions.undo_len(), transactions.redo_len())
}

#[test]
fn prefab_apply_variant_revert_write_and_history_conflicts() {
    let (mut editor, direct) = shared_variant();
    let base = editor.project.asset(SOURCE);
    let asset = editor.project.asset(VARIANT);
    let meta = me_asset::AssetMeta::sidecar_path(&asset);
    let before = fs::read(&asset).unwrap();
    let base_before = fs::read(&base).unwrap();
    let meta_before = fs::read(&meta).unwrap();
    editor.field(101, "sprite.color", &RED);

    click(&mut editor, "PrefabSelectBaseBtn");
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&base));
    editor.state.selected_asset = None;
    click(&mut editor, "PrefabOverridesBtn");
    let popup = editor.tree(WIDTH);
    assert!(text(&popup, "PrefabOvrItem_101_sprite.color::origin").contains("Variant → Instance"));
    click(&mut editor, "PrefabPopupSelectBaseBtn");
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&base));
    click(&mut editor, "PrefabOverridesBtn");
    click(&mut editor, "PrefabOvrRevert_101_sprite.color");
    assert_eq!(editor.sprite(101).color, GREEN);
    let reverted = history(&editor);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.sprite(101).color, RED);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(history(&editor), reverted);
    assert_eq!(editor.sprite(101).color, GREEN);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.node(101).overridden_fields.contains("sprite.color"));

    if editor.state.open_menu == OpenMenu::PrefabOverrides { editor.press(KeyCode::Escape); }
    field(&mut editor, "OpenColor_Sprite");
    let confirmation = editor.tree(WIDTH);
    narrow_actions(&confirmation, &[apply::CANCEL, apply::CONFIRM]);
    let details = text(&confirmation, "PrefabApplyDetails::line");
    for witness in ["Write target", "Base path", "2 linked instances", "Kept"] {
        assert!(details.contains(witness), "{details}");
    }
    for path in [&direct.path, &editor.state.rel_path(&base)] {
        assert!(details.replace(' ', "").contains(&path.replace(' ', "")), "{details}");
    }
    let mut external_base = base_before.clone();
    external_base.push(b'\n');
    fs::write(&base, &external_base).unwrap();
    confirm(&mut editor);
    assert_eq!(fs::read(&asset).unwrap(), before);
    assert!(text(&editor.tree(WIDTH), "PrefabApplyFeedback::").contains("Prefab or overrides changed"));
    click(&mut editor, apply::REVIEW);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    confirm(&mut editor);
    let applied = fs::read(&asset).unwrap();
    assert_ne!(applied, before);
    assert_eq!(fs::read(&meta).unwrap(), meta_before);
    assert_eq!(fs::read(&base).unwrap(), external_base);
    assert_eq!(editor.sprite(201).color, RED);
    assert!(!editor.node(101).overridden_fields.contains("sprite.color"));

    let checkpoint = history(&editor);
    fs::write(&base, &base_before).unwrap();
    assert!(editor.state.undo(&mut editor.app).is_none());
    assert!(editor.state.status_message.contains("Review Changes"));
    assert_eq!(history(&editor), checkpoint);
    assert_eq!(fs::read(&asset).unwrap(), applied);
    assert_eq!(editor.sprite(201).color, RED);
    fs::write(&base, &external_base).unwrap();
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Apply Prefab Variant Overrides"));
    assert_eq!(fs::read(&asset).unwrap(), before);
    assert_eq!(editor.sprite(201).color, GREEN);
    assert!(editor.node(101).overridden_fields.contains("sprite.color"));

    let checkpoint = history(&editor);
    let mut external_variant = before.clone();
    external_variant.push(b'\n');
    fs::write(&asset, &external_variant).unwrap();
    assert!(editor.state.redo(&mut editor.app).is_none());
    assert_eq!(history(&editor), checkpoint);
    assert_eq!(fs::read(&asset).unwrap(), external_variant);
    fs::write(&asset, &before).unwrap();
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(fs::read(&asset).unwrap(), applied);

    editor.state.select_entity(None, &editor.app);
    editor.state.selected_asset = Some(asset.clone());
    editor.state.focus_panel = FocusPanel::Project;
    let scope = PrefabApplyScope::Field("sprite.color".parse().unwrap());
    apply::open_variant_revert(&mut editor.state, &mut editor.app, direct.clone(), Some(11), scope.clone());
    let tree = editor.tree(WIDTH);
    narrow_actions(&tree, &[apply::CANCEL, apply::CONFIRM]);
    assert_eq!(editor.state.prefab_ui.keyboard.as_deref(), Some(apply::CANCEL));
    editor.press(KeyCode::Enter);
    assert!(editor.state.prefab_ui.apply.session.is_none());
    assert_eq!(fs::read(&asset).unwrap(), applied);

    apply::open_variant_revert(&mut editor.state, &mut editor.app, direct.clone(), Some(11), scope);
    assert!(text(&editor.tree(WIDTH), "PrefabApplyConfirm::title").contains("Revert Variant Field"));
    let checkpoint = history(&editor);
    apply::fail_next_refresh_after_write(&mut editor.state, "Injected refresh outage");
    confirm(&mut editor);
    let saved = fs::read(&asset).unwrap();
    assert_ne!(saved, applied);
    assert_eq!(history(&editor), checkpoint);
    assert_eq!(editor.sprite(201).color, RED);
    assert!(apply::source_pending_reason(&editor.state, &direct).is_some());
    narrow_actions(&editor.tree(WIDTH), &[apply::CANCEL, apply::RESCAN]);
    click(&mut editor, apply::CANCEL);
    assert!(apply::source_pending_reason(&editor.state, &direct).is_some());
    let saved_time = fs::metadata(&asset).unwrap().modified().unwrap();
    apply::rescan_variant_source(&mut editor.state, &mut editor.app, &direct);
    assert_eq!(fs::metadata(&asset).unwrap().modified().unwrap(), saved_time);
    assert_eq!(fs::read(&asset).unwrap(), saved);
    assert_eq!(fs::read(&meta).unwrap(), meta_before);
    assert_eq!(history(&editor), (checkpoint.0 + 1, 0));
    assert_eq!(editor.sprite(201).color, BLUE);
    assert!(apply::source_success(&editor.state, &direct).unwrap().contains("Reverted 1"));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Revert Prefab Variant Overrides"));
    assert_eq!(editor.sprite(201).color, RED);
    assert_eq!(fs::read(&asset).unwrap(), applied);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(editor.sprite(201).color, BLUE);
    assert_eq!(fs::read(&asset).unwrap(), saved);
}

#[path = "inspector_prefab_variant_replay.rs"]
mod variant_asset;
