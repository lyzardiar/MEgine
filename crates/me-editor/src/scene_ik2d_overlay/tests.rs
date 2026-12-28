use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, controls_ctx::find_named_rect, keyboard::EditorKeyInput};
use me_ecs::LocalTransform;
use me_scene::{SceneName, TransactionLog};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const SIZE: [f32; 2] = [800.0, 480.0];

fn entity(app: &App, label: &str) -> Entity {
    app.world.archetypes().iter().flat_map(|a| a.entities()).map(|row| row.id())
        .find(|&entity| app.world.get::<SceneName>(entity).is_some_and(|name| name.0 == label)).unwrap()
}

fn build(state: &EditorState, app: &App, view_id: u32) -> UiTree {
    let mut tree = UiTree::new();
    let view = tree.spawn(if view_id == 0 { "scene_view" } else { "game_view" }, WidgetKind::ViewportSlot { view_id, title: String::new() },
        UiStyle { width: Some(SIZE[0]), height: Some(SIZE[1]), clip_children: true, ..Default::default() });
    tree.set_root(view);
    let mesh = tree.spawn("scene_view::bone_joint_99", WidgetKind::Panel, UiStyle {
        width: Some(SIZE[0]), height: Some(SIZE[1]), overlay: true, ..Default::default()
    });
    draw(&mut tree, view, app, state, SIZE);
    tree.add_child(view, mesh);
    tree.compute_layout(SIZE[0], SIZE[1]);
    crate::rect_tool_layout::finalize_strokes(&mut tree);
    tree
}

fn center(tree: &UiTree, id: &str) -> Vec2 {
    let rect = find_named_rect(tree, id).unwrap();
    Vec2::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
}

fn fixture() -> (App, EditorState, Entity, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.auto_convert_legacy_scenes_on_load = false;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    state.project_root = root.to_owned();
    state.assets_root = root.join("assets");
    state.open_scene_document(&root.join("assets/sprite-ik-2d/scenes/K1_ThreeJointConstrained.mscene.ron"), &mut app).unwrap();
    state.scene_is_2d = true;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 4.0;
    crate::timeline_2d_actions::refresh_diagnostics(&mut state, &mut app);
    app.tick_edit_only();
    let target = entity(&app, "IkTarget");
    let host = entity(&app, "ThreeJointLimb");
    state.select_entity(Some(host), &app);
    (app, state, host, target)
}

#[test]
fn ik2d_scene_read_only_handles_never_start_a_transform() {
    let (mut app, mut state, host, target) = fixture();
    let tree = build(&state, &app, 0);
    let point = center(&tree, "scene_view::ik_target_1");
    let original = *app.world.get::<LocalTransform>(target).unwrap();
    for locked in [host, target] {
        state.locked_entities.insert(locked.to_bits());
        for at in [point, point + Vec2::X * 22.0] {
            let mut input = EditorInputController::default();
            state.last_click = None;
            input.handle_cursor_moved(at.x, at.y, Some(&tree), &mut state, &mut app);
            input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
            assert!(state.ik2d_drag.is_none());
            input.handle_cursor_moved(at.x + 35.0, at.y + 15.0, Some(&tree), &mut state, &mut app);
            input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
            assert_eq!(*app.world.get::<LocalTransform>(target).unwrap(), original);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
        }
        state.locked_entities.remove(&locked.to_bits());
    }
}

#[test]
fn ik2d_scene_invalidated_drag_preserves_external_edits_and_history() {
    use me_render::{RuntimeIkTargetBinding, SpriteIk2D};
    use me_scene::{SceneOp, TransactionBatch};
    for cause in ["lock", "hidden", "rebind", "parent", "position", "scale", "transaction"] {
        let (mut app, mut state, host, target) = fixture();
        let tree = build(&state, &app, 0);
        let point = center(&tree, "scene_view::ik_target_1");
        let mut expected = *app.world.get::<LocalTransform>(target).unwrap();
        let mut input = EditorInputController::default();
        state.scene_dirty = false;
        input.handle_cursor_moved(point.x, point.y, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        input.handle_cursor_moved(point.x + 30.0, point.y, Some(&tree), &mut state, &mut app);
        assert_ne!(app.world.get::<LocalTransform>(target).unwrap().translation, expected.translation, "{cause}");
        assert!(!state.scene_dirty);
        match cause {
            "lock" => { state.locked_entities.insert(target.to_bits()); }
            "hidden" => { state.hidden_entities.insert(host.to_bits()); }
            "rebind" => app.world.get_mut::<SpriteIk2D>(host).unwrap().solvers[0].target = RuntimeIkTargetBinding::Unassigned,
            "parent" => { app.world.entity_mut(target).insert(me_ecs::ParentEntity(host)); }
            "position" => {
                expected.translation = [3.0, 5.0, 0.0];
                app.world.get_mut::<LocalTransform>(target).unwrap().translation = expected.translation;
            }
            "scale" => {
                expected.scale[1] = 2.0;
                app.world.get_mut::<LocalTransform>(target).unwrap().scale = expected.scale;
            }
            "transaction" => {
                state.commit_tx(&mut app, TransactionBatch { label: "External move".into(), ops: vec![SceneOp::SetTransform {
                    entity_bits: target.to_bits(), translation: [4.0, 2.0, 0.0], rotation: expected.rotation, scale: expected.scale,
                }] }).unwrap();
                assert!(state.ik2d_drag.is_none());
                assert_eq!(state.undo(&mut app).as_deref(), Some("External move"));
            }
            _ => unreachable!(),
        }
        state.scene_dirty = true;
        if matches!(cause, "lock" | "position" | "rebind") {
            input.handle_cursor_moved(point.x + 55.0, point.y, Some(&tree), &mut state, &mut app);
            assert!(state.ik2d_drag.is_none(), "{cause}");
        }
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(state.ik2d_drag.is_none() && state.scene_dirty, "{cause}");
        assert_eq!(*app.world.get::<LocalTransform>(target).unwrap(), expected, "{cause}");
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0, "{cause}");
    }
}

#[test]
fn ik2d_scene_handle_priority_transaction_and_interruption() {
    let (mut app, mut state, host, target) = fixture();
    let tree = build(&state, &app, 0);
    let point = center(&tree, "scene_view::ik_target_1");
    let scale = crate::scene_skin2d_overlay::project_scale(&state, SIZE[1]);
    let drag = point + Vec2::new(0.68 * scale, -0.16 * scale);
    let mut input = EditorInputController::default();
    let original = *app.world.get::<LocalTransform>(target).unwrap();
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let at = |input: &mut EditorInputController, p: Vec2, tree: &UiTree, state: &mut EditorState, app: &mut App| {
        input.handle_cursor_moved(p.x, p.y, Some(tree), state, app);
    };
    let button = |input: &mut EditorInputController, phase, tree: &UiTree, state: &mut EditorState, app: &mut App| {
        input.handle_mouse_button(MouseButton::Left, phase, tree, state, app, None);
    };
    let begin = |stage: &str, input: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut App| {
        at(input, point, tree, state, app);
        button(input, ElementState::Pressed, tree, state, app);
        assert!(state.ik2d_drag.is_some(), "{stage}: missed target at {point:?}, selected {:?}", state.selected);
    };
    begin("initial translation", &mut input, &tree, &mut state, &mut app);
    input.modifiers = ModifiersState::SHIFT | ModifiersState::CONTROL;
    at(&mut input, drag, &tree, &mut state, &mut app);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().translation, [1.5, 1.0, 0.0]);
    assert_eq!(history(&app), 0);
    assert_eq!(state.selected, Some(host));
    button(&mut input, ElementState::Released, &tree, &mut state, &mut app);
    assert_eq!(history(&app), 1);
    assert!(state.scene_dirty);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move IK Target 2D"));

    for (key, modifiers, dirty) in [(KeyCode::Escape, ModifiersState::empty(), false), (KeyCode::KeyY, ModifiersState::CONTROL, true),
        (KeyCode::KeyZ, ModifiersState::CONTROL, false), (KeyCode::KeyS, ModifiersState::CONTROL, true)] {
        state.scene_dirty = dirty;
        begin("keyboard interruption", &mut input, &tree, &mut state, &mut app);
        input.modifiers = modifiers;
        at(&mut input, drag, &tree, &mut state, &mut app);
        input.route_key(EditorKeyInput { code: Some(key), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
        assert!(state.ik2d_drag.is_none());
        assert_eq!(*app.world.get::<LocalTransform>(target).unwrap(), original);
        assert_eq!((history(&app), state.scene_dirty, state.selected), (0, dirty, Some(host)));
        button(&mut input, ElementState::Released, &tree, &mut state, &mut app);
    }

    input.modifiers = ModifiersState::SHIFT;
    at(&mut input, point + Vec2::X * 22.0, &tree, &mut state, &mut app);
    button(&mut input, ElementState::Pressed, &tree, &mut state, &mut app);
    at(&mut input, point + offset(-33_f32.to_radians(), 22.0), &tree, &mut state, &mut app);
    let angle = app.world.get::<LocalTransform>(target).unwrap().rotation_quat() * Vec3::X;
    assert!((angle.y.atan2(angle.x).to_degrees() - 30.0).abs() < 1e-3);
    input.handle_window_focus_lost(&mut state, &mut app);
    assert_eq!(*app.world.get::<LocalTransform>(target).unwrap(), original);
    assert_eq!((history(&app), state.selected), (0, Some(host)));

    begin("switch to 3D", &mut input, &tree, &mut state, &mut app);
    at(&mut input, drag, &tree, &mut state, &mut app);
    assert!(handle_unity_command("Scene2DBtn", &mut state, &mut app, None));
    assert!(!state.scene_is_2d);
    assert!(state.ik2d_drag.is_none());
    assert_eq!(*app.world.get::<LocalTransform>(target).unwrap(), original);

    state.scene_is_2d = true;
    state.game_show_gizmos = true;
    input.modifiers = ModifiersState::ALT;
    at(&mut input, point, &tree, &mut state, &mut app);
    button(&mut input, ElementState::Pressed, &tree, &mut state, &mut app);
    assert_eq!(state.selected, Some(target));
    assert!(state.ik2d_drag.is_none());
    assert!(state.last_click.is_none());
    assert!(find_named_rect(&build(&state, &app, 0), "scene_view::ik_target_1").is_some());
    assert!(find_named_rect(&build(&state, &app, 2), "scene_view::ik_target_1").is_none());

    state.delete_selected(&mut app);
    assert_eq!(state.selected, Some(host));
    let missing = build(&state, &app, 0);
    assert!(find_named_rect(&missing, "scene_view::ik_target_1").is_none());
    assert!(missing.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "⊗ Target #4 Missing")));
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let restored = entity(&app, "IkTarget");
    assert_ne!(restored, target);
    let tree = build(&state, &app, 0);
    assert!(find_named_rect(&tree, "scene_view::ik_target_1").is_some());

    input.modifiers = ModifiersState::empty();
    begin("Play after target restoration", &mut input, &tree, &mut state, &mut app);
    at(&mut input, drag, &tree, &mut state, &mut app);
    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    assert!(state.ik2d_drag.is_none());
    assert_eq!(*app.world.get::<LocalTransform>(restored).unwrap(), original);
    state.exit_play_mode(&mut app);
    assert_eq!(*app.world.get::<LocalTransform>(entity(&app, "IkTarget")).unwrap(), original);
}
