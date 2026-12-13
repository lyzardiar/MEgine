use super::*;
use crate::{controls::EditorInputController, controls_ctx::find_named_rect, keyboard::EditorKeyInput};
use me_ecs::LocalTransform;
use me_scene::{SceneName, TransactionLog};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const SIZE: [f32; 2] = [800.0, 480.0];

fn tree(state: &EditorState, app: &App, view_id: u32) -> UiTree {
    let mut tree = UiTree::new();
    let viewport = tree.spawn(if view_id == 0 { "scene_view" } else { "game_view" }, WidgetKind::ViewportSlot { view_id, title: String::new() },
        UiStyle { width: Some(SIZE[0]), height: Some(SIZE[1]), clip_children: true, ..Default::default() });
    tree.set_root(viewport);
    crate::state::audio::overlay::draw(&mut tree, viewport, app, state, SIZE);
    tree.compute_layout(SIZE[0], SIZE[1]);
    tree
}

fn center(tree: &UiTree, id: &str) -> [f32; 2] {
    let rect = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn setup(two_d: bool) -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = two_d;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 12.0;
    let entity = app.world.spawn((SceneName("Radius source".into()), LocalTransform::default(), WorldTransform::IDENTITY,
        AudioSource { min_distance: 1.0, max_distance: 2.0, spatial: true, ..Default::default() })).id();
    state.select_entity(Some(entity), &app);
    (state, app, entity)
}

fn range(app: &App, entity: Entity) -> [f32; 2] {
    let source = app.world.get::<AudioSource>(entity).unwrap();
    [source.min_distance, source.max_distance]
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn move_to(controller: &mut EditorInputController, point: [f32; 2], tree: &UiTree, state: &mut EditorState, app: &mut App) {
    controller.handle_cursor_moved(point[0], point[1], Some(tree), state, app);
}

fn drag_positions(tree: &UiTree, state: &EditorState, radius: f32, min: bool) -> ([f32; 2], [f32; 2]) {
    let view = View::new(state, Vec2::from_array(SIZE));
    let handle = center(tree, if min { "SceneAudioMinHandle_0" } else { "SceneAudioMaxHandle_0" });
    (handle, view.project(view.axes[0] * radius).unwrap().to_array())
}

#[test]
fn audio_scene_gizmo_drag_undo_and_redo_in_2d_and_3d() {
    for two_d in [false, true] {
        let (mut state, mut app, entity) = setup(two_d);
        let mut controller = EditorInputController::default();
        let tree = tree(&state, &app, 0);
        for ring in ["Min", "Max"] {
            for index in 0..4 {
                let rect = find_named_rect(&tree, &format!("SceneAudio{ring}Handle_{index}")).unwrap();
                assert_eq!([rect.width, rect.height], [8.0, 8.0]);
            }
        }
        let (start, end) = drag_positions(&tree, &state, 2.6, true);
        move_to(&mut controller, start, &tree, &mut state, &mut app);
        controller.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(captured(&state));
        controller.modifiers = ModifiersState::SHIFT;
        move_to(&mut controller, end, &tree, &mut state, &mut app);
        assert_eq!(range(&app, entity), [2.5, 2.51]);
        assert_eq!(history(&app), 0);
        assert!(!state.scene_dirty);
        controller.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(!captured(&state));
        assert_eq!(history(&app), 1);
        state.undo(&mut app).expect("one undo");
        assert_eq!(range(&app, entity), [1.0, 2.0]);
        state.redo(&mut app).expect("one redo");
        assert_eq!(range(&app, entity), [2.5, 2.51]);
    }
}

#[test]
fn audio_scene_gizmo_escape_focus_and_play_restore_preview() {
    for cancel in 0..4 {
        let (mut state, mut app, entity) = setup(true);
        let mut controller = EditorInputController::default();
        let tree = tree(&state, &app, 0);
        let (start, end) = drag_positions(&tree, &state, 0.5, false);
        move_to(&mut controller, start, &tree, &mut state, &mut app);
        controller.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        move_to(&mut controller, end, &tree, &mut state, &mut app);
        assert_eq!(range(&app, entity), [1.0, 1.01]);
        match cancel {
            0 => controller.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None),
            1 => controller.handle_window_focus_lost(&mut state, &mut app),
            2 => { state.enter_play_mode(&mut app); assert!(state.is_playing); }
            _ => {
                state.locked_entities.insert(entity.to_bits());
                controller.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
            }
        }
        assert!(!captured(&state));
        assert_eq!(range(&app, entity), [1.0, 2.0]);
        assert_eq!(history(&app), 0);
        assert!(!state.scene_dirty);
    }
}

#[test]
fn audio_scene_gizmo_readout_is_view_independent_and_game_has_no_nodes() {
    let (mut state, mut app, _) = setup(false);
    let listener = app.world.spawn((me_audio::AudioListener::default(), WorldTransform { matrix: Mat4::from_translation(Vec3::X).to_cols_array() })).id();
    let label = |tree: &UiTree| tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "SceneAudioLinkLine::readout" => Some(text.clone()),
        _ => None,
    }).unwrap();
    let before = label(&tree(&state, &app, 0));
    assert!(before.contains("d = 1.00u"));
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).active, Some(listener));
    state.cam_yaw += 0.4;
    state.cam_target += Vec3::X;
    assert_eq!(label(&tree(&state, &app, 0)), before);
    assert_eq!(me_scene::resolve_scene_audio_listener(&app.world).active, Some(listener));
    state.is_playing = true;
    state.cam_pitch += 0.2;
    let play_scene = tree(&state, &app, 0);
    assert_eq!(label(&play_scene), before);
    assert!(find_named_rect(&play_scene, "SceneAudioMinHandle_0").is_none());
    assert_eq!(tree(&state, &app, 2).iter().count(), 1);
    state.show_gizmos = false;
    assert_eq!(tree(&state, &app, 0).iter().count(), 1);
}
