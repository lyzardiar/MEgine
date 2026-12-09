//! Read-only relative joint guides projected into the Scene 2D viewport.

use super::{EditorState, INACTIVE, Overlay, SENSOR, screen};
use crate::{kit, physics_2d::relative as author, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_physics::{RelativeBodyBinding2D, RelativeJoint2D, RelativeJointPose2D};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree};

pub(super) fn project(state: &EditorState, viewport: UiRect, pose: RelativeJointPose2D) -> Option<(Vec2, Vec2)> {
    let center = screen(state, viewport, pose.position);
    let reference = screen(state, viewport, Vec2::ZERO);
    let point = screen(state, viewport, Vec2::from_angle(pose.angle_rad));
    let heading = (point - reference).try_normalize()?;
    center.is_finite().then_some((center, heading))
}

pub(super) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, viewport: UiRect) {
    if !state.show_gizmos { return; }
    let Some(owner) = state.selected.filter(|owner| !state.hidden_entities.contains(&owner.to_bits())) else { return; };
    let world = &app.world;
    let Some(joint) = world.get::<RelativeJoint2D>(owner) else { return; };
    let playing = state.is_playing;
    let Some((a, a_dir)) = author::pose(world, owner, playing).and_then(|pose| project(state, viewport, pose)) else { return; };
    let canvas = Overlay { parent, bounds: Vec2::new(viewport.width, viewport.height), transparent: true };
    let target = author::resolve(world, joint.connected_body).ok().and_then(|entity| author::connected_pose(world, owner, entity, playing).ok())
        .and_then(|b| Some((b, joint.target_pose(b)?)));
    let valid = author::host_pose(world, owner, playing).is_ok() && target.is_some();
    let Some((b, target)) = target.filter(|_| valid) else {
        outline(tree, &canvas, "RelativeJointActual", a, square(3.0), INACTIVE);
        canvas.line(tree, "RelativeJointActualHeading", a, a + a_dir * 16.0, 1.0, INACTIVE, false);
        label(tree, &canvas, "RelativeJointInactive", "Inactive", a);
        return;
    };
    let actual_color = if joint.enabled { SENSOR } else { INACTIVE };
    let target_color = if joint.enabled { pk::WARN } else { INACTIVE };
    let goal = project(state, viewport, target);
    let shared_heading = goal.is_some_and(|(p, direction)| p.distance(a) <= 2.0 && a_dir.dot(direction) >= 0.9995);
    outline(tree, &canvas, "RelativeJointActual", a, square(3.0), actual_color);
    canvas.line(tree, "RelativeJointActualHeading", a, a + a_dir * if shared_heading { 20.0 } else { 16.0 }, 1.0, actual_color, false);

    let b = screen(state, viewport, b.position);
    if joint.connected_body == RelativeBodyBinding2D::World {
        for axis in [Vec2::X, Vec2::Y] { canvas.line(tree, "RelativeJointWorldReference", b - axis * 4.0, b + axis * 4.0, 1.0, pk::MUTED, false); }
        label(tree, &canvas, "RelativeJointWorldLabel", "World", b);
    } else {
        for i in 0..12 {
            let point = |index| b + Vec2::from_angle(index as f32 * std::f32::consts::TAU / 12.0) * 3.0;
            canvas.line(tree, "RelativeJointBodyReference", point(i), point(i + 1), 1.0, pk::MUTED, false);
        }
    }
    let Some((goal, direction)) = goal else { return; };
    canvas.line(tree, "RelativeJointReferenceLink", b, goal, 1.0, pk::MUTED, false);
    if joint.enabled && a.distance(goal) > 2.0 { canvas.line(tree, "RelativeJointError", a, goal, 1.0, target_color, true); }
    outline(tree, &canvas, "RelativeJointTarget", goal, [Vec2::X * 4.0, Vec2::Y * 4.0, Vec2::NEG_X * 4.0, Vec2::NEG_Y * 4.0], target_color);
    if !shared_heading { canvas.line(tree, "RelativeJointTargetHeading", goal, goal + direction * 20.0, 1.0, target_color, false); }
}

pub(super) fn square(half: f32) -> [Vec2; 4] { [Vec2::new(-half, -half), Vec2::new(half, -half), Vec2::new(half, half), Vec2::new(-half, half)] }

pub(super) fn outline(tree: &mut UiTree, canvas: &Overlay, id: &str, center: Vec2, corners: [Vec2; 4], color: [f32; 4]) {
    for index in 0..corners.len() { canvas.line(tree, id, center + corners[index], center + corners[(index + 1) % corners.len()], 1.0, color, false); }
}

pub(super) fn label(tree: &mut UiTree, canvas: &Overlay, id: &str, text: &str, at: Vec2) {
    if !at.is_finite() || at.min_element() < 0.0 || at.x >= canvas.bounds.x || at.y >= canvas.bounds.y { return; }
    let width = kit::measure(text, 11.0, FontKind::Sans) + 2.0;
    let position = (at + Vec2::new(7.0, -8.0)).min((canvas.bounds - Vec2::new(width, 16.0)).max(Vec2::ZERO)).max(Vec2::ZERO);
    let node = kit::text(tree, id, text, 11.0, pk::MUTED, FontKind::Sans, Some(width));
    tree.set_style(node, UiStyle { absolute_pos: Some(position.to_array()), overlay: true, corner_radius: 0.0, hit_test_transparent: true, ..tree.get(node).unwrap().style });
    tree.add_child(canvas.parent, node);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_physics::RelativeBodyBinding2D as Binding;

    #[test]
    fn relative_joint_projects_rigid_goal_and_heading() {
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        let viewport = UiRect { x: 0.0, y: 0.0, width: 640.0, height: 480.0 };
        let body = me_ecs::Entity::from_raw_u32(7).unwrap();
        let joint = RelativeJoint2D { connected_body: Binding::Entity { entity: body, stable_id: 7 },
            linear_offset: [1.0, -2.0], angular_offset_deg: 90.0, ..Default::default() };
        let target = joint.target_pose(RelativeJointPose2D { position: Vec2::new(3.0, 4.0), angle_rad: std::f32::consts::FRAC_PI_2 }).unwrap();
        let (at, heading) = project(&state, viewport, target).unwrap();
        assert!(at.distance(screen(&state, viewport, Vec2::new(5.0, 5.0))) < 0.001);
        assert!(heading.distance(Vec2::NEG_X) < 0.001);
    }
}
