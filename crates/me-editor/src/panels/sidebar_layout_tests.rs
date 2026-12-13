use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use me_scene::{LocalizedTextBinding, SceneName, UiDragSource, UiDropZone, UiMask};
use me_ui::UiRect;
use winit::event::{ElementState, MouseButton};

fn pane(app: &mut App, state: &EditorState, w: f32, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_hierarchy_pane(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    tree
}

fn center(tree: &UiTree, id: &str, resolved: &str) -> [f32; 2] {
    let UiRect { x, y, width, height } = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let p = [x + width * 0.5, y + height * 0.5];
    assert_eq!(hover_name(tree, p[0], p[1]), resolved, "{id}");
    p
}

fn click(tree: &UiTree, id: &str, input: &mut EditorInputController, state: &mut EditorState, app: &mut App) {
    input.cursor_px = center(tree, id, id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, tree, state, app, None);
    }
}

#[test]
fn hierarchy_sidebar_short_split_drag_fold_and_partial_asset_row() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.show_sidebar_assets = true;
    state.left_split_ratio = 0.5;
    state.expanded_dirs.clear();
    let mut input = EditorInputController::default();
    let tree = pane(&mut app, &state, 200.0, 153.0);
    let start = center(&tree, "Splitter_LeftV", "Splitter_LeftV");
    input.cursor_px = start;
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_cursor_moved(start[0], start[1] + 36.0, Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let tree = pane(&mut app, &state, 200.0, 153.0);
    let end = center(&tree, "Splitter_LeftV", "Splitter_LeftV");
    assert!((end[1] - start[1] - 36.0).abs() < 1.0);
    click(&tree, "Fold_Hierarchy", &mut input, &mut state, &mut app);
    assert!(state.fold_hierarchy);

    state.assets_scroll = 999.0;
    let tree = pane(&mut app, &state, 200.0, 94.0);
    assert!(find_named_rect(&tree, "Splitter_LeftV").is_none());
    assert_eq!(state.scroll_max.get()[1], 0.0);
    center(&tree, "AssetDir_Root::lbl", "AssetDir_Root");
    click(&tree, "AssetSearchInput", &mut input, &mut state, &mut app);
    assert_eq!(state.focused_input, FocusedInput::AssetSearch);
    click(&tree, "Fold_Assets", &mut input, &mut state, &mut app);
    assert!(state.fold_assets);
    let tree = pane(&mut app, &state, 200.0, 38.0);
    center(&tree, "Fold_Assets", "Fold_Assets");
    click(&tree, "Fold_Hierarchy", &mut input, &mut state, &mut app);
    assert!(!state.fold_hierarchy);
    let tree = pane(&mut app, &state, 200.0, 94.0);
    click(&tree, "HierarchySearchInput", &mut input, &mut state, &mut app);
    assert_eq!(state.focused_input, FocusedInput::HierarchySearch);
}

#[test]
fn hierarchy_sidebar_co_mounted_drag_drop_badges_fit_154px() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.show_sidebar_assets = false;
    let parent = app.world.spawn((SceneName("DragDrop_AuthorProbe".into()),
        UiDragSource::default(), UiDropZone::default())).id();
    let child = app.world.spawn((SceneName("NestedDragDropAuthorProbe".into()),
        me_ecs::ParentEntity(parent), UiDragSource::default(), UiDropZone::default())).id();

    for entity in [parent, child] {
        let bits = entity.to_bits();
        let id = format!("EntityRow_{bits}");
        let name_id = format!("{id}::lbl");
        state.hovered = id.clone();
        for locked in [false, true] {
            if locked { state.locked_entities.insert(bits); }
            let tree = pane(&mut app, &state, 154.0, 240.0);
            let row = find_named_rect(&tree, &id).expect("entity row");
            let body = find_named_rect(&tree, "HierarchyBody").expect("hierarchy body");
            let name = find_named_rect(&tree, &name_id).expect("entity name");
            assert_eq!(row.width, 154.0);
            assert!(name.width >= 31.0, "{id}: {name:?}");
            let mut left = name.x + name.width;
            for label in ["DRAG", "DROP"] {
                let badge_id = format!("{id}::Badge::{label}");
                let badge = find_named_rect(&tree, &badge_id).unwrap_or_else(|| panic!("missing {badge_id}"));
                assert!(badge.x >= left, "{badge_id}: {badge:?}");
                assert!(badge.width >= kit::measure(label, 10.0, FontKind::Mono) + 2.0);
                for bounds in [row, body] {
                    assert!(bounds.contains(badge.x, badge.y)
                        && bounds.contains(badge.x + badge.width, badge.y + badge.height),
                        "{badge_id}: {badge:?} outside {bounds:?}");
                }
                center(&tree, &badge_id, &id);
                left = badge.x + badge.width;
            }
            assert!(find_named_rect(&tree, &format!("{id}::more")).is_none());
            let gutter = if locked { format!("HierLock_{bits}") } else { format!("HierVis_{bits}") };
            assert!(find_named_rect(&tree, &format!("{gutter}::ic")).is_some());
            center(&tree, &gutter, &gutter);
        }
    }
}

#[test]
fn hierarchy_sidebar_badge_overflow_keeps_name_gutter_and_summary_reachable() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.show_sidebar_assets = false;
    let e = app.world.spawn((SceneName("很长的层级实体名称用于检查省略显示".into()), UiDragSource::default(), UiDropZone::default(),
        UiMask::default(), LocalizedTextBinding { enabled: true, ..Default::default() }, me_render::SortingGroup::default())).id();
    let id = format!("EntityRow_{}", e.to_bits());
    let mut tree = pane(&mut app, &state, 150.0, 240.0);
    let name = format!("{id}::lbl");
    let (_, label) = tree.iter().find(|(_, n)| n.name == name).unwrap();
    assert!(label.style.ellipsis && label.computed_rect.width >= 31.0);
    center(&tree, &name, &id);
    let vis = format!("HierVis_{}", e.to_bits());
    center(&tree, &vis, &vis);
    let more = format!("{id}::more");
    let (_, count) = tree.iter().find(|(_, n)| n.name == more).unwrap();
    let omitted = count.accessible_label.as_deref().unwrap();
    assert!(omitted.contains("Sorting Group") && omitted.contains("DROP"), "{omitted}");
    assert!(find_named_rect(&tree, &format!("{id}::Badge::DROP")).is_none());
    assert!(find_named_rect(&tree, &format!("{id}::sg_badge")).is_none());
    let (_, strip) = tree.iter().find(|(_, node)| node.name == format!("{id}::statuses")).unwrap();
    assert!(!strip.children.is_empty(), "the narrow strip must display some badges alongside +N");
    for &badge in &strip.children {
        let rect = tree.get(badge).unwrap().computed_rect;
        assert!(rect.x >= strip.computed_rect.x && rect.x + rect.width <= count.computed_rect.x,
            "{rect:?} overlaps the overflow count");
    }
    assert!(count.computed_rect.x + count.computed_rect.width <= 150.1);
    let mut input = EditorInputController::default();
    input.cursor_px = center(&tree, &more, &id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, None);
    }
    assert_eq!(state.selected, Some(e));
    state.hovered = id.clone();
    let root = tree.root().unwrap();
    assert!(crate::hierarchy_reparent::attach_tooltip(&mut tree, root, &app, &state, [150.0, 240.0]));
    assert!(tree.iter().any(|(_, n)| n.name == "Hierarchy::GroupTooltip"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("Sorting Group"))));
    let wide = pane(&mut app, &state, 600.0, 240.0);
    assert!(find_named_rect(&wide, &more).is_none());
    for suffix in ["Badge::DRAG", "Badge::DROP", "sg_badge"] {
        center(&wide, &format!("{id}::{suffix}"), &id);
    }
}
