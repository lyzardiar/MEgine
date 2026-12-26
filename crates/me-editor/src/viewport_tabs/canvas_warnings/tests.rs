use super::*;
use crate::{controls::EditorInputController, controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_scene::{CanvasRenderMode, RectTransform, RuntimeCanvasCameraBinding};
use me_ui::UiTree;
use me_ui_bridge::{CanvasView, CanvasViewport};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const SIZE: [f32; 2] = [205.0, 180.0];

fn canvas(app: &mut App, name: &str, parent: Option<Entity>) -> Entity {
    let mut entity = app.world.spawn((
        SceneName(name.into()),
        UiCanvas { render_mode: CanvasRenderMode::ScreenSpaceCamera, camera_binding: RuntimeCanvasCameraBinding::Unassigned, ..Default::default() },
        RectTransform::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    if let Some(parent) = parent { entity.insert(ParentEntity(parent)); }
    entity.id()
}

fn layout(app: &mut App) {
    app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
        let view = CanvasView::new(2, CanvasViewport::from_target(640, 360, 1.0), None);
        runtime.layout_frame(world, view);
    });
}

fn tree(app: &mut App, state: &EditorState) -> UiTree {
    let [width, height] = SIZE;
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_game_pane(&mut tree, app, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    crate::menus::attach_active_popover(&mut tree, root, app, state, width, height);
    tree.compute_layout(width, height);
    tree
}

fn click(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, tree: &UiTree, id: &str) {
    let rect = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), id, "{rect:?}");
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

fn key(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, key: KeyCode) {
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: None }, state, app, None);
    }
}

#[test]
fn game_canvas_warnings_page_in_narrow_view_and_reveal_exact_entity() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let parent = app.world.spawn((SceneName("Panel holder".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let shared = "Canvas with a very long duplicate name and missing camera binding";
    for i in 0..12 { canvas(&mut app, &format!("Canvas {i:02}"), Some(parent)); }
    let near_twin = canvas(&mut app, shared, Some(parent));
    let last = canvas(&mut app, shared, Some(parent));
    state.selected = Some(parent);
    state.inspector_locked = true;
    state.locked_entity = Some(parent);
    state.locked_entities.insert(last.to_bits());
    state.collapsed_nodes.insert(parent.to_bits());
    state.canvas_fields_folded.insert("Fold_Canvas".into());
    layout(&mut app);
    assert_eq!(count(&app), 14);
    let mut input = EditorInputController::default();
    let ui = tree(&mut app, &state);
    click(&mut input, &mut app, &mut state, &ui, BADGE);
    assert_eq!(state.selected, Some(parent));
    assert_eq!(state.open_menu, OpenMenu::GameCanvasWarnings);
    let last_id = format!("{PICK}{}", last.to_bits());
    let near_id = format!("{PICK}{}", near_twin.to_bits());
    let mut seen = HashSet::new();
    for page in 0..5 {
        let ui = tree(&mut app, &state);
        let menu = find_named_rect(&ui, "ActivePopoverMenu").unwrap();
        assert!(menu.x >= 0.0 && menu.x + menu.width <= SIZE[0]);
        assert!(menu.y >= 0.0 && menu.y + menu.height <= SIZE[1]);
        seen.extend(ui.iter().filter(|(_, n)| n.name.starts_with(PICK)).map(|(_, n)| n.name.clone()));
        if page < 4 {
            key(&mut input, &mut app, &mut state, KeyCode::End);
            key(&mut input, &mut app, &mut state, KeyCode::Enter);
            assert_eq!(state.open_menu, OpenMenu::GameCanvasWarnings);
        } else {
            assert!(find_named_rect(&ui, &near_id).is_some());
            click(&mut input, &mut app, &mut state, &ui, &last_id);
        }
    }
    assert_eq!(seen.len(), 14);
    assert_eq!(state.selected, Some(last));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(last));
    assert!(!state.collapsed_nodes.contains(&parent.to_bits()));
    assert!(state.locked_entities.contains(&last.to_bits()));
    assert_eq!(state.inspected_entity(), Some(parent));
    assert!(state.canvas_fields_folded.contains("Fold_Canvas"));
}

#[test]
fn game_canvas_warnings_single_click_keeps_its_original_target() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let selected = app.world.spawn_empty().id();
    state.selected = Some(selected);
    let old = canvas(&mut app, "Same Name", None);
    layout(&mut app);
    let stale = tree(&mut app, &state);
    app.world.despawn(old);
    let new = canvas(&mut app, "Same Name", None);
    layout(&mut app);
    assert_ne!(old, new);

    let mut input = EditorInputController::default();
    click(&mut input, &mut app, &mut state, &stale, BADGE);
    assert_eq!(state.selected, Some(selected));
    let ui = tree(&mut app, &state);
    click(&mut input, &mut app, &mut state, &ui, BADGE);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(state.selected, Some(new));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(new));
}

#[test]
fn game_canvas_warnings_reject_deleted_rows_and_runtime_scene_changes() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let selected = app.world.spawn_empty().id();
    state.selected = Some(selected);
    app.world.insert_resource(me_script::SceneSwitchQueue::new(me_script::ActiveRuntimeScene {
        name: "Game".into(), path: "assets/Game.scene.ron".into(), build_index: Some(0), enabled_count: 1,
    }));
    let first = canvas(&mut app, "First", None);
    let survivor = canvas(&mut app, "Second", None);
    let third = canvas(&mut app, "Third", None);
    layout(&mut app);

    let mut input = EditorInputController::default();
    let ui = tree(&mut app, &state);
    click(&mut input, &mut app, &mut state, &ui, BADGE);
    let menu = tree(&mut app, &state);
    app.world.despawn(first);
    click(&mut input, &mut app, &mut state, &menu, &format!("{PICK}{}", first.to_bits()));
    assert_eq!(state.selected, Some(selected));
    assert_eq!(count(&app), 2);
    let ui = tree(&mut app, &state);
    click(&mut input, &mut app, &mut state, &ui, BADGE);
    let menu = tree(&mut app, &state);
    app.world.resource_mut::<me_script::SceneSwitchQueue>().revision += 1;
    assert!(diagnostics(&app).any(|warning| warning.canvas == third));
    click(&mut input, &mut app, &mut state, &menu, &format!("{PICK}{}", survivor.to_bits()));
    assert_eq!(state.selected, Some(selected));
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(state.status_message.contains("scene changed"));
}

#[test]
fn game_stats_and_badge_use_current_canvas_warning_count() {
    use crate::tool_state::frame_debugger_actions::Status;
    use me_scene::SceneActive;
    use me_ui::WidgetKind;

    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.game_show_stats = true;
    let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let warned = canvas(&mut app, "Missing camera", Some(parent));
    layout(&mut app);
    assert_eq!(count(&app), 1);

    for (frozen, active, expected) in [(false, true, 1), (true, false, 0), (true, true, 1)] {
        state.tools.frame_dbg.status = if frozen { Status::Frozen } else { Status::Disabled };
        // Keep the same CanvasRuntime diagnostics. The live parent state must still win on each build.
        app.world.entity_mut(parent).insert(SceneActive(active));
        let mut tree = UiTree::new();
        let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, 640.0, 520.0);
        tree.set_root(pane);
        tree.compute_layout(640.0, 520.0);
        assert_eq!(find_named_rect(&tree, BADGE).is_some(), active);
        let stats = tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == "GameStats::roots::value" => Some(text.as_str()),
            _ => None,
        }).expect("Canvas roots row");
        assert_eq!(stats, format!("O0 / C0 / W0 · {expected} hidden"));
    }
    assert!(command(BADGE, &mut state, &app));
    assert_eq!(state.selected, Some(warned));
}
