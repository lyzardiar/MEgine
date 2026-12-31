use super::*;
use crate::{controls::{ActiveDrag, EditorInputController}, keyboard::EditorKeyInput};
use me_base::Quat;
use me_scene::{SceneName, TransactionLog};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const VIEW: UiRect = UiRect { x: 30.0, y: 40.0, width: 800.0, height: 640.0 };

fn object(app: &mut App, transform: LocalTransform) -> Entity {
    app.world.spawn((transform, WorldTransform::IDENTITY, SceneName("Move target".into()))).id()
}

fn position(app: &App, entity: Entity) -> Vec3 {
    app.world.get::<LocalTransform>(entity).unwrap().translation_vec()
}

fn select(state: &mut EditorState, app: &App, entities: &[Entity]) {
    state.select_entity(Some(entities[0]), app);
    for &entity in &entities[1..] { state.toggle_entity_selection(entity, app); }
}

fn close(a: Vec3, b: Vec3) { assert!(a.abs_diff_eq(b, 1e-4), "{a:?} != {b:?}"); }

#[test]
fn batch_move_projects_each_parent_and_records_one_history_entry() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.tools.tl_auto_key = true;
    let parent = object(&mut app, LocalTransform::from_trs(Vec3::new(3.0, 0.0, 0.0), Quat::from_rotation_z(0.6), Vec3::new(-2.0, 3.0, 1.0)));
    let first = object(&mut app, LocalTransform::IDENTITY);
    app.world.entity_mut(first).insert(ParentEntity(parent));
    let descendant = object(&mut app, LocalTransform::from_translation(Vec3::Z));
    app.world.entity_mut(descendant).insert(ParentEntity(first));
    let other = object(&mut app, LocalTransform::IDENTITY);
    app.tick_edit_only();
    select(&mut state, &app, &[first, descendant, other]);

    let delta = Vec3::new(2.0, -1.0, 0.25);
    let basis = Mat3::from_mat4(app.world.get::<WorldTransform>(parent).unwrap().to_mat4());
    let mut drag = BatchMove::start(&state, &app, VIEW).unwrap();
    assert!(drag.preview(&mut app.world, delta));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    close(basis * position(&app, first), delta);
    close(position(&app, other), delta);
    assert_eq!(position(&app, descendant), Vec3::Z);
    drag.finish(&mut state, &mut app, true);

    let log = app.world.resource::<TransactionLog>();
    assert_eq!(log.undo_len(), 1);
    assert_eq!(log.last_undo_label(), Some(LABEL));
    for entity in [first, other] {
        assert_eq!(app.world.get::<me_anim::TimelinePlayer>(entity).unwrap().translation_keys.len(), 1);
    }
    assert!(app.world.get::<me_anim::TimelinePlayer>(descendant).is_none());
    assert_eq!(state.undo(&mut app).as_deref(), Some(LABEL));
    assert_eq!(position(&app, first), Vec3::ZERO);
    assert_eq!(position(&app, other), Vec3::ZERO);
    assert!(app.world.get::<me_anim::TimelinePlayer>(first).is_none());
    assert_eq!(state.redo(&mut app).as_deref(), Some(LABEL));
    close(basis * position(&app, first), delta);
    close(position(&app, other), delta);
}

#[test]
fn batch_move_3d_center_uses_the_camera_plane() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    state.cam_target = Vec3::ZERO;
    state.cam_yaw = 0.7;
    state.cam_pitch = -0.4;
    state.snap_enabled = false;
    let first = object(&mut app, LocalTransform::from_translation(Vec3::X));
    let primary = object(&mut app, LocalTransform::IDENTITY);
    app.tick_edit_only();
    select(&mut state, &app, &[first, primary]);

    let project = |point: Vec3| {
        let ndc = camera(&state, VIEW).project_point3(point);
        [VIEW.x + (1.0 + ndc.x) * 0.5 * VIEW.width, VIEW.y + (1.0 - ndc.y) * 0.5 * VIEW.height]
    };
    let origin = project(Vec3::ZERO);
    let plane_delta = state.scene_camera_pose().1 * Vec3::new(0.25, -0.5, 0.0);
    let end = project(plane_delta);
    let drag = super::super::begin_gizmo_press(origin, VIEW, &mut state, &app).unwrap().unwrap();
    assert_eq!(drag.axis, GizmoAxis::All);
    let mut input = EditorInputController::default();
    input.active_drag = Some(ActiveDrag::Gizmo(drag));
    input.handle_cursor_moved(end[0], end[1], None, &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);

    close(position(&app, primary), plane_delta);
    close(position(&app, first), Vec3::X + plane_delta);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
}

#[test]
fn batch_move_2d_center_and_axes_cancel_cleanly_and_commit_xy() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = Vec3::ZERO;
    state.snap_enabled = false;
    let a = object(&mut app, LocalTransform::from_translation(Vec3::X));
    let b = object(&mut app, LocalTransform::IDENTITY);
    app.tick_edit_only();
    select(&mut state, &app, &[a, b]);
    let handles = PlaneHandles::new(&state, Vec3::ZERO, VIEW).unwrap();
    let mut input = EditorInputController::default();
    for (handle, point) in [(GizmoAxis::X, handles.center + Vec2::X * AXIS_LENGTH), (GizmoAxis::All, handles.center)] {
        let drag = super::super::begin_gizmo_press(point.to_array(), VIEW, &mut state, &app).unwrap().unwrap();
        assert_eq!(drag.axis, handle);
        input.active_drag = Some(ActiveDrag::Gizmo(drag));
        let cursor = point + Vec2::new(45.0, -20.0);
        input.handle_cursor_moved(cursor.x, cursor.y, None, &mut state, &mut app);
        let delta = Vec3::new(45.0 * handles.per_pixel.x, if handle == GizmoAxis::X { 0.0 } else { 20.0 * handles.per_pixel.y }, 0.0);
        close(position(&app, a), Vec3::X + delta);
        close(position(&app, b), delta);
        if handle == GizmoAxis::X {
            input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
            assert_eq!(position(&app, a), Vec3::X);
            assert_eq!(position(&app, b), Vec3::ZERO);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
        } else {
            input.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        }
    }
}

#[test]
fn batch_move_rejects_invalid_selection_and_rolls_back_when_member_is_lost() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let a = object(&mut app, LocalTransform::IDENTITY);
    let b = object(&mut app, LocalTransform::IDENTITY);
    let singular = object(&mut app, LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(0.0, 1.0, 1.0)));
    app.tick_edit_only();
    select(&mut state, &app, &[a, b]);

    app.world.entity_mut(b).insert(RectTransform::default());
    assert!(BatchMove::start(&state, &app, VIEW).unwrap_err().contains("Canvas"));
    app.world.entity_mut(b).remove::<RectTransform>();
    app.world.entity_mut(b).insert(ParentEntity(singular));
    app.tick_edit_only();
    assert!(BatchMove::start(&state, &app, VIEW).unwrap_err().contains("singular"));
    app.world.entity_mut(b).remove::<ParentEntity>();
    app.tick_edit_only();

    let mut drag = BatchMove::start(&state, &app, VIEW).unwrap();
    assert!(drag.preview(&mut app.world, Vec3::X));
    state.locked_entities.insert(b.to_bits());
    assert!(!drag.current(&state, &app, VIEW));
    drag.finish(&mut state, &mut app, false);
    assert_eq!(position(&app, a), Vec3::ZERO);
    assert_eq!(position(&app, b), Vec3::ZERO);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);

    state.locked_entities.remove(&b.to_bits());
    app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 1e20;
    let mut drag = BatchMove::start(&state, &app, VIEW).unwrap();
    assert!(!drag.preview(&mut app.world, Vec3::X));
    assert_eq!(position(&app, a), Vec3::ZERO);
    assert_eq!(position(&app, b), Vec3::X * 1e20);

    state.set_scene_2d(true, &mut app);
    for mode in [GizmoMode::Rotate, GizmoMode::Scale] {
        state.gizmo_mode = mode;
        assert!(super::super::handles_visible(&state, &app, b));
    }
    crate::control_actions::handle_unity_command("GizmoRectBtn", &mut state, &mut app, None);
    assert!(!state.rect_tool);
}

#[test]
fn batch_move_tracks_prefab_child_override_and_undo() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let prefab = me_scene::format::PrefabAsset {
        schema_version: me_scene::format::SCENE_SCHEMA_VERSION, name: "Move fixture".into(),
        entities: [
            r#"(stable_id:1,name:"Root",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#,
            r#"(stable_id:2,name:"Child",tag:"",parent_id:Some(1),translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#,
        ].into_iter().map(|record| ron::from_str(record).unwrap()).collect(),
    };
    let source = me_scene::PrefabSourceRef { guid: None, path: "assets/MoveFixture.prefab.ron".into() };
    let instances = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, Vec3::ZERO).unwrap();
    let child = instances[1];
    let peer = object(&mut app, LocalTransform::IDENTITY);
    app.tick_edit_only();
    select(&mut state, &app, &[child, peer]);

    let mut drag = BatchMove::start(&state, &app, VIEW).unwrap();
    assert!(drag.preview(&mut app.world, Vec3::X));
    drag.finish(&mut state, &mut app, true);
    assert!(app.world.get::<me_scene::PrefabInstanceNode>(child).unwrap().overridden_fields.contains("transform.translation"));
    assert_eq!(position(&app, child), Vec3::X);
    assert_eq!(position(&app, peer), Vec3::X);
    assert_eq!(state.undo(&mut app).as_deref(), Some(LABEL));
    assert!(app.world.get::<me_scene::PrefabInstanceNode>(child).unwrap().overridden_fields.is_empty());
    assert_eq!(position(&app, child), Vec3::ZERO);
    assert_eq!(position(&app, peer), Vec3::ZERO);
}

#[test]
fn snap_step_single_and_batch_translation_share_custom_step_and_real_history() {
    for multi in [false, true] {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.scene_is_2d = false;
        state.cam_target = Vec3::ZERO;
        state.cam_yaw = 0.7;
        state.cam_pitch = -0.4;
        state.snap_increment = 0.375;
        state.snap_enabled = multi;
        let other = object(&mut app, LocalTransform::from_translation(Vec3::X));
        let primary = object(&mut app, LocalTransform::IDENTITY);
        app.tick_edit_only();
        if multi { select(&mut state, &app, &[other, primary]); }
        else { select(&mut state, &app, &[primary]); }

        let project = |point: Vec3| {
            let ndc = camera(&state, VIEW).project_point3(point);
            [VIEW.x + (1.0 + ndc.x) * 0.5 * VIEW.width, VIEW.y + (1.0 - ndc.y) * 0.5 * VIEW.height]
        };
        let origin = project(Vec3::ZERO);
        let rotation = state.scene_camera_pose().1;
        let end = project(rotation * Vec3::new(0.31, -0.67, 0.0));
        let drag = super::super::begin_gizmo_press(origin, VIEW, &mut state, &app).unwrap().unwrap();
        assert_eq!(drag.axis, GizmoAxis::All);
        let mut input = EditorInputController::default();
        if !multi { input.modifiers = winit::keyboard::ModifiersState::CONTROL; }
        input.active_drag = Some(ActiveDrag::Gizmo(drag));
        input.handle_cursor_moved(end[0], end[1], None, &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);

        let expected = rotation * Vec3::new(0.375, -0.75, 0.0);
        close(position(&app, primary), expected);
        close(position(&app, other), if multi { Vec3::X + expected } else { Vec3::X });
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert!(state.undo(&mut app).is_some());
        close(position(&app, primary), Vec3::ZERO);
        close(position(&app, other), Vec3::X);
        assert!(state.redo(&mut app).is_some());
        close(position(&app, primary), expected);
    }
}

#[test]
fn snap_step_2d_batch_center_snaps_xy_without_changing_relative_positions() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = Vec3::ZERO;
    state.snap_enabled = true;
    state.snap_increment = 0.375;
    let first = object(&mut app, LocalTransform::from_translation(Vec3::X));
    let primary = object(&mut app, LocalTransform::IDENTITY);
    app.tick_edit_only();
    select(&mut state, &app, &[first, primary]);
    let handles = PlaneHandles::new(&state, Vec3::ZERO, VIEW).unwrap();
    let drag = super::super::begin_gizmo_press(handles.center.to_array(), VIEW, &mut state, &app).unwrap().unwrap();
    assert_eq!(drag.axis, GizmoAxis::All);
    let mut input = EditorInputController::default();
    input.active_drag = Some(ActiveDrag::Gizmo(drag));
    let cursor = handles.center + Vec2::new(0.31 / handles.per_pixel.x, 0.67 / handles.per_pixel.y);
    input.handle_cursor_moved(cursor.x, cursor.y, None, &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);
    let expected = Vec3::new(0.375, -0.75, 0.0);
    close(position(&app, primary), expected);
    close(position(&app, first), Vec3::X + expected);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
}


#[test]
fn scene_2d_group_gizmo_rotates_and_scales_about_center_with_undo() {
    use super::super::{begin_gizmo_press, gizmo_origin_for, gizmo_scale_at};
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = Vec3::ZERO;
    state.handle_pivot = crate::state::HandlePivot::Center;
    state.handle_space = crate::state::HandleSpace::Global;
    state.snap_enabled = false;
    state.snap_rotation_degrees = 20.0;
    let a = object(&mut app, LocalTransform::from_translation(Vec3::X));
    let b = object(&mut app, LocalTransform::from_translation(-Vec3::X));
    app.tick_edit_only();
    select(&mut state, &app, &[a, b]);
    let mut input = EditorInputController::default();
    let rotation = Quat::from_rotation_z(40_f32.to_radians());
    for mode in [GizmoMode::Rotate, GizmoMode::Scale] {
        state.gizmo_mode = mode;
        let origin = gizmo_origin_for(&state, &app, b).unwrap();
        close(origin, Vec3::ZERO);
        let screen = |point| crate::rect_tool::screen_at(&state, point, VIEW);
        let radius = gizmo_scale_at(&state, origin).max(0.15) * me_render::gizmo::AXIS_RING_RADIUS;
        let (start, end, axis) = if mode == GizmoMode::Rotate {
            let next = Quat::from_rotation_z(35_f32.to_radians()) * Vec3::X;
            (screen(origin + Vec3::X * radius), screen(origin + next * radius), GizmoAxis::Z)
        } else {
            let start = screen(origin);
            (start, start + Vec2::X * 62.5, GizmoAxis::All)
        };
        let drag = begin_gizmo_press(start.to_array(), VIEW, &mut state, &app).unwrap().unwrap();
        assert_eq!(drag.axis, axis);
        input.active_drag = Some(ActiveDrag::Gizmo(drag));
        state.snap_enabled = mode == GizmoMode::Rotate;
        input.handle_cursor_moved(end.x, end.y, None, &mut state, &mut app);
        for (entity, original) in [(a, Vec3::X), (b, -Vec3::X)] {
            let current = app.world.get::<LocalTransform>(entity).unwrap();
            if mode == GizmoMode::Rotate {
                close(current.translation_vec(), rotation * original);
                close(current.rotation_quat() * Vec3::X, rotation * Vec3::X);
            } else {
                close(current.translation_vec(), original * 1.5);
                close(current.scale_vec(), Vec3::new(1.5, 1.5, 1.0));
            }
        }
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert_eq!(state.undo(&mut app).as_deref(), Some("gizmo_transform"));
        for (entity, original) in [(a, Vec3::X), (b, -Vec3::X)] {
            assert_eq!(*app.world.get::<LocalTransform>(entity).unwrap(), LocalTransform::from_translation(original));
        }
    }
}
