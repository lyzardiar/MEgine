use super::{WidgetKind, actions, build, input};
use crate::state::EditorState;
use crate::workspace::find_rect;
use me_scene::{SceneActive, SceneName, TransactionLog, UiVirtualList, resolve_virtual_list};
use me_ui::{FlexDir, UiRect, UiStyle, UiTree};
use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport};

#[test]
fn virtual_list_preset_drag_and_undo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let before = app.world.resource::<TransactionLog>().undo_len();
    assert!(crate::control_actions::handle_unity_command(actions::CREATE, &mut state, &mut app, None));
    let owner = state.selected.unwrap();
    let topology = resolve_virtual_list(&app.world, owner).unwrap();
    assert_eq!(topology.scroll_rect, owner);
    assert_eq!(app.world.get::<SceneName>(topology.content).unwrap().0, "Content");
    assert!(!app.world.get::<SceneActive>(topology.row_template).unwrap().0);
    let initial = app.world.get::<UiVirtualList>(owner).unwrap();
    assert_eq!((initial.item_count, initial.row_height), (20, 48.0));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
    let viewport = CanvasViewport { window_slot: UiRect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 }, target_size: [800, 600], dpi_scale: 1.0 };
    app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
        runtime.layout_frame(world, CanvasView::new(2, viewport, None));
        let preview = runtime.virtual_list_state(owner).unwrap();
        assert_eq!(preview.content_height, 1036.0);
        assert_eq!(preview.visible_keys[0].0, "row_0000");
    });

    let field = actions::FIELDS[0].0;
    for save in [false, true] {
        let drag = input::Drag::begin(field, 0.0, &state, &app).unwrap();
        for x in [12.0, 24.0, 36.0] { drag.update(x, &state, &mut app); }
        assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().row_height, 60.0);
        drag.finish(36.0, &mut state, &mut app, save);
        assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().row_height, if save { 60.0 } else { 48.0 });
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + if save { 2 } else { 1 });
    }
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert!(app.world.get_entity(owner).is_err());
    assert!(app.world.get_entity(topology.row_template).is_err());
}

#[test]
fn virtual_list_text_picker_rejects_duplicate_names_and_accepts_unique_children() {
    use crate::menu_engine::MenuEntry;
    use me_ecs::ParentEntity;
    use me_scene::{RectTransform, UiText, VirtualListRowBinding};

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    actions::create(&mut state, &mut app);
    let owner = state.selected.unwrap();
    let root = resolve_virtual_list(&app.world, owner).unwrap().row_template;
    let before = app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row.clone();
    let history = app.world.resource::<TransactionLog>().undo_len();

    let mut add_text = |name: &str| {
        let entity = app.world.spawn((ParentEntity(root), SceneName(name.into()), RectTransform::default(), UiText::default())).id();
        format!("VListChild_{}", entity.to_bits())
    };
    let first = add_text("Repeated");
    let second = add_text("Repeated");
    let unique = add_text("Unique");
    assert!(actions::handle(actions::BIND_CHILD, &mut state, &mut app, owner));
    let entries = actions::picker_entries(&state, &app, actions::BIND_CHILD).unwrap();
    for id in [&first, &second] {
        assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id: key, enabled: false, shortcut, .. }
            if key == id && shortcut.contains("Duplicate name"))));
        assert!(actions::handle(id, &mut state, &mut app, owner));
        assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row, before);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    }
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: true, .. } if id == &unique)));
    assert!(actions::handle(&unique, &mut state, &mut app, owner));
    assert!(matches!(&app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row,
        VirtualListRowBinding::FormatChildText { child_name, .. } if child_name == "Unique"));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row, before);
}

#[test]
fn virtual_list_template_token_uses_unicode_caret() {
    use crate::state::FocusedInput;
    use winit::keyboard::KeyCode;
    let mut state = EditorState::default();
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(actions::FIELDS[10].0.into());
    state.numeric_draft = "行末".into();
    state.virtual_list_template_caret = state.numeric_draft.len();
    assert!(input::template_key(&mut state, KeyCode::ArrowLeft));
    assert!(input::insert_template_text(&mut state, "{key}"));
    assert_eq!(state.numeric_draft, "行{key}末");
    assert!(input::template_key(&mut state, KeyCode::Delete));
    assert_eq!(state.numeric_draft, "行{key}");
}

#[test]
fn virtual_list_inspector_200px() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    actions::create(&mut state, &mut app);
    let owner = state.selected.unwrap();
    for unbind in [false, true] {
        if unbind { assert!(actions::handle("Btn_VListClearTemplate", &mut state, &mut app, owner)); }
        let mut tree = UiTree::new();
        let root = tree.spawn("Window", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        let inspector = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(200.0), direction: FlexDir::Column,
            absolute_pos: Some([680.0, 0.0]), ..Default::default() });
        tree.add_child(root, inspector);
        build(&mut tree, &app, &state, inspector, owner);
        tree.set_root(root);
        tree.compute_layout(880.0, 640.0);
        for (_, node) in tree.iter().filter(|(_, node)| node.name != "Window") {
            let rect = node.computed_rect;
            assert!(rect.x >= 679.99 && rect.x + rect.width <= 880.01, "{} overflows: {rect:?}", node.name);
            if node.name.contains("::") && (0.0 < rect.width && rect.width <= 4.0 || 0.0 < rect.height && rect.height <= 4.0) {
                assert_eq!(node.style.corner_radius, 0.0, "{}", node.name);
            }
        }
        for names in [[actions::SCROLL, "Btn_VListPingScroll", "Btn_VListClearScroll"].as_slice(),
            [actions::TEMPLATE, "Btn_VListPingTemplate", "Btn_VListClearTemplate"].as_slice(),
            ["Input_VListPadLeft", "Input_VListPadRight"].as_slice(), ["Input_VListPadTop", "Input_VListPadBottom"].as_slice(),
            ["Btn_VListCount0", "Btn_VListCount3", "Btn_VListCount20", "Btn_VListCount10k"].as_slice()] {
            let bounds = names.iter().map(|name| find_rect(&tree, name).unwrap()).collect::<Vec<_>>();
            for pair in bounds.windows(2) { assert!(pair[0].x + pair[0].width <= pair[1].x); }
        }
        assert_eq!(find_rect(&tree, "VListDiagSlot").is_some(), unbind);
        assert!((find_rect(&tree, actions::SCROLL).unwrap().width - 132.0).abs() < 0.01);
    }
}
