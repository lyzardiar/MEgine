use super::*;
use crate::kit::ROW_H;
use winit::event::MouseScrollDelta;

fn pane(editor: &mut Editor, rows: usize) -> UiTree {
    let width = 340.0;
    let height = 30.0 + rows as f32 * ROW_H;
    let mut tree = UiTree::new();
    let root = crate::panels::build_hierarchy_pane(&mut tree, &mut editor.app, &editor.state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn row(entity: Entity) -> String { format!("EntityRow_{}", entity.to_bits()) }

fn fold(entity: Entity) -> String { format!("Fold_Ent_{}", entity.to_bits()) }

fn assert_order(editor: &Editor, expected: &[Entity]) {
    assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), expected);
}

fn assert_row_on_screen(tree: &UiTree, entity: Entity) {
    let id = row(entity);
    let rect = find_rect(tree, &id).unwrap_or_else(|| panic!("missing {id}"));
    let body = find_rect(tree, "HierarchyBody").unwrap();
    assert!(rect.y >= body.y && rect.y + rect.height <= body.y + body.height + 0.1, "{id} clipped");
    let [x, y] = center(rect);
    assert_eq!(hover_name(tree, x, y), id);
}

#[test]
fn hierarchy_navigation_pointer_folds_and_frames_selected_descendant() {
    let mut editor = Editor::new();
    let tail = editor.node("Second root", None, 40);
    let tail_child = editor.node("Second branch child", Some(tail), 0);
    let root = editor.node("First root", None, 10);
    let late = editor.node("Late child", Some(root), 90);
    let branch = editor.node("Early child", Some(root), 0);
    let deep = editor.node("Grandchild", Some(branch), 0);
    let ordered = [root, branch, deep, late, tail, tail_child];
    let tree = editor.tree();
    assert_order(&editor, &ordered);

    editor.click(&tree, &fold(branch), MouseButton::Left);
    let tree = editor.tree();
    assert_order(&editor, &[root, branch, late, tail, tail_child]);
    assert!(!has(&tree, &row(deep)));
    editor.click(&tree, &fold(branch), MouseButton::Left);
    let tree = editor.tree();
    assert_order(&editor, &ordered);
    editor.click(&tree, &row(deep), MouseButton::Left);
    assert_eq!(editor.state.selected, Some(deep));

    editor.click(&tree, "Fold_SceneRoot", MouseButton::Left);
    let tree = editor.tree();
    assert_order(&editor, &[]);
    assert!(!has(&tree, &row(root)));
    assert_eq!(editor.state.selected, Some(deep));
    editor.click(&tree, "Fold_SceneRoot", MouseButton::Left);
    let tree = editor.tree();
    assert_order(&editor, &ordered);
    editor.click(&tree, "HierCollapseAll", MouseButton::Left);
    let tree = editor.tree();
    assert_order(&editor, &[root, tail]);
    assert_row_on_screen(&tree, root);
    assert!(!has(&tree, &row(deep)));
    assert_eq!(editor.state.selected, Some(deep));
    assert_eq!(editor.state.hier_scroll, 0.0);
    assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), None);

    editor.click(&tree, "Fold_SceneRoot", MouseButton::Left);

    editor.state.cam_target = Vec3::new(2.0, 4.0, 8.0);
    editor.key(KeyCode::KeyF, Mods::empty());
    let tree = editor.tree();
    assert_order(&editor, &[root, branch, deep, late, tail]);
    assert_row_on_screen(&tree, deep);
    assert_eq!(editor.state.selected, Some(deep));
    assert_eq!(editor.state.cam_target, Vec3::ZERO);
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn hierarchy_navigation_arrows_use_new_expansion_before_redraw() {
    let mut editor = Editor::new();
    let root = editor.node("Root", None, 0);
    let tail = editor.node("Next root", None, 3);
    let late = editor.node("Later child", Some(root), 1);
    let early = editor.node("First child", Some(root), 0);
    let grandchild = editor.node("Grandchild", Some(early), 0);
    let tree = pane(&mut editor, 8);
    editor.click(&tree, &row(root), MouseButton::Left);
    assert_order(&editor, &[root, early, grandchild, late, tail]);

    editor.key(KeyCode::ArrowLeft, Mods::empty());
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(tail));
    editor.key(KeyCode::ArrowUp, Mods::empty());
    assert_eq!(editor.state.selected, Some(root));
    pane(&mut editor, 8);
    assert_order(&editor, &[root, tail]);

    editor.key(KeyCode::ArrowRight, Mods::empty());
    editor.key(KeyCode::ArrowDown, Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[root, early]);
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(grandchild));
    editor.key(KeyCode::ArrowUp, Mods::empty());
    assert_eq!(editor.state.selected, Some(early));
    editor.key(KeyCode::ArrowUp, Mods::empty());
    editor.key(KeyCode::ArrowUp, Mods::empty());
    assert_eq!(editor.state.selected, Some(root));
    let tree = pane(&mut editor, 8);
    assert_order(&editor, &[root, early, grandchild, late, tail]);

    editor.click(&tree, "Fold_SceneRoot", MouseButton::Left);
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(root));
    let tree = pane(&mut editor, 8);
    assert_order(&editor, &[]);
    assert!(!has(&tree, &row(root)));
    assert_eq!(editor.history(), 0);
}

#[test]
fn hierarchy_navigation_scrolls_to_keyboard_selection_and_keeps_fold_clamp() {
    let mut editor = Editor::new();
    for index in 0..4 { editor.node("Leading root", None, index); }
    let branch = editor.node("Branch", None, 4);
    let children: Vec<_> = (0..12).map(|index| editor.node("Child", Some(branch), index)).collect();
    let last = *children.last().unwrap();
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, branch);
    assert!(!has(&tree, &row(last)));
    editor.click(&tree, &row(branch), MouseButton::Left);

    for &child in &children {
        editor.key(KeyCode::ArrowDown, Mods::empty());
        assert_eq!(editor.state.selected, Some(child));
    }
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(last));
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, last);
    assert!(!has(&tree, &row(branch)));

    for _ in &children { editor.key(KeyCode::ArrowUp, Mods::empty()); }
    assert_eq!(editor.state.selected, Some(branch));
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, branch);
    assert!(!has(&tree, &row(last)));

    editor.input.cursor_px = center(find_rect(&tree, "HierarchyBody").unwrap());
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), &mut editor.state, &mut editor.app);
    let tree = pane(&mut editor, 6);
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut editor.state, &mut editor.app);
    let tree = pane(&mut editor, 6);
    assert!(!has(&tree, "HierSceneRoot"));
    editor.click(&tree, &fold(branch), MouseButton::Left);
    let tree = pane(&mut editor, 6);
    assert!(has(&tree, "HierSceneRoot"));
    editor.click(&tree, &fold(branch), MouseButton::Left);
    let tree = pane(&mut editor, 6);
    assert!(has(&tree, "HierSceneRoot"), "reopening a branch restored the obsolete scroll");
    assert_row_on_screen(&tree, branch);

    for _ in &children { editor.key(KeyCode::ArrowDown, Mods::empty()); }
    assert_eq!(editor.state.selected, Some(last));
    editor.click(&tree, "HierCollapseAll", MouseButton::Left);
    assert_eq!(editor.state.hier_scroll, 0.0);
    assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), None);
    let tree = pane(&mut editor, 6);
    assert!(has(&tree, "HierSceneRoot"));
    assert!(!has(&tree, &row(last)));
    editor.key(KeyCode::KeyF, Mods::empty());
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, last);
    assert_eq!(editor.history(), 0);
}
