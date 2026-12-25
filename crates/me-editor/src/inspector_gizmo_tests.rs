use super::*;
use crate::{gizmo_drag::{gizmo_origin_for, gizmo_scale_at, world_rotation}, selection::Selection, state::{HandlePivot, HandleSpace}};
use me_base::{Quat, Vec3};
use me_ecs::{ParentEntity, WorldTransform};
use me_render::{GizmoAxis, GizmoMode};

fn fixture() -> (Probe, [Entity; 4]) {
    let mut p = Probe::empty(320.0);
    let (a, b, child, parent) = (p.entity, p.object("Other"), p.object("Child"), p.object("Container"));
    p.state.select_entity(Some(parent), &p.app);
    p.click("InspLockBtn");
    let root = LocalTransform::from_trs(Vec3::new(2.0, 0.0, 0.0), Quat::from_rotation_z(0.7), Vec3::new(-1.5, 2.0, 0.5));
    p.app.world.entity_mut(parent).insert(root);
    p.app.world.entity_mut(a).insert((ParentEntity(parent), LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_x(0.31), Vec3::new(-2.0, 0.0, 0.5))));
    p.app.world.entity_mut(b).insert(LocalTransform::from_translation(-Vec3::X * 2.0));
    p.app.world.entity_mut(child).insert((ParentEntity(a), LocalTransform::from_translation(Vec3::Z)));
    p.app.tick_edit_only();
    p.state.focus_panel = FocusPanel::Scene;
    p.state.handle_space = HandleSpace::Global;
    p.state.handle_pivot = HandlePivot::Center;
    p.state.gizmo_mode = GizmoMode::Translate;
    p.state.show_gizmos = true;
    p.state.rect_tool = false;
    p.state.snap_enabled = false;
    p.state.snap_increment = 0.5;
    p.state.cam_yaw = 0.72;
    p.state.cam_pitch = -0.55;
    p.state.cam_target = Vec3::ZERO;
    p.state.cam_distance = 10.0;
    p.state.select_entities(Selection::group(vec![b, a]), &p.app);
    (p, [a, b, child, parent])
}

fn position(p: &Probe, e: Entity) -> Vec3 { p.app.world.get::<WorldTransform>(e).unwrap().translation() }

fn project(p: &Probe, vp: UiRect, world: Vec3) -> [f32; 2] {
    let camera = p.state.build_scene_camera(vp.width / vp.height);
    let ndc = (camera.proj * camera.view).project_point3(world);
    [vp.x + (ndc.x + 1.0) * vp.width * 0.5, vp.y + (1.0 - ndc.y) * vp.height * 0.5]
}

fn press(p: &mut Probe, axis: GizmoAxis, direction: Vec3) -> (UiRect, Vec3, Vec3) {
    let tree = p.tree();
    let vp = rect(&tree, "scene_view");
    let origin = gizmo_origin_for(&p.state, &p.app, p.state.selected.unwrap()).unwrap();
    let start = origin + direction * gizmo_scale_at(&p.state, origin);
    p.input.cursor_px = project(p, vp, start);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    assert!(matches!(&p.input.active_drag, Some(crate::controls::ActiveDrag::Gizmo(g)) if g.axis == axis), "missing {axis:?} at {:?}", p.input.cursor_px);
    (vp, origin, start)
}

fn move_to(p: &mut Probe, vp: UiRect, world: Vec3) {
    let tree = p.tree();
    let [x, y] = project(p, vp, world);
    p.input.handle_cursor_moved(x, y, Some(&tree), &mut p.state, &mut p.app);
    p.app.tick_edit_only();
}

fn close(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 0.002), "expected {expected:?}, got {actual:?}");
}

#[test]
fn gizmo_moves_overlapping_roots_once_and_restores_on_interrupt() {
    let (mut p, [a, b, child, parent]) = fixture();
    let members = [a, child, b];
    let before = members.map(|e| position(&p, e));
    let local = [a, b, child, parent].map(|e| p.transform(e));
    for attempt in 0..6 {
        p.state.select_entities(Selection::group(members.to_vec()), &p.app);
        p.state.tools.tl_auto_key = true;
        let (vp, _, start) = press(&mut p, GizmoAxis::X, Vec3::X * 0.9);
        p.input.modifiers = ModifiersState::CONTROL;
        move_to(&mut p, vp, start + Vec3::X * 0.78);
        p.input.modifiers = ModifiersState::empty();
        for (i, e) in members.into_iter().enumerate() { close(position(&p, e), before[i] + Vec3::X); }
        match attempt {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            3 => { p.state.locked_entities.insert(a.to_bits()); }
            4 => p.state.select_entities(Selection::group(vec![child, b]), &p.app),
            _ => {}
        }
        p.release();
        p.state.locked_entities.clear();
        if attempt == 5 { break; }
        assert_eq!([a, b, child, parent].map(|e| p.transform(e)), local);
        assert_eq!(p.history(), (0, 0));
    }
    assert_eq!(p.history(), (1, 0));
    for e in [a, b] { assert!(p.app.world.get::<me_anim::TimelinePlayer>(e).is_some()); }
    for (i, e) in [child, parent].into_iter().enumerate() {
        assert!(p.app.world.get::<me_anim::TimelinePlayer>(e).is_none());
        assert_eq!(p.transform(e), local[i + 2]);
    }
    assert_eq!(p.state.inspected_entities(), &[parent]);
    p.state.undo(&mut p.app).unwrap();
    for e in [a, b] { assert!(p.app.world.get::<me_anim::TimelinePlayer>(e).is_none()); }
    assert_eq!([a, b, child, parent].map(|e| p.transform(e)), local);
    p.state.redo(&mut p.app).unwrap();
    for (i, e) in members.into_iter().enumerate() { close(position(&p, e), before[i] + Vec3::X); }
}

#[test]
fn group_scale_keeps_an_external_edit_and_restores_only_owned_previews() {
    let (mut p, [a, b, ..]) = fixture();
    let original = p.transform(a);
    p.state.gizmo_mode = GizmoMode::Scale;
    press(&mut p, GizmoAxis::All, Vec3::ZERO);
    p.drag(p.input.cursor_px, 62.5);
    assert_ne!(p.transform(a), original);
    let external = LocalTransform::from_translation(Vec3::Y * 7.0);
    *p.app.world.get_mut::<LocalTransform>(b).unwrap() = external;
    p.release();
    assert_eq!(p.transform(a), original);
    assert_eq!(p.transform(b), external);
    assert_eq!(p.history(), (0, 0));
}

#[test]
fn rotate_y_and_scale_preserve_signed_axes_and_respect_the_pivot() {
    for pivot in [HandlePivot::Center, HandlePivot::Pivot] {
        let (mut p, [a, b, ..]) = fixture();
        p.state.handle_pivot = pivot;
        p.tap(KeyCode::KeyE);
        assert_eq!(p.state.gizmo_mode, GizmoMode::Rotate);
        let poses = [a, b].map(|e| (position(&p, e), world_rotation(&p.app, e).unwrap(), p.transform(e).scale_vec()));
        let (vp, origin, start) = press(&mut p, GizmoAxis::Y, (Vec3::X + Vec3::Z).normalize() * 0.92);
        p.input.modifiers = ModifiersState::CONTROL;
        move_to(&mut p, vp, origin + Quat::from_rotation_y(28f32.to_radians()) * (start - origin));
        p.release();
        p.input.modifiers = ModifiersState::empty();
        let delta = Quat::from_rotation_y(30f32.to_radians());
        for (e, (pos, rot, _)) in [a, b].into_iter().zip(poses) {
            close(position(&p, e), if pivot == HandlePivot::Center { delta * pos } else { pos });
            close(world_rotation(&p.app, e).unwrap() * Vec3::Z, delta * rot * Vec3::Z);
        }
        p.state.undo(&mut p.app).unwrap();
        p.tap(KeyCode::KeyR);
        assert_eq!(p.state.gizmo_mode, GizmoMode::Scale);
        press(&mut p, GizmoAxis::All, Vec3::ZERO);
        p.drag(p.input.cursor_px, 62.5);
        p.release();
        for (e, (pos, _, scale)) in [a, b].into_iter().zip(poses) {
            close(position(&p, e), if pivot == HandlePivot::Center { pos * 1.5 } else { pos });
            close(p.transform(e).scale_vec(), scale * 1.5);
        }
        assert_eq!(p.history(), (1, 0));
    }
}

#[test]
fn local_pivots_use_the_same_world_axis_on_the_outer_view_ring() {
    let (mut p, [a, b, ..]) = fixture();
    p.state.handle_space = HandleSpace::Local;
    p.state.handle_pivot = HandlePivot::Pivot;
    p.state.gizmo_mode = GizmoMode::Rotate;
    let before = [a, b].map(|e| (position(&p, e), world_rotation(&p.app, e).unwrap()));
    let axis = (p.state.scene_camera_pose().0 - before[0].0).normalize();
    let radial = axis.cross(Vec3::Y).normalize() * me_render::gizmo::VIEW_RING_RADIUS;
    let (vp, origin, start) = press(&mut p, GizmoAxis::All, radial);
    let turn = Quat::from_axis_angle(axis, 0.38);
    move_to(&mut p, vp, origin + turn * (start - origin));
    p.release();
    for (e, (pos, rot)) in [a, b].into_iter().zip(before) {
        close(position(&p, e), pos);
        close(world_rotation(&p.app, e).unwrap() * Vec3::X, turn * rot * Vec3::X);
    }
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn local_rotation_and_single_axis_scale_follow_each_objects_own_axes() {
    let (mut p, [a, b, ..]) = fixture();
    p.state.handle_space = HandleSpace::Local;
    p.state.handle_pivot = HandlePivot::Pivot;
    p.state.gizmo_mode = GizmoMode::Rotate;
    let basis = world_rotation(&p.app, a).unwrap();
    let before = [a, b].map(|e| p.transform(e));
    let (vp, origin, start) = press(&mut p, GizmoAxis::Z, basis * (Vec3::X + Vec3::Y).normalize() * 0.92);
    let turn = Quat::from_rotation_z(-0.54);
    move_to(&mut p, vp, origin + (basis * turn * basis.inverse()) * (start - origin));
    p.release();
    for (e, tr) in [a, b].into_iter().zip(before) {
        close(p.transform(e).rotation_quat() * Vec3::X, tr.rotation_quat() * turn * Vec3::X);
        assert_eq!(p.transform(e).translation, tr.translation);
    }
    p.state.undo(&mut p.app).unwrap();
    p.state.gizmo_mode = GizmoMode::Scale;
    let (vp, origin, start) = press(&mut p, GizmoAxis::X, basis * Vec3::X * 0.9);
    move_to(&mut p, vp, origin + (start - origin) * 1.5);
    p.release();
    for (e, tr) in [a, b].into_iter().zip(before) {
        close(p.transform(e).scale_vec(), tr.scale_vec() * Vec3::new(1.45, 1.0, 1.0));
        assert_eq!(p.transform(e).translation, tr.translation);
    }
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn align_and_move_to_view_use_the_active_world_pose_and_keep_offsets() {
    let (mut p, [a, b, ..]) = fixture();
    let offset = position(&p, b) - position(&p, a);
    let initial = world_rotation(&p.app, a).unwrap();
    p.state.cam_target = Vec3::new(-4.0, 2.0, 1.0);
    let (camera_pos, camera_rot) = p.state.scene_camera_pose();
    p.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::ALT, None);
    close(position(&p, a), p.state.cam_target);
    close(position(&p, b), p.state.cam_target + offset);
    p.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::SHIFT, None);
    close(position(&p, a), camera_pos);
    close(position(&p, b), camera_pos + camera_rot * initial.inverse() * offset);
    close(world_rotation(&p.app, a).unwrap() * Vec3::Z, camera_rot * Vec3::Z);
    assert_eq!(p.history(), (2, 0));
    p.state.undo(&mut p.app).unwrap();
    close(position(&p, a), p.state.cam_target);
    p.state.locked_entities.insert(b.to_bits());
    p.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::SHIFT, None);
    assert_eq!(p.history(), (1, 1));
    close(position(&p, a), p.state.cam_target);
}
