use super::*;
use crate::{
    control_actions::handle_unity_command, controls::EditorInputController,
    controls_ctx::hover_name, keyboard::EditorKeyInput, state::OpenMenu,
};
use me_ecs::LocalTransform;
use me_project::StagingDir;
use me_render::{DirectionalLight, PointLight};
use me_scene::TransactionLog;
use std::fs;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

fn project() -> (StagingDir, EditorState) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/comporder/tests");
    fs::create_dir_all(&base).unwrap();
    let dir = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = dir.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(dir.path().to_owned(), assets);
    (dir, state)
}

fn lights(app: &mut App) -> Entity {
    app.world
        .spawn((
            LocalTransform::IDENTITY,
            DirectionalLight::default(),
            PointLight {
                intensity: 14.0,
                ..Default::default()
            },
        ))
        .id()
}

fn layout(state: &EditorState, app: &mut App) -> UiTree {
    let mut tree = UiTree::new_reusing_layout();
    let (w, h) = (460., 1200.);
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    crate::menus::attach_active_popover(&mut tree, root, app, state, w, h);
    tree.compute_layout(w, h);
    tree
}

fn click(
    tree: &UiTree,
    input: &mut EditorInputController,
    app: &mut App,
    state: &mut EditorState,
    id: &str,
) {
    let rect = crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, input.cursor_px[0], input.cursor_px[1]), id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, tree, state, app, None);
    }
}

fn key(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, code: KeyCode) {
    input.route_key(
        EditorKeyInput {
            code: Some(code),
            pressed: true,
            repeat: false,
            text: None,
        },
        state,
        app,
        None,
    );
}

fn focus(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, id: &str) {
    for _ in 0..16 {
        key(input, app, state, KeyCode::ArrowDown);
        if state.menu_navigation.focus.as_deref() == Some(id) {
            return;
        }
    }
    panic!("missing keyboard row {id}");
}

fn check_positions(tree: &UiTree, ids: &[&str]) {
    let y = |id: &str| {
        crate::workspace::find_rect(tree, id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .y
    };
    for pair in ids.windows(2) {
        assert!(y(pair[0]) < y(pair[1]), "{pair:?}");
    }
}

#[test]
fn inspector_order_moves_open_and_folded_sections_by_mouse_and_keyboard_and_reloads() {
    let mut app = crate::build_editor_app(true);
    let (dir, mut state) = project();
    let owner = lights(&mut app);
    state.select_entity(Some(owner), &app);
    state.fold_point_light = true;
    let mut input = EditorInputController::default();
    let history = app.world.resource::<TransactionLog>().undo_len();
    let initial = layout(&state, &mut app);
    check_positions(
        &initial,
        &[
            "Fold_Transform",
            "Fold_DirLight",
            "InspDirLightBody",
            "Fold_PointLight",
        ],
    );
    click(
        &initial,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
    );
    let menu = layout(&state, &mut app);
    assert!(target(&state, &app, DOWN).is_err());
    click(&menu, &mut input, &mut app, &mut state, UP);
    assert_eq!(state.open_menu, OpenMenu::None);
    let moved = layout(&state, &mut app);
    check_positions(
        &moved,
        &[
            "Fold_Transform",
            "Fold_PointLight::top",
            "Fold_PointLight",
            "Fold_DirLight::top",
            "Fold_DirLight",
            "InspDirLightBody",
        ],
    );
    assert!(state.fold_point_light);
    assert!(crate::workspace::find_rect(&moved, "InspPtLightBody").is_none());
    assert_eq!(
        State::load(dir.path()).priority,
        state.inspector_order.priority
    );
    let (_other, clean) = project();
    assert!(!clean.inspector_order.custom());

    let other = lights(&mut app);
    state.select_entity(Some(other), &app);
    state.fold_point_light = false;
    let tree = layout(&state, &mut app);
    check_positions(
        &tree,
        &[
            "Fold_PointLight",
            "InspPtLightBody",
            "Fold_DirLight",
            "InspDirLightBody",
        ],
    );
    click(
        &tree,
        &mut input,
        &mut app,
        &mut state,
        "CompMenu_PointLight",
    );
    layout(&state, &mut app);
    assert!(target(&state, &app, UP).is_err());
    focus(&mut input, &mut app, &mut state, DOWN);
    key(&mut input, &mut app, &mut state, KeyCode::Enter);
    assert!(!State::load(dir.path()).custom());
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert_eq!(app.world.get::<PointLight>(other).unwrap().intensity, 14.);
}

#[test]
fn inspector_order_rejects_old_popup_locked_object_and_disappearing_neighbor() {
    let mut app = crate::build_editor_app(true);
    let (dir, mut state) = project();
    let owner = lights(&mut app);
    state.select_entity(Some(owner), &app);
    let mut input = EditorInputController::default();
    layout(&state, &mut app);
    assert!(handle_unity_command(
        "CompMenu_PointLight",
        &mut state,
        &mut app,
        None
    ));
    let stale = layout(&state, &mut app);
    state.close_menus();
    assert!(handle_unity_command(
        "CompMenu_PointLight",
        &mut state,
        &mut app,
        None
    ));
    click(&stale, &mut input, &mut app, &mut state, UP);
    assert_eq!(state.open_menu, OpenMenu::CompContext);
    state.locked_entities.insert(owner.to_bits());
    assert!(target(&state, &app, UP).is_err());
    assert!(handle_unity_command(UP, &mut state, &mut app, None));
    state.locked_entities.clear();
    state.close_menus();
    assert!(handle_unity_command(
        "CompMenu_PointLight",
        &mut state,
        &mut app,
        None
    ));
    layout(&state, &mut app);
    focus(&mut input, &mut app, &mut state, UP);
    app.world.entity_mut(owner).remove::<DirectionalLight>();
    assert!(target(&state, &app, UP).is_err());
    layout(&state, &mut app);
    key(&mut input, &mut app, &mut state, KeyCode::Enter);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(app.world.get::<PointLight>(owner).unwrap().intensity, 14.);
    assert!(!dir.path().join(PATH).exists());
    assert!(!state.scene_dirty);
}

#[test]
fn inspector_order_follows_inspector_lock_resets_without_moving_transform_and_handles_write_failure()
 {
    let mut app = crate::build_editor_app(true);
    let (dir, mut state) = project();
    let owner = lights(&mut app);
    let other = app.world.spawn(LocalTransform::IDENTITY).id();
    state.select_entity(Some(owner), &app);
    assert!(handle_unity_command(
        "InspLockBtn",
        &mut state,
        &mut app,
        None
    ));
    layout(&state, &mut app);
    assert!(handle_unity_command(
        "CompMenu_DirLight",
        &mut state,
        &mut app,
        None
    ));
    state.select_entity(Some(other), &app);
    layout(&state, &mut app);
    assert_eq!(current_owner(&state, &app), Some(owner));
    assert!(handle_unity_command(DOWN, &mut state, &mut app, None));
    assert!(State::load(dir.path()).custom());

    layout(&state, &mut app);
    assert!(handle_unity_command(
        "CompMenu_Transform",
        &mut state,
        &mut app,
        None
    ));
    assert!(target(&state, &app, UP).is_err());
    assert!(target(&state, &app, DOWN).is_err());
    assert!(handle_unity_command(RESET, &mut state, &mut app, None));
    assert!(!State::load(dir.path()).custom());
    assert!(!state.inspector_order.custom());
    let (invalid, mut state) = project();
    fs::create_dir_all(invalid.path().join(PATH)).unwrap();
    state.select_entity(Some(owner), &app);
    layout(&state, &mut app);
    assert!(handle_unity_command(
        "CompMenu_PointLight",
        &mut state,
        &mut app,
        None
    ));
    assert!(handle_unity_command(UP, &mut state, &mut app, None));
    assert!(!state.inspector_order.custom());
    assert!(state.status_message.contains("Could not save"));
    assert!(invalid.path().join(PATH).is_dir());
    assert!(decode(&ron::ser::to_string(&vec!["Fold_Mesh"; SECTIONS.len()]).unwrap()).is_none());
}

#[test]
fn inspector_order_keeps_custom_barriers_and_audio_keyboard_order() {
    let (_dir, mut state) = project();
    let mut app = crate::build_editor_app(true);
    let entity = lights(&mut app);
    let mut tree = UiTree::new();
    let panel = |tree: &mut UiTree, name: &str| {
        tree.spawn(name, me_ui::WidgetKind::Panel, Default::default())
    };
    let content = panel(&mut tree, "InspectorContent");
    for name in [
        "Fold_DirLight::top",
        "Fold_DirLight",
        "Fold_Canvas::top",
        "Fold_Canvas",
        "Fold_PointLight::top",
        "Fold_PointLight",
        "ScriptComponents",
        "Fold_Audio::top",
        "Fold_Audio",
        "Fold_AudioLst::top",
        "Fold_AudioLst",
        "Fold_AudioMixer::top",
        "Fold_AudioMixer",
    ] {
        let id = panel(&mut tree, name);
        tree.add_child(content, id);
    }
    let mut order = defaults();
    order.reverse();
    state.inspector_order.priority = order;
    *state.audio.focus_order.borrow_mut() = [
        "Fold_Audio",
        "source",
        "Fold_AudioLst",
        "listener",
        "Fold_AudioMixer",
    ]
    .map(String::from)
    .to_vec();
    state
        .inspector_order
        .publish(&mut tree, content, entity, &state);
    let names: Vec<_> = tree
        .get(content)
        .unwrap()
        .children
        .iter()
        .map(|&id| tree.get(id).unwrap().name.as_str())
        .filter(|n| !n.ends_with("::top"))
        .collect();
    assert_eq!(
        names,
        [
            "Fold_DirLight",
            "Fold_Canvas",
            "Fold_PointLight",
            "ScriptComponents",
            "Fold_AudioLst",
            "Fold_Audio",
            "Fold_AudioMixer"
        ]
    );
    assert_eq!(
        state.audio.focus_order.borrow().as_slice(),
        [
            "Fold_AudioLst",
            "listener",
            "Fold_Audio",
            "source",
            "Fold_AudioMixer"
        ]
    );
}
