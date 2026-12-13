use super::*;

const WIDTH: f32 = 800.0;

fn toolbar(state: &mut EditorState, app: &mut App, name: &str) {
    let tree = pane(state, app, WIDTH, state.open_menu == OpenMenu::SceneGizmoTypes);
    let point = center(find_named_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}")));
    assert_eq!(crate::controls_ctx::hover_name(&tree, point[0], point[1]), name);
    click(&tree, point, state, app);
}

#[test]
fn audit_route_scene_gizmo_categories_keep_independent_paint_and_pick_after_master_toggle() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = Vec3::ZERO;
    let view = find_named_rect(&pane(&state, &mut app, WIDTH, false), "scene_view").unwrap();
    let at = |fraction| {
        let point = [view.x + view.width * fraction, view.y + view.height * 0.66];
        LocalTransform::from_translation(crate::rect_tool::world_at(&state, point, view))
    };
    let camera = app.world.spawn((at(0.25), WorldTransform::IDENTITY, Camera3D::default())).id();
    let light = app.world.spawn((at(0.42), WorldTransform::IDENTITY, PointLight::default())).id();
    let flat = app.world.spawn((at(0.59), WorldTransform::IDENTITY, me_render::Light2D {
        kind: me_render::Light2DKind::Point, ..Default::default()
    })).id();
    let audio = app.world.spawn((at(0.76), WorldTransform::IDENTITY, me_audio::AudioSource::default())).id();
    app.tick_edit_only();
    let cases = [
        ("SceneGizmoCameras", camera, format!("scene_view::camera_marker::{}", camera.to_bits())),
        ("SceneGizmoLights3d", light, format!("scene_view::light3d_marker::{}", light.to_bits())),
        ("SceneGizmoLights2d", flat, "scene_view::light2d_icon".to_string()),
        ("SceneGizmoAudio", audio, format!("scene_view::audio_source::{}", audio.to_bits())),
    ];
    let tree = pane(&state, &mut app, WIDTH, false);
    let positions = cases.each_ref().map(|(_, _, name)| center(find_named_rect(&tree, name).unwrap()));
    for (index, (menu, _, _)) in cases.iter().enumerate() {
        toolbar(&mut state, &mut app, "SceneGizmoTypesBtn");
        toolbar(&mut state, &mut app, menu);
        for master in [true, false, true] {
            if state.show_gizmos != master {
                toolbar(&mut state, &mut app, "ToggleGizmosBtn");
            }
            assert_eq!(state.show_gizmos, master);
            for (i, (_, entity, name)) in cases.iter().enumerate() {
                state.select_entity(None, &app);
                let tree = pane(&state, &mut app, WIDTH, false);
                let visible = master && i != index;
                assert_eq!(find_named_rect(&tree, name).is_some(), visible, "{name}, {menu}, master={master}");
                click(&tree, positions[i], &mut state, &mut app);
                assert_eq!(state.selected == Some(*entity), visible, "pick {name}, {menu}, master={master}");
            }
        }
        toolbar(&mut state, &mut app, "SceneGizmoTypesBtn");
        toolbar(&mut state, &mut app, menu);
    }
    state.select_entity(None, &app);
    let old_tree = pane(&state, &mut app, WIDTH, false);
    state.locked_entities.insert(audio.to_bits());
    click(&old_tree, positions[3], &mut state, &mut app);
    assert_ne!(state.selected, Some(audio), "locking the source invalidates the previous frame's hit");
    let tree = pane(&state, &mut app, WIDTH, false);
    assert!(find_named_rect(&tree, &cases[3].2).is_none());
    state.locked_entities.remove(&audio.to_bits());
    let tree = pane(&state, &mut app, WIDTH, false);
    click(&tree, positions[3], &mut state, &mut app);
    assert_eq!(state.selected, Some(audio));
}
