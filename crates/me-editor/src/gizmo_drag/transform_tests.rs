use super::*;
use super::tests::{VIEWPORT, assert_vec, cursor_for, register_mesh};
use crate::controls::{ActiveDrag, EditorInputController};
use crate::state::{HandlePivot, HandleSpace};
use me_anim::TimelinePlayer;
use me_render::MeshRenderer;
use me_scene::TransactionLog;
use std::f32::consts::FRAC_PI_2;

const CENTER: Vec3 = Vec3::new(2.0, 0.5, 1.0);

fn fixture(mode: GizmoMode, space: HandleSpace) -> (App, EditorState, me_ecs::Entity) {
    let mut app = crate::build_editor_app(true);
    let parent = LocalTransform::from_trs(Vec3::X, Quat::from_rotation_z(FRAC_PI_2), Vec3::ONE);
    let parent = app.world.spawn((parent, WorldTransform::IDENTITY)).id();
    let local = LocalTransform::from_trs(Vec3::Y, Quat::IDENTITY, Vec3::new(-1.0, -2.0, 0.02));
    let mesh = MeshRenderer::default();
    let entity = app.world.spawn((local, WorldTransform::IDENTITY, mesh, ParentEntity(parent))).id();
    app.tick_edit_only();
    let mut state = EditorState::default();
    state.selected = Some(entity);
    state.focus_panel = crate::state::FocusPanel::Scene;
    state.gizmo_mode = mode;
    state.handle_space = space;
    state.show_gizmos = true;
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.snap_enabled = false;
    state.snap_increment = 0.5;
    state.cam_yaw = 0.71;
    state.cam_pitch = -0.61;
    state.cam_distance = 8.0;
    register_mesh(&mut state, mesh.mesh_id, CENTER);
    state.handle_pivot = HandlePivot::Center;
    state.cam_target = gizmo_origin_for(&state, &app, entity).unwrap();
    (app, state, entity)
}

mod center_cancel;

#[test]
fn green_ring_follows_cursor_in_both_spaces_and_preserves_offset_center() {
    for space in [HandleSpace::Global, HandleSpace::Local] {
        let (mut app, mut state, entity) = fixture(GizmoMode::Rotate, space);
        let origin = state.cam_target;
        let basis = state.gizmo_basis_rotation(&app, entity);
        let expected_y = if space == HandleSpace::Global { Vec3::Y } else { Vec3::NEG_X };
        assert_vec(basis * Vec3::Y, expected_y, GizmoAxis::Y);
        let radius = gizmo_scale_at(&state, origin) * 0.92;
        let radial = basis * Vec3::new(0.8, 0.0, 0.6) * radius;
        let turn = Quat::from_axis_angle(expected_y, -FRAC_PI_2);
        let start = cursor_for(&state, origin + radial);
        let end = cursor_for(&state, origin + turn * radial);
        let before = app.world.get::<WorldTransform>(entity).unwrap().to_mat4();
        let drag = try_begin_gizmo_drag(start, VIEWPORT, &mut state, &app).expect("green ring");
        assert_eq!(drag.axis, GizmoAxis::Y);
        apply_gizmo_drag(&drag, end, true, &state, &mut app);
        app.tick_edit_only();
        let after = app.world.get::<WorldTransform>(entity).unwrap().to_mat4();
        assert_vec(after.transform_point3(CENTER), origin, GizmoAxis::Y);
        for unit in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert_vec(after.transform_vector3(unit), turn * before.transform_vector3(unit), GizmoAxis::Y);
        }
    }
}

#[test]
fn axis_scale_respects_world_alignment_mirror_and_true_pivot() {
    for (space, expected) in [(HandleSpace::Global, [-1.0, -2.5, 0.02]), (HandleSpace::Local, [-1.5, -2.0, 0.02])] {
        let (mut app, mut state, entity) = fixture(GizmoMode::Scale, space);
        state.handle_pivot = HandlePivot::Pivot;
        let origin = gizmo_origin_for(&state, &app, entity).unwrap();
        assert_vec(origin, app.world.get::<WorldTransform>(entity).unwrap().translation(), GizmoAxis::X);
        assert!(origin.distance(state.cam_target) > 1.0);
        state.cam_target = origin;
        let axis = state.gizmo_basis_rotation(&app, entity) * Vec3::X;
        let handle = origin + axis * gizmo_scale_at(&state, origin) * 0.94;
        let cursor = cursor_for(&state, handle);
        let drag = try_begin_gizmo_drag(cursor, VIEWPORT, &mut state, &app).unwrap();
        assert_eq!(drag.axis, GizmoAxis::X);
        apply_gizmo_drag(&drag, cursor_for(&state, handle + axis * 0.5), true, &state, &mut app);
        let local = app.world.get::<LocalTransform>(entity).unwrap();
        assert_eq!(local.scale, expected);
        assert_eq!(local.translation, drag.initial.translation);
    }
}

#[test]
fn center_uniform_scale_snaps_and_records_only_the_committed_transform() {
    let (mut app, mut state, entity) = fixture(GizmoMode::Scale, HandleSpace::Global);
    state.tools.tl_auto_key = true;
    app.world.entity_mut(entity).insert(crate::legacy_animation::default_timeline());
    let initial = *app.world.get::<LocalTransform>(entity).unwrap();
    let history = app.world.resource::<TransactionLog>().undo_len();
    let mut input = EditorInputController::default();
    input.modifiers = winit::keyboard::ModifiersState::CONTROL;
    let cursor = cursor_for(&state, state.cam_target);
    for commit in [false, true] {
        let drag = try_begin_gizmo_drag(cursor, VIEWPORT, &mut state, &app).unwrap();
        assert_eq!(drag.axis, GizmoAxis::All);
        input.active_drag = Some(ActiveDrag::Gizmo(drag));
        input.handle_cursor_moved(cursor[0] + 50.0, cursor[1], None, &mut state, &mut app);
        let preview = *app.world.get::<LocalTransform>(entity).unwrap();
        assert_eq!(preview.scale_vec(), initial.scale_vec() * 1.5);
        app.tick_edit_only();
        assert_vec(gizmo_origin_for(&state, &app, entity).unwrap(), state.cam_target, GizmoAxis::All);
        input.finish_gizmo_drag(&mut state, &mut app, commit);
        if !commit {
            assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
            assert!(app.world.get::<TimelinePlayer>(entity).unwrap().scale_keys.is_empty());
            continue;
        }
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
        let timeline = app.world.get::<TimelinePlayer>(entity).unwrap();
        assert_eq!(timeline.translation_keys, [(0.0, preview.translation_vec())]);
        assert_eq!(timeline.scale_keys, [(0.0, preview.scale_vec())]);
        assert!(state.undo(&mut app).is_some());
        assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
        assert!(app.world.get::<TimelinePlayer>(entity).unwrap().scale_keys.is_empty());
        assert!(state.redo(&mut app).is_some());
        assert_eq!(app.world.get::<LocalTransform>(entity), Some(&preview));
        assert_eq!(app.world.get::<TimelinePlayer>(entity).unwrap().scale_keys.len(), 1);
    }
}

#[test]
fn reflected_and_nonuniform_parents_accept_only_representable_world_operations() {
    let parent = Mat3::from_diagonal(Vec3::new(-2.0, 1.0, 1.0));
    let inverse = parent.inverse();
    assert_eq!(rotation_axis_in_parent(parent, inverse, Vec3::X), Some(Vec3::X));
    assert!(rotation_axis_in_parent(parent, inverse, Vec3::Y).is_none());
    let mirror = Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
    assert_eq!(rotation_axis_in_parent(mirror, mirror, Vec3::Y), Some(Vec3::NEG_Y));
    let oblique = Quat::from_rotation_y(0.7);
    assert_eq!(scale_component(parent, inverse, oblique, Vec3::Y), Some(1));
    assert_eq!(scale_component(parent, inverse, oblique, Vec3::X), None);

    let (mut app, mut state, entity) = fixture(GizmoMode::Scale, HandleSpace::Global);
    app.world.get_mut::<LocalTransform>(entity).unwrap().rotation = Quat::from_rotation_z(0.7).to_array();
    app.tick_edit_only();
    let origin = gizmo_origin_for(&state, &app, entity).unwrap();
    state.cam_target = origin;
    let cursor = cursor_for(&state, origin + Vec3::X * gizmo_scale_at(&state, origin) * 0.94);
    let initial = *app.world.get::<LocalTransform>(entity).unwrap();
    assert!(begin_gizmo_press(cursor, VIEWPORT, &mut state, &app).unwrap().unwrap_err().contains("shear"));
    assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
    assert_eq!(state.hovered_gizmo_axis, None);
}

fn viewport_tree() -> (UiTree, UiRect) {
    let mut tree = UiTree::new();
    let scene = tree.spawn("scene_view", me_ui::WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        me_ui::UiStyle { width: Some(1280.0), height: Some(720.0), ..Default::default() });
    tree.set_root(scene);
    tree.compute_layout(1280.0, 720.0);
    let rect = tree.get(scene).unwrap().computed_rect;
    (tree, rect)
}

fn viewport_cursor(state: &EditorState, view: UiRect, point: Vec3) -> [f32; 2] {
    let cursor = cursor_for(state, point);
    [cursor[0] - VIEWPORT.x + view.x, cursor[1] - VIEWPORT.y + view.y]
}

fn left(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, tree: &UiTree, pressed: bool) {
    use winit::event::{ElementState, MouseButton};
    input.handle_mouse_button(MouseButton::Left, if pressed { ElementState::Pressed } else { ElementState::Released }, tree, state, app, None);
}

#[test]
fn center_handle_move_uses_the_pressed_camera_plane_and_one_reversible_transaction() {
    use winit::keyboard::{KeyCode, ModifiersState};
    for iso in [false, true] {
        let (mut app, mut state, entity) = fixture(GizmoMode::Translate, HandleSpace::Local);
        state.set_rect_tool(false);
        state.scene_is_iso = iso;
        let parent = app.world.get::<ParentEntity>(entity).unwrap().0;
        app.world.get_mut::<LocalTransform>(parent).unwrap().scale = [2.0, 0.7, 3.0];
        app.world.get_mut::<LocalTransform>(entity).unwrap().rotation = Quat::from_rotation_y(0.4).to_array();
        app.tick_edit_only();
        let initial = *app.world.get::<LocalTransform>(entity).unwrap();
        let origin = gizmo_origin_for(&state, &app, entity).unwrap();
        state.cam_target = origin;
        let (_, camera) = state.scene_camera_pose();
        let (tree, view) = viewport_tree();
        let start = viewport_cursor(&state, view, origin);
        let end = viewport_cursor(&state, view, origin + camera * Vec3::new(0.71, -0.34, 0.0));
        let mut input = EditorInputController::default();
        for commit in [false, true] {
            input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
            assert_eq!(state.hovered_gizmo_axis, Some(GizmoAxis::All));
            left(&mut input, &mut state, &mut app, &tree, true);
            assert!(input.center_handle_dragging());
            input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
            input.update_gizmo_modifiers(ModifiersState::CONTROL, &mut state, &mut app);
            app.tick_edit_only();
            let moved = gizmo_origin_for(&state, &app, entity).unwrap();
            assert_vec(moved - origin, camera * Vec3::new(0.5, -0.5, 0.0), GizmoAxis::All);
            let preview = *app.world.get::<LocalTransform>(entity).unwrap();
            assert_eq!(preview.rotation, initial.rotation);
            assert_eq!(preview.scale, initial.scale);
            if !commit {
                input.route_key(crate::keyboard::EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None },
                    &mut state, &mut app, None);
                assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
                assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
                input.update_gizmo_modifiers(ModifiersState::empty(), &mut state, &mut app);
                continue;
            }
            left(&mut input, &mut state, &mut app, &tree, false);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
            assert!(state.undo(&mut app).is_some());
            assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
            assert!(state.redo(&mut app).is_some());
            assert_eq!(app.world.get::<LocalTransform>(entity), Some(&preview));
        }
    }
}

#[test]
fn center_handle_outer_ring_rotates_about_the_visible_normal_and_undoes_once() {
    use winit::keyboard::ModifiersState;
    for iso in [false, true] {
        let (mut app, mut state, entity) = fixture(GizmoMode::Rotate, HandleSpace::Local);
        state.set_rect_tool(false);
        state.scene_is_iso = iso;
        let origin = state.cam_target;
        let initial = *app.world.get::<LocalTransform>(entity).unwrap();
        let before = app.world.get::<WorldTransform>(entity).unwrap().to_mat4();
        state.cam_target += Vec3::new(0.17, 0.08, -0.05);
        let normal = (state.scene_camera_pose().0 - origin).normalize();
        let radial = normal.cross(Vec3::Y).normalize() * gizmo_scale_at(&state, origin)
            * me_render::gizmo::VIEW_RING_RADIUS;
        let (tree, view) = viewport_tree();
        let start = viewport_cursor(&state, view, origin + radial);
        let end = viewport_cursor(&state, view, origin + Quat::from_axis_angle(normal, 37_f32.to_radians()) * radial);
        let mut input = EditorInputController::default();
        input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
        assert_eq!(state.hovered_gizmo_axis, Some(GizmoAxis::All));
        left(&mut input, &mut state, &mut app, &tree, true);
        input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
        for (modifiers, degrees) in [(ModifiersState::empty(), 37_f32), (ModifiersState::CONTROL, 30_f32)] {
            input.update_gizmo_modifiers(modifiers, &mut state, &mut app);
            app.tick_edit_only();
            let after = app.world.get::<WorldTransform>(entity).unwrap().to_mat4();
            assert_vec(after.transform_point3(CENTER), origin, GizmoAxis::All);
            let turn = Quat::from_axis_angle(normal, degrees.to_radians());
            for unit in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert_vec(after.transform_vector3(unit), turn * before.transform_vector3(unit), GizmoAxis::All);
            }
        }
        left(&mut input, &mut state, &mut app, &tree, false);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert!(state.undo(&mut app).is_some());
        assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
    }
}

#[test]
fn center_handle_uniform_scale_resnaps_when_control_changes_without_mouse_movement() {
    use winit::keyboard::ModifiersState;
    let (mut app, mut state, entity) = fixture(GizmoMode::Scale, HandleSpace::Local);
    state.set_rect_tool(false);
    let (tree, view) = viewport_tree();
    let start = viewport_cursor(&state, view, state.cam_target);
    let initial = *app.world.get::<LocalTransform>(entity).unwrap();
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    left(&mut input, &mut state, &mut app, &tree, true);
    assert!(input.center_handle_dragging());
    input.handle_cursor_moved(start[0] + 50.0, start[1], Some(&tree), &mut state, &mut app);
    assert_vec(app.world.get::<LocalTransform>(entity).unwrap().scale_vec(), initial.scale_vec() * 1.4, GizmoAxis::All);
    input.update_gizmo_modifiers(ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().scale_vec(), initial.scale_vec() * 1.5);
    input.update_gizmo_modifiers(ModifiersState::empty(), &mut state, &mut app);
    assert_vec(app.world.get::<LocalTransform>(entity).unwrap().scale_vec(), initial.scale_vec() * 1.4, GizmoAxis::All);
    state.snap_enabled = true;
    left(&mut input, &mut state, &mut app, &tree, false);
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().scale_vec(), initial.scale_vec() * 1.5);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
}

#[test]
fn center_handle_move_keeps_2d_picking_and_cancels_after_parent_changes() {
    let (mut app, mut state, entity) = fixture(GizmoMode::Translate, HandleSpace::Global);
    state.set_rect_tool(false);
    let (tree, view) = viewport_tree();
    let mut input = EditorInputController::default();
    let initial = *app.world.get::<LocalTransform>(entity).unwrap();
    state.scene_is_2d = true;
    let start_2d = viewport_cursor(&state, view, state.cam_target);
    input.handle_cursor_moved(start_2d[0], start_2d[1], Some(&tree), &mut state, &mut app);
    assert_ne!(state.hovered_gizmo_axis, Some(GizmoAxis::All));

    state.scene_is_2d = false;
    let start = viewport_cursor(&state, view, state.cam_target);
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    left(&mut input, &mut state, &mut app, &tree, true);
    assert!(input.center_handle_dragging());
    input.handle_cursor_moved(start[0] + 60.0, start[1] + 25.0, Some(&tree), &mut state, &mut app);
    assert_ne!(app.world.get::<LocalTransform>(entity), Some(&initial));
    let parent = app.world.get::<ParentEntity>(entity).unwrap().0;
    app.world.get_mut::<LocalTransform>(parent).unwrap().translation[0] += 8.0;
    let edited_parent = *app.world.get::<LocalTransform>(parent).unwrap();
    app.tick_edit_only();
    left(&mut input, &mut state, &mut app, &tree, false);
    assert!(input.active_drag.is_none());
    assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
    assert_eq!(app.world.get::<LocalTransform>(parent), Some(&edited_parent));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}
