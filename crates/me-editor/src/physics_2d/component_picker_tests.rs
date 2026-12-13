use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::hover_name;
use crate::inspector_actions::components;
use me_scene::TransactionLog;
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};

fn tree(state: &EditorState, app: &mut App) -> UiTree {
    let mut tree = UiTree::new();
    let (w, h) = (420.0, 760.0);
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    crate::menus::attach_active_popover(&mut tree, root, app, state, w, h);
    tree.compute_layout(w, h);
    tree
}

fn click(tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let rect = crate::workspace::find_rect(tree, id).unwrap();
    let mut input = EditorInputController::default();
    input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    assert_eq!(hover_name(tree, input.cursor_px[0], input.cursor_px[1]), id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, tree, state, app, None);
    }
}

fn command(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None));
}

#[test]
fn physics_remove_body_rejects_obsolete_pointer_tree_and_accepts_fresh_owner() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let a = app.world.spawn(RigidBody2D::default()).id();
    let b = app.world.spawn(RigidBody2D::default()).id();
    state.select_entity(Some(a), &app);
    command("P2BodyMenu", &mut state, &mut app);
    assert_eq!(components::current_owner(&state, &app), Some(a));
    let old = tree(&state, &mut app);
    state.select_entity(Some(b), &app);
    assert_eq!(state.open_menu, OpenMenu::None);
    click(&old, "P2RemoveBody", &mut state, &mut app);
    command("P2BodyMenu", &mut state, &mut app);
    let fresh = tree(&state, &mut app);
    click(&old, "P2RemoveBody", &mut state, &mut app);
    assert_eq!(components::current_owner(&state, &app), Some(b));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    click(&fresh, "P2RemoveBody", &mut state, &mut app);
    assert!(app.world.get::<RigidBody2D>(a).is_some());
    assert!(app.world.get::<RigidBody2D>(b).is_none());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
}

#[test]
fn physics_picker_rechecks_component_lock_type_and_pinned_owner() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let pinned = app.world.spawn((RigidBody2D::default(), Collider2D::default())).id();
    let selection = app.world.spawn(RigidBody2D::default()).id();
    state.select_entity(Some(selection), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(pinned);

    command("P2Shape", &mut state, &mut app);
    command("P2RemoveBody", &mut state, &mut app);
    assert!(app.world.get::<RigidBody2D>(pinned).is_some());
    command("P2BodyKind", &mut state, &mut app);
    state.locked_entities.insert(pinned.to_bits());
    command("P2KindFixed", &mut state, &mut app);
    assert_eq!(app.world.get::<RigidBody2D>(pinned).unwrap().kind, BodyKind::Dynamic);
    let locked = component_picker::entries(&state, &app, "P2BodyKind").unwrap();
    assert!(locked.iter().all(|row| matches!(row, MenuEntry::Item { enabled: false, .. })));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    state.locked_entities.remove(&pinned.to_bits());
    command("P2KindFixed", &mut state, &mut app);
    assert_eq!(app.world.get::<RigidBody2D>(pinned).unwrap().kind, BodyKind::Fixed);
    assert_eq!(app.world.get::<RigidBody2D>(selection).unwrap().kind, BodyKind::Dynamic);
    command("P2BodyMenu", &mut state, &mut app);
    app.world.entity_mut(pinned).remove::<RigidBody2D>();
    command("P2RemoveBody", &mut state, &mut app);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
}

#[test]
fn physics_inspector_pickers_accept_home_end_enter_and_recheck_lock() {
    use crate::keyboard::EditorKeyInput;
    use me_physics::{Collider3D, ColliderShape3D};
    use winit::keyboard::KeyCode;

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((RigidBody2D::default(), Collider3D::default())).id();
    state.select_entity(Some(owner), &app);
    let mut input = EditorInputController::default();
    let mut key = |code, state: &mut EditorState, app: &mut App| {
        for pressed in [true, false] {
            input.route_key(
                EditorKeyInput {
                    code: Some(code),
                    pressed,
                    repeat: false,
                    text: None,
                },
                state,
                app,
                None,
            );
        }
    };
    command("P2BodyKind", &mut state, &mut app);
    let _ = tree(&state, &mut app);
    key(KeyCode::Home, &mut state, &mut app);
    assert_eq!(state.menu_navigation.focus.as_deref(), Some("P2KindFixed"));
    key(KeyCode::Enter, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(app.world.get::<RigidBody2D>(owner).unwrap().kind, BodyKind::Fixed);

    command("ColShapePickBtn", &mut state, &mut app);
    let _ = tree(&state, &mut app);
    key(KeyCode::End, &mut state, &mut app);
    assert_eq!(state.menu_navigation.focus.as_deref(), Some("ColShape_Capsule"));
    state.locked_entities.insert(owner.to_bits());
    key(KeyCode::Enter, &mut state, &mut app);
    assert_eq!(app.world.get::<Collider3D>(owner).unwrap().shape, Collider3D::default().shape);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    state.locked_entities.remove(&owner.to_bits());
    command("ColShapePickBtn", &mut state, &mut app);
    let _ = tree(&state, &mut app);
    key(KeyCode::End, &mut state, &mut app);
    key(KeyCode::Enter, &mut state, &mut app);
    assert_eq!(
        app.world.get::<Collider3D>(owner).unwrap().shape,
        ColliderShape3D::CapsuleY {
            half_height: 0.5,
            radius: 0.35
        }
    );
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);
}
