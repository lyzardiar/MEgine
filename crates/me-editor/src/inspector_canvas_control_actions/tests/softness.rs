use super::*;
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, SplitAxis};

const X: &str = SOFTNESS[0];
const Y: &str = SOFTNESS[1];
const NO_MODIFIERS: ModifiersState = ModifiersState::empty();

fn fixture() -> (Editor, Entity) {
    let mut editor = Editor::new();
    let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    let available = 880.0 - crate::dock_host::DOCK_SPLIT_PX;
    editor.state.show_activity_bar = false;
    editor.state.game_maximize_on_play = false;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - 199.75) / available, first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") };
    editor.command("Menu_CreateUiScrollView");
    let owner = editor.state.selected.unwrap();
    let mask = Slot::ScrollViewport.resolve(&editor.app.world, owner).unwrap();
    editor.select(mask);
    let tree = narrow_tree(&mut editor);
    let body = rect(&tree, "InspectorBody");
    let y = rect(&tree, Y);
    editor.state.insp_scroll += (y.y + y.height - body.y - body.height + 26.0).max(0.0);
    (editor, mask)
}

fn narrow_tree(editor: &mut Editor) -> UiTree {
    build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 880.0, 640.0)
}
fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn values(editor: &Editor, owner: Entity) -> [u32; 2] { editor.app.world.get::<RectMask2D>(owner).unwrap().softness }
fn history(editor: &Editor) -> [usize; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}
fn move_to(editor: &mut Editor, tree: &UiTree, [x, y]: [f32; 2]) {
    editor.ctrl.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
}
fn left(editor: &mut Editor, tree: &UiTree, action: ElementState) {
    editor.ctrl.handle_mouse_button(MouseButton::Left, action, tree, &mut editor.state, &mut editor.app, None);
}
fn press(editor: &mut Editor, tree: &UiTree, point: [f32; 2]) {
    move_to(editor, tree, point);
    left(editor, tree, ElementState::Pressed);
}
fn click_at(editor: &mut Editor, tree: &UiTree, point: [f32; 2]) {
    press(editor, tree, point);
    left(editor, tree, ElementState::Released);
}
fn enter(editor: &mut Editor, text: &str) {
    editor.ctrl.handle_ime_commit(text, &mut editor.state);
    editor.key(KeyCode::Enter, NO_MODIFIERS);
}

#[test]
fn mask_softness_authoring_layout_and_transactions() {
    let (mut editor, owner) = fixture();
    let tree = narrow_tree(&mut editor);
    let body = rect(&tree, "InspectorBody");
    let [x, y] = SOFTNESS.map(|field| rect(&tree, field));
    assert_eq!([body.width, x.width, y.width, x.height, y.height, y.y - x.y - x.height], [200.0, 184.0, 184.0, 24.0, 24.0, 4.0]);
    assert_eq!(x.x, body.x + 8.0);
    assert_eq!(x.x, y.x);
    for (id, field) in [(X, x), (Y, y)] {
        for [px, py] in [center(field), center(rect(&tree, &format!("{id}::Axis"))), [field.x + field.width - 2.0, field.y + 2.0]] {
            assert_eq!(hover_name(&tree, px, py), id);
        }
    }
    for [px, py] in [[x.x + 10.0, y.y - 2.0], [x.x - 1.0, center(x)[1]], center(rect(&tree, "Lbl_MaskSoftness")), center(rect(&tree, "Lbl_MaskSoftnessUnit"))] {
        assert!(!SOFTNESS.contains(&hover_name(&tree, px, py).as_str()));
    }

    let base = history(&editor);
    click_at(&mut editor, &tree, center(rect(&tree, &format!("{X}::Axis"))));
    assert_eq!(softness_draft(&editor.state), Some(X));
    editor.ctrl.handle_ime_commit("42", &mut editor.state);
    let focused = narrow_tree(&mut editor);
    assert!(find_rect(&focused, &format!("{X}::Draft")).is_some() && find_rect(&focused, &format!("{Y}::Draft")).is_none());
    editor.key(KeyCode::Tab, NO_MODIFIERS);
    assert_eq!(softness_draft(&editor.state), Some(Y));
    assert_eq!((values(&editor, owner), history(&editor)), ([0, 0], base));

    editor.state.insp_scroll += x.y - body.y + 12.0;
    let clipped = narrow_tree(&mut editor);
    let edge = rect(&clipped, "InspectorBody").y;
    assert_ne!(hover_name(&clipped, center(x)[0], edge - 2.0), X);
    assert_eq!(hover_name(&clipped, center(x)[0], edge + 2.0), X);
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(softness_draft(&editor.state), Some(X));
    let visible = narrow_tree(&mut editor);
    assert!(rect(&visible, X).y >= rect(&visible, "InspectorBody").y);
    enter(&mut editor, "9");
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 0], [base[0] + 1, 0]));

    let tree = narrow_tree(&mut editor);
    let [x, y] = SOFTNESS.map(|id| center(rect(&tree, id)));
    click_at(&mut editor, &tree, y);
    editor.ctrl.handle_ime_commit("99999999999999999999999", &mut editor.state);
    editor.key(KeyCode::NumpadEnter, NO_MODIFIERS);
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 1024], [base[0] + 2, 0]));

    click_at(&mut editor, &tree, x);
    enter(&mut editor, "9");
    click_at(&mut editor, &tree, x);
    enter(&mut editor, "9.5");
    click_at(&mut editor, &tree, x);
    editor.ctrl.handle_ime_commit("8", &mut editor.state);
    editor.key(KeyCode::Escape, NO_MODIFIERS);
    click_at(&mut editor, &tree, x);
    editor.ctrl.handle_ime_commit("7", &mut editor.state);
    click_at(&mut editor, &tree, [x[0], y[1] - 14.0]);
    click_at(&mut editor, &tree, x);
    editor.ctrl.handle_ime_commit("6", &mut editor.state);
    editor.ctrl.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    assert_eq!(softness_draft(&editor.state), None);
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 1024], [base[0] + 2, 0]));

    press(&mut editor, &tree, x);
    move_to(&mut editor, &tree, [x[0] + 2.0, x[1]]);
    assert_eq!(values(&editor, owner), [9, 1024]);
    move_to(&mut editor, &tree, [x[0] - 27.0, x[1]]);
    assert_eq!((values(&editor, owner), history(&editor)), ([0, 1024], [base[0] + 2, 0]));
    editor.key(KeyCode::Escape, NO_MODIFIERS);
    left(&mut editor, &tree, ElementState::Released);
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 1024], [base[0] + 2, 0]));

    press(&mut editor, &tree, x);
    move_to(&mut editor, &tree, [x[0] - 30.0, x[1]]);
    editor.ctrl.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    left(&mut editor, &tree, ElementState::Released);
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 1024], [base[0] + 2, 0]));

    press(&mut editor, &tree, x);
    move_to(&mut editor, &tree, [x[0] - 33.0, x[1]]);
    move_to(&mut editor, &tree, x);
    left(&mut editor, &tree, ElementState::Released);
    assert_eq!(softness_draft(&editor.state), None);
    assert_eq!((values(&editor, owner), history(&editor)), ([9, 1024], [base[0] + 2, 0]));

    press(&mut editor, &tree, x);
    move_to(&mut editor, &tree, [x[0] - 15.0, x[1]]);
    move_to(&mut editor, &tree, [x[0] - 33.0, x[1] - 100.0]);
    left(&mut editor, &tree, ElementState::Released);
    assert_eq!((values(&editor, owner), history(&editor)), ([0, 1024], [base[0] + 3, 0]));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(values(&editor, owner), [9, 1024]);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(values(&editor, owner), [0, 1024]);
}

#[test]
fn play_padding_allows_single_mask_adjustment_and_restores_author_values() {
    let (mut editor, owner) = fixture();
    editor.app.world.get_mut::<RectMask2D>(owner).unwrap().padding = [1.0, 2.0, 3.0, 4.0];
    let padding = |editor: &Editor, e| editor.app.world.get::<RectMask2D>(e).unwrap().padding;
    let original = padding(&editor, owner);
    let base = history(&editor);
    editor.state.enter_play_mode_dispatching(&mut editor.app, |_, _, _| Ok(()));
    let tree = narrow_tree(&mut editor);
    let top = center(rect(&tree, PADDING[3]));
    click_at(&mut editor, &tree, top);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(PADDING[3]));
    enter(&mut editor, "12.5");
    assert_eq!(padding(&editor, owner)[3], 12.5);
    press(&mut editor, &tree, top);
    move_to(&mut editor, &tree, [top[0] + 6.0, top[1]]);
    assert_eq!(padding(&editor, owner)[3], 14.5);
    editor.key(KeyCode::Escape, NO_MODIFIERS);
    left(&mut editor, &tree, ElementState::Released);
    assert_eq!(padding(&editor, owner)[3], 12.5);
    editor.state.locked_entities.insert(owner.to_bits());
    editor.command("Btn_MaskPadReset");
    assert_eq!(padding(&editor, owner)[3], 12.5);
    editor.state.locked_entities.remove(&owner.to_bits());
    editor.command("Btn_MaskPadReset");
    assert_eq!(padding(&editor, owner), [0.0; 4]);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(padding(&editor, editor.state.inspected_entity().unwrap()), original);
    assert_eq!(history(&editor), base);
}

#[test]
fn mask_softness_authoring_play_restores_snapshot_and_history() {
    let (mut editor, owner) = fixture();
    editor.app.world.get_mut::<RectMask2D>(owner).unwrap().softness = [2048, 0];
    let tree = narrow_tree(&mut editor);
    let [x, y] = SOFTNESS.map(|id| center(rect(&tree, id)));
    let base = history(&editor);
    click_at(&mut editor, &tree, x);
    editor.key(KeyCode::Enter, NO_MODIFIERS);
    assert_eq!((values(&editor, owner), history(&editor)), ([2048, 0], base));
    click_at(&mut editor, &tree, x);
    enter(&mut editor, "2048");
    assert_eq!((values(&editor, owner), history(&editor)), ([1024, 0], [base[0] + 1, 0]));
    assert!(editor.state.undo(&mut editor.app).is_some());
    click_at(&mut editor, &tree, x);
    enter(&mut editor, "-12");
    click_at(&mut editor, &tree, y);
    enter(&mut editor, "9");
    assert_eq!(values(&editor, owner), [0, 9]);
    assert!(editor.state.undo(&mut editor.app).is_some());
    let before_play = history(&editor);
    press(&mut editor, &tree, y);
    move_to(&mut editor, &tree, [y[0] + 18.0, y[1]]);
    assert_eq!(values(&editor, owner), [0, 6]);
    editor.state.enter_play_mode_dispatching(&mut editor.app, |_, _, _| Ok(()));
    assert!(editor.state.is_playing);
    assert_eq!(values(&editor, owner), [0, 0]);
    left(&mut editor, &tree, ElementState::Released);
    editor.app.world.get_mut::<RectMask2D>(owner).unwrap().softness = [1024, 12];
    let playing = narrow_tree(&mut editor);
    assert!(find_rect(&playing, "Lbl_MaskSoftnessReadOnly").is_some());
    for id in SOFTNESS {
        let label_id = format!("{id}::Value");
        let (_, label) = playing.iter().find(|(_, node)| node.name == label_id).unwrap();
        let text = if id == X { "1024" } else { "12" };
        assert!(matches!(&label.kind, WidgetKind::Label { text: value, .. } if value == text));
        assert!(label.computed_rect.width > 30.0);
        assert!(!editor.state.canvas_tab_order.borrow().1.iter().any(|(name, _)| name == id));
        click_at(&mut editor, &playing, center(rect(&playing, id)));
        assert_eq!(softness_draft(&editor.state), None);
    }
    assert!(edit_field(&mut editor.state, &mut editor.app, owner, X, "8"));
    assert_eq!((values(&editor, owner), history(&editor)), ([1024, 12], [0, 0]));
    editor.state.exit_play_mode(&mut editor.app);
    let restored = editor.state.inspected_entity().unwrap();
    assert_eq!((values(&editor, restored), history(&editor)), ([0, 0], before_play));
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(values(&editor, restored), [0, 9]);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(values(&editor, restored), [2048, 0]);
}
