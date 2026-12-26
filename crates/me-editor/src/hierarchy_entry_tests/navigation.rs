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
    use me_ecs::SiblingOrdinal;

    let mut editor = Editor::new();
    let last = editor.node("Last root", None, 3);
    let tail = editor.node("Next root", None, 3);
    let root = editor.node("Root", None, 0);
    let late = editor.node("Later child", Some(root), 0);
    let early = editor.node("First child", Some(root), 0);
    let peer = editor.node("Equal-order child", Some(root), 0);
    let grandchild = editor.node("Grandchild", Some(early), 0);
    for (entity, ordinal) in [(last, 2), (tail, 1), (late, 1), (early, 0), (peer, 1)] {
        editor.app.world.entity_mut(entity).insert(SiblingOrdinal(ordinal));
    }
    let expanded = [root, early, grandchild, late, peer, tail, last];
    let tree = pane(&mut editor, 8);
    editor.click(&tree, &row(root), MouseButton::Left);
    assert_order(&editor, &expanded);

    editor.key(KeyCode::ArrowLeft, Mods::empty());
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(tail));
    editor.key(KeyCode::ArrowUp, Mods::empty());
    assert_eq!(editor.state.selected, Some(root));
    pane(&mut editor, 8);
    assert_order(&editor, &[root, tail, last]);

    editor.key(KeyCode::ArrowRight, Mods::empty());
    editor.key(KeyCode::ArrowDown, Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[root, early]);
    editor.key(KeyCode::ArrowDown, Mods::empty());
    assert_eq!(editor.state.selected, Some(grandchild));
    for (key, expected) in [
        (KeyCode::ArrowDown, late), (KeyCode::ArrowDown, peer), (KeyCode::ArrowUp, late),
        (KeyCode::ArrowUp, grandchild), (KeyCode::ArrowUp, early), (KeyCode::ArrowUp, root), (KeyCode::ArrowUp, root),
    ] {
        editor.key(key, Mods::empty());
        assert_eq!(editor.state.selected, Some(expected));
    }
    let tree = pane(&mut editor, 8);
    assert_order(&editor, &expanded);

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

fn scrollbar_press(editor: &mut Editor, tree: &UiTree) -> [f32; 2] {
    let thumb = find_rect(tree, crate::panels::hierarchy_scroll::THUMB).unwrap();
    let point = [thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.25];
    assert_eq!(hover_name(tree, point[0], point[1]), crate::panels::hierarchy_scroll::THUMB);
    editor.input.cursor_px = point;
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, &mut editor.state, &mut editor.app, None);
    assert!(matches!(editor.input.active_drag, Some(crate::controls::ActiveDrag::HierarchyScroll(_))));
    point
}

#[test]
fn hierarchy_scrollbar_pages_wheels_and_drags_to_both_ends_without_selecting() {
    use crate::panels::hierarchy_scroll::{THUMB, TRACK};
    let mut editor = Editor::new();
    let entities: Vec<_> = (0..160).map(|index| editor.node(&format!("Entry {index}"), None, index)).collect();
    editor.select(Some(entities[0]));
    let tree = pane(&mut editor, 6);
    let track = find_rect(&tree, TRACK).unwrap();
    let thumb = find_rect(&tree, THUMB).unwrap();
    let body = find_rect(&tree, "HierarchyBody").unwrap();
    assert_eq!(track.height, 6.0 * ROW_H);
    assert!(body.x + body.width <= track.x + 0.1);
    assert!(thumb.height >= 24.0 && thumb.y == track.y);
    assert_order(&editor, &entities);
    assert!(tree.iter().filter(|(_, n)| n.name.starts_with("EntityRow_") && !n.name.contains("::")).count() <= 7);

    let x = center(track)[0];
    editor.mouse(&tree, [x, track.y + track.height - 2.0], MouseButton::Left);
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, entities[5]);
    assert_eq!(editor.state.hier_scroll, 6.0 * ROW_H);
    assert!(find_rect(&tree, THUMB).unwrap().y > track.y);
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.hier_scroll, 3.0 * ROW_H);
    let tree = pane(&mut editor, 6);
    scrollbar_press(&mut editor, &tree);
    let end = track.y + track.height + 50.0;
    editor.input.handle_cursor_moved(x + 500.0, end, Some(&tree), &mut editor.state, &mut editor.app);
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert!(editor.input.active_drag.is_none());
    assert_eq!(editor.state.hier_scroll, editor.state.scroll_max.get()[0]);
    let tree = pane(&mut editor, 6);
    assert_row_on_screen(&tree, *entities.last().unwrap());
    let bottom = find_rect(&tree, THUMB).unwrap();
    assert!((bottom.y + bottom.height - track.y - track.height).abs() < 0.1);
    editor.mouse(&tree, [x, track.y + 3.0], MouseButton::Left);
    assert_eq!(editor.state.hier_scroll, editor.state.scroll_max.get()[0] - 6.0 * ROW_H);
    let tree = pane(&mut editor, 6);
    scrollbar_press(&mut editor, &tree);
    editor.input.cursor_px = [x, track.y - 50.0];
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.state.hier_scroll, 0.0);
    assert!(has(&pane(&mut editor, 6), "HierSceneRoot"));
    assert_eq!(editor.selected(), entities[0]);
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn hierarchy_scrollbar_follows_reveal_resize_filter_and_cancels_capture() {
    use crate::panels::hierarchy_scroll::{THUMB, TRACK};
    let mut editor = Editor::new();
    let entities: Vec<_> = (0..35).map(|index| editor.node(&format!("Item {index:02}"), None, index)).collect();
    editor.state.script_ui.reveal_hierarchy.set(Some(entities[34]));
    let tree = pane(&mut editor, 5);
    assert_row_on_screen(&tree, entities[34]);
    let track = find_rect(&tree, TRACK).unwrap();
    let thumb = find_rect(&tree, THUMB).unwrap();
    assert_eq!(thumb.y + thumb.height, track.y + track.height);
    let initial = editor.state.scroll_max.get()[0];
    let [x, _] = scrollbar_press(&mut editor, &tree);
    editor.input.handle_cursor_moved(x, track.y - 10.0, Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.hier_scroll, 0.0);
    editor.key(KeyCode::Escape, Mods::empty());
    assert_eq!(editor.state.hier_scroll, initial);
    assert!(editor.input.active_drag.is_none());

    let tree = pane(&mut editor, 15);
    assert_row_on_screen(&tree, entities[34]);
    assert!(find_rect(&tree, THUMB).unwrap().height > thumb.height);
    scrollbar_press(&mut editor, &tree);
    editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    assert!(editor.input.active_drag.is_none());
    scrollbar_press(&mut editor, &tree);
    editor.state.hierarchy_search = "Item 34".into();
    let filtered = pane(&mut editor, 5);
    assert!(!has(&filtered, TRACK));
    assert!(!has(&filtered, THUMB));
    assert_eq!(editor.state.scroll_max.get()[0], 0.0);
    assert_row_on_screen(&filtered, entities[34]);
    editor.input.handle_cursor_moved(x, 150.0, Some(&filtered), &mut editor.state, &mut editor.app);
    assert!(editor.input.active_drag.is_none());
    editor.state.hierarchy_search.clear();
    let exact = pane(&mut editor, 36);
    assert!(!has(&exact, TRACK));
    assert!(has(&exact, "HierSceneRoot"));
    assert_row_on_screen(&exact, entities[34]);
    assert!(has(&pane(&mut editor, 35), TRACK));
}
