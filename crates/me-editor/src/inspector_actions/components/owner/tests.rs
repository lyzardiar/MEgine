use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput};
use me_anim::AnimatorController;
use me_scene::{RectTransform, TransactionLog, UiLayoutElement};
use me_ui::UiTree;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

const SIZE: [f32; 2] = [420.0, 760.0];

fn inspector(state: &EditorState, app: &mut App) -> UiTree {
    let [width, height] = SIZE;
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    crate::menus::attach_active_popover(&mut tree, root, app, state, width, height);
    tree.compute_layout(width, height);
    tree
}

fn click(
    tree: &UiTree,
    input: &mut EditorInputController,
    app: &mut App,
    state: &mut EditorState,
    id: &str,
    button: MouseButton,
) {
    let rect = crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, input.cursor_px[0], input.cursor_px[1]), id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(button, phase, tree, state, app, None);
    }
}

fn history(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

#[test]
fn component_owner_stale_animator_reset_and_remove_cannot_cross_objects() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut input = EditorInputController::default();
    let mut controller = AnimatorController::default_locomotion();
    controller.controller_name = "Controller A".into();
    let a = app
        .world
        .spawn((LocalTransform::IDENTITY, controller.clone()))
        .id();
    controller.controller_name = "Controller B".into();
    let b = app.world.spawn((LocalTransform::IDENTITY, controller)).id();

    for action in [RESET, REMOVE] {
        state.select_entity(Some(a), &app);
        let tree = inspector(&state, &mut app);
        click(
            &tree,
            &mut input,
            &mut app,
            &mut state,
            "Fold_Animator",
            MouseButton::Right,
        );
        assert_eq!(current_owner(&state, &app), Some(a));
        let old = inspector(&state, &mut app);
        state.select_entity(Some(b), &app);
        click(
            &old,
            &mut input,
            &mut app,
            &mut state,
            action,
            MouseButton::Left,
        );
        assert_eq!(
            app.world
                .get::<AnimatorController>(b)
                .unwrap()
                .controller_name,
            "Controller B"
        );
        assert_eq!(
            app.world
                .get::<AnimatorController>(a)
                .unwrap()
                .controller_name,
            "Controller A"
        );
        assert_eq!(history(&app), 0);
    }

    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_Animator",
        MouseButton::Left,
    );
    inspector(&state, &mut app);
    state.menu_navigation.focus = Some(REMOVE.into());
    input.route_key(
        EditorKeyInput {
            code: Some(KeyCode::Enter),
            pressed: true,
            repeat: false,
            text: None,
        },
        &mut state,
        &mut app,
        None,
    );
    assert!(app.world.get::<AnimatorController>(b).is_none());
    assert_eq!(history(&app), 1);
    state.undo(&mut app).unwrap();
    assert_eq!(
        app.world
            .get::<AnimatorController>(b)
            .unwrap()
            .controller_name,
        "Controller B"
    );
}

#[test]
fn component_owner_paste_uses_pinned_inspector_and_rejects_obsolete_menu() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut input = EditorInputController::default();
    let a = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            me_render::PointLight {
                intensity: 3.0,
                ..Default::default()
            },
        ))
        .id();
    let b = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            me_render::PointLight {
                intensity: 6.0,
                ..Default::default()
            },
        ))
        .id();
    let c = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            me_render::PointLight {
                intensity: 9.0,
                ..Default::default()
            },
        ))
        .id();

    state.select_entity(Some(a), &app);
    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
        MouseButton::Left,
    );
    let menu = inspector(&state, &mut app);
    click(
        &menu,
        &mut input,
        &mut app,
        &mut state,
        COPY,
        MouseButton::Left,
    );

    state.select_entity(Some(b), &app);
    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
        MouseButton::Left,
    );
    let old = inspector(&state, &mut app);
    state.select_entity(Some(c), &app);
    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
        MouseButton::Left,
    );
    inspector(&state, &mut app);
    click(
        &old,
        &mut input,
        &mut app,
        &mut state,
        PASTE,
        MouseButton::Left,
    );
    assert_eq!(
        app.world.get::<me_render::PointLight>(c).unwrap().intensity,
        9.0
    );
    assert_eq!(history(&app), 0);

    state.select_entity(Some(b), &app);
    assert!(crate::control_actions::handle_unity_command(
        "InspLockBtn",
        &mut state,
        &mut app,
        None
    ));
    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
        MouseButton::Left,
    );
    state.select_entity(Some(c), &app);
    assert_eq!(current_owner(&state, &app), Some(b));
    let menu = inspector(&state, &mut app);
    click(
        &menu,
        &mut input,
        &mut app,
        &mut state,
        PASTE,
        MouseButton::Left,
    );
    assert_eq!(
        app.world.get::<me_render::PointLight>(b).unwrap().intensity,
        3.0
    );
    assert_eq!(
        app.world.get::<me_render::PointLight>(c).unwrap().intensity,
        9.0
    );
    assert_eq!(history(&app), 1);
}

#[test]
fn component_owner_named_layout_remove_rejects_stale_and_missing_component() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut input = EditorInputController::default();
    let element = UiLayoutElement {
        preferred_height: Some(40.0),
        ..Default::default()
    };
    let a = app
        .world
        .spawn((LocalTransform::IDENTITY, RectTransform::default(), element))
        .id();
    let b = app
        .world
        .spawn((LocalTransform::IDENTITY, RectTransform::default(), element))
        .id();
    state.select_entity(Some(a), &app);

    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        layout::ELEMENT_MENU,
        MouseButton::Left,
    );
    let old = inspector(&state, &mut app);
    state.select_entity(Some(b), &app);
    click(
        &old,
        &mut input,
        &mut app,
        &mut state,
        "LayoutElemMenu_Remove",
        MouseButton::Left,
    );
    assert!(app.world.get::<UiLayoutElement>(b).is_some());
    assert_eq!(history(&app), 0);

    let tree = inspector(&state, &mut app);
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        layout::ELEMENT_MENU,
        MouseButton::Left,
    );
    let old = inspector(&state, &mut app);
    app.world.entity_mut(b).remove::<UiLayoutElement>();
    click(
        &old,
        &mut input,
        &mut app,
        &mut state,
        "LayoutElemMenu_Reset",
        MouseButton::Left,
    );
    assert!(app.world.get::<UiLayoutElement>(b).is_none());
    assert_eq!(history(&app), 0);
}
