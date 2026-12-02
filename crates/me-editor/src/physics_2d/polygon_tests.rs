//! Windowless checks for the polygon component entry points and Inspector.

use super::*;

#[test]
fn polygon_collider_menu_switches_and_undoes_the_full_component() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let selected = app.world.spawn(LocalTransform::default()).id();
    let inspected = app.world.spawn(LocalTransform::default()).id();
    state.select_entity(Some(selected), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(inspected);
    let add_enabled = |state: &EditorState, app: &App| {
        let MenuEntry::Submenu { children, .. } = component_menu(state, app) else { unreachable!() };
        children.iter().any(|item| matches!(item, MenuEntry::Item { id, enabled: true, .. } if id == "P2AddPolygon"))
    };
    let polygon = ColliderShape2D::Polygon { vertices: DEFAULT_POLYGON_VERTICES.to_vec() };
    state.open_menu = OpenMenu::AddComponent;
    assert!(add_enabled(&state, &app));
    assert!(handle_command("P2AddPolygon", &mut state, &mut app));
    assert_eq!(app.world.get::<Collider2D>(inspected).unwrap().shape, polygon);
    assert!(!add_enabled(&state, &app));

    state.open_menu = OpenMenu::Component;
    assert!(add_enabled(&state, &app));
    assert!(handle_command("P2AddPolygon", &mut state, &mut app));
    assert_eq!(app.world.get::<Collider2D>(selected).unwrap().shape, polygon);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<Collider2D>(selected).is_none());

    let original = Collider2D { shape: ColliderShape2D::CapsuleX { half_height: 1.3, radius: 0.7 }, offset: [0.25, -0.4],
        is_sensor: true, density: 2.25, friction: 0.6, restitution: 0.3, collision_mask: 0x8000_0001, ..Default::default() };
    app.world.entity_mut(inspected).insert(original.clone());
    let id = "P2ShapePolygon";
    assert!(picker_entries("P2Shape").unwrap().iter().any(|item| matches!(item, MenuEntry::Item { id: entry, enabled: true, .. } if entry == id)));
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    assert!(handle_command(id, &mut state, &mut app));
    assert_eq!(app.world.get::<Collider2D>(inspected), Some(&Collider2D { shape: polygon, ..original.clone() }));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history + 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<Collider2D>(inspected), Some(&original));

    let custom = ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]] };
    app.world.get_mut::<Collider2D>(inspected).unwrap().shape = custom.clone();
    assert!(handle_command(id, &mut state, &mut app));
    assert_eq!(app.world.get::<Collider2D>(inspected).unwrap().shape, custom);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
}

#[test]
fn polygon_collider_inspector_wraps_diagnostics_and_keeps_repair_clickable() {
    use crate::{controls::EditorInputController, controls_ctx::hover_name, workspace::find_rect};
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use winit::event::{ElementState, MouseButton};

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let vertices = vec![[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]];
    let entity = app.world.spawn(Collider2D { shape: ColliderShape2D::Polygon { vertices }, ..Default::default() }).id();
    state.scene_is_2d = true;
    state.select_entity(Some(entity), &app);
    let inspector = |app: &App, state: &EditorState, width: f32| {
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(620.0), ..Default::default() });
        tree.set_root(root);
        let panel = crate::inspector_panel::build_inspector(&mut tree, app, state, width, 620.0);
        tree.add_child(root, panel);
        tree.compute_layout(width, 620.0);
        tree
    };
    let status_text = |tree: &UiTree| tree.iter().filter_map(|(_, node)| {
        if !node.name.starts_with("P2PolygonStatus::") { return None; }
        let WidgetKind::Label { text, .. } = &node.kind else { unreachable!() };
        Some(text.clone())
    }).collect::<Vec<_>>().join(" ");
    let tree = inspector(&app, &state, 160.0);
    assert!(status_text(&tree).contains("! Invalid polygon · collider inactive ! Edges 0 and 2 intersect"));
    let button = find_rect(&tree, "P2EditVertices").unwrap();
    assert!(find_rect(&tree, "P2PolygonCount").unwrap().y >= button.y + button.height);
    assert!(tree.iter().filter(|(_, node)| node.name.starts_with("P2PolygonStatus::")).all(|(_, node)| node.computed_rect.x + node.computed_rect.width <= 160.0));
    let wide = inspector(&app, &state, 360.0);
    assert!(find_rect(&wide, "P2PolygonCount").unwrap().y < find_rect(&wide, "P2PolygonTools").unwrap().y + button.height);

    let center = [button.x + button.width / 2.0, button.y + button.height / 2.0];
    assert_eq!(hover_name(&tree, center[0], center[1]), "P2EditVertices");
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(center[0], center[1], Some(&tree), &mut state, &mut app);
    for action in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, action, &tree, &mut state, &mut app, None);
    }
    let editing = inspector(&app, &state, 160.0);
    assert!(editing.iter().any(|(_, node)| node.name == "P2EditVertices" && node.style.fill_color == crate::theme_ext::pk::PRESSED));
    assert!(editing.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Editing Vertices")));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);

    app.world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
    assert!(status_text(&inspector(&app, &state, 160.0)).contains("Degenerate transform · vertex drag unavailable"));
    state.is_playing = true;
    for (paused, expected) in [(false, "Locked · Play"), (true, "Locked · Paused")] {
        state.is_paused = paused;
        let locked = inspector(&app, &state, 160.0);
        assert!(status_text(&locked).contains(expected));
        assert!(find_rect(&locked, "P2EditVertices").is_none());
        assert!(find_rect(&locked, "P2EditVertices::readonly").is_some());
        assert!(find_rect(&locked, "P2Shape::readonly").is_some());
    }
}
