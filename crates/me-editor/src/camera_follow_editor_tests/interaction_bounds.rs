use super::*;

fn command(ed: &mut Editor, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, &mut ed.state, &mut ed.app, None), "{id}");
}

fn number(ed: &mut Editor, id: &str, text: &str) {
    command(ed, id);
    crate::keyboard::handle_ime_commit(&mut ed.state, text);
    ed.key(KeyCode::Enter);
}

#[test]
fn follow_numeric_fields_validate_and_clamp_through_keyboard() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let count = ed.count();
    for (id, text) in [("CamFollow2DOffsetX", "-3.5"), ("CamFollow2DOffsetY", "2.25"),
        ("CamFollow2DDeadZoneW", "4"), ("CamFollow2DDeadZoneH", "-1"),
        ("CamFollow2DDampingX", "1.5"), ("CamFollow2DDampingY", "-2"),
        ("CamFollow2DTeleportDist", "8"), ("CamFollow2DBoundsMinX", "-5"),
        ("CamFollow2DBoundsMinY", "-6"), ("CamFollow2DBoundsMaxX", "7"),
        ("CamFollow2DBoundsMaxY", "8")] {
        number(&mut ed, id, text);
    }
    let result = ed.follow(camera);
    assert_eq!(result.offset, [-3.5, 2.25]);
    assert_eq!(result.dead_zone, [4.0, 0.0]);
    assert_eq!(result.damping, [1.5, 0.0]);
    assert_eq!(result.teleport_distance, 8.0);
    assert_eq!(result.bounds_min, [-5.0, -6.0]);
    assert_eq!(result.bounds_max, [7.0, 8.0]);
    assert_eq!(ed.count(), count + 10);
    for text in ["NaN", "inf", "1e100"] {
        number(&mut ed, "CamFollow2DOffsetX", text);
        assert_eq!(ed.follow(camera), result);
        assert_eq!(ed.count(), count + 10);
        assert_eq!(ed.state.numeric_field.as_deref(), Some("CamFollow2DOffsetX"));
        ed.key(KeyCode::Escape);
    }
}

#[test]
fn follow_axis_drag_previews_clamps_and_commits_once() {
    let mut ed = Editor::new();
    let camera = ed.create();
    ed.app.world.get_mut::<CameraFollow2D>(camera).unwrap().dead_zone[0] = 1.0;
    let original = ed.follow(camera);
    let count = ed.count();
    let tree = ed.tree();
    let axis = center(rect(&tree, "CamFollow2DDeadZoneW::axis"));
    ed.drag(&tree, axis, [axis[0] - 200.0, axis[1]], ModifiersState::empty());
    assert!(crate::inspector_camera_follow_2d::input::dragging_number(&ed.state));
    assert_eq!(ed.follow(camera), original);
    ed.release(&tree);
    assert_eq!(ed.follow(camera).dead_zone[0], 0.0);
    assert_eq!(ed.count(), count + 1);
    ed.undo();
    assert_eq!(ed.follow(camera), original);
}

#[test]
fn polygon_scene_drag_selection_and_play_discard_unapplied_changes() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let other = ed.named("Other", [0.0; 3]);
    let mut original = ed.follow(camera);
    original.bounds_vertices = vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]];
    ed.app.world.entity_mut(camera).insert(original.clone());
    let count = ed.count();
    command(&mut ed, "CamFollow2DPolygonShapeConvex");
    command(&mut ed, "CamFollow2DPolygonEditScene");
    let tree = ed.tree();
    let from = ed.screen(&tree, -2.0, -2.0);
    let to = ed.screen(&tree, -3.0, -2.0);
    ed.drag(&tree, from, to, ModifiersState::empty());
    assert!(crate::inspector_camera_follow_2d::polygon::dragging(&ed.state));
    ed.release(&tree);
    assert!((ed.state.camera_follow.polygon.as_ref().unwrap().points(&ed.state)[0][0] + 3.0).abs() < 0.02);
    assert_eq!(ed.follow(camera), original);
    assert_eq!(ed.count(), count);
    ed.select(Some(other));
    assert!(ed.state.camera_follow.polygon.is_none());
    assert_eq!(ed.follow(camera), original);
    ed.select(Some(camera));
    command(&mut ed, "CamFollow2DPolygonShapeConvex");
    command(&mut ed, "CamFollow2DPolygonAdd");
    assert!(ed.state.camera_follow.polygon.is_some());
    ed.click("PlayButton");
    assert!(ed.state.is_playing);
    assert!(ed.state.camera_follow.polygon.is_none());
    assert_eq!(ed.follow(camera), original);
}

#[test]
fn follow_align_and_polygon_from_view_without_view_do_not_commit() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let original = ed.follow(camera);
    let pose = *ed.app.world.get::<LocalTransform>(camera).unwrap();
    let count = ed.count();
    command(&mut ed, "CamFollow2DAlignNowBtn");
    assert_eq!(*ed.app.world.get::<LocalTransform>(camera).unwrap(), pose);
    command(&mut ed, "CamFollow2DPolygonShapeConvex");
    let before = ed.state.camera_follow.polygon.as_ref().unwrap().points(&ed.state);
    crate::game_input::sync_game_view(&mut ed.app, &ed.state, UiRect::default());
    command(&mut ed, "CamFollow2DPolygonSetView");
    assert_eq!(ed.state.camera_follow.polygon.as_ref().unwrap().points(&ed.state), before);
    assert_eq!(ed.follow(camera), original);
    assert_eq!(ed.count(), count);
}
