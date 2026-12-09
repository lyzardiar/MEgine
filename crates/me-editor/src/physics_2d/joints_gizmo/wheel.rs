//! Wheel suspension guide and preview-only Scene 2D anchor drags.

use super::{EditorState, FocusPanel, HIT, INACTIVE, Overlay, SENSOR, relative, screen};
use crate::{physics_2d::{Edit, edit_components, wheel as author}, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_ecs::Entity;
use me_physics::{PhysicsWorld2D, WheelJoint2D as Joint, WheelJointFrame2D as Frame, WheelJointStatus2D,
    capture_wheel_joint_anchor_2d, wheel_joint_frame_2d, wheel_joint_geometry_2d};
use me_ui::{UiNodeId, UiRect, UiTree};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Anchor { A, B }

impl Anchor {
    fn id(self) -> &'static str {
        match self { Self::A => "P2Handle_WheelAnchorA", Self::B => "P2Handle_WheelAnchorB" }
    }
}

pub(in crate::physics_2d) struct Drag {
    owner: Entity,
    target: Entity,
    anchor: Anchor,
    viewport: UiRect,
    origin: Vec2,
    offset: Vec2,
    before: Joint,
    preview: Joint,
}

fn editable(state: &EditorState, app: &App, owner: Entity) -> Option<(Joint, Entity, (Frame, Frame))> {
    if state.is_playing || !state.scene_is_2d || !state.show_gizmos || state.selected != Some(owner) || state.tile_brush.mode().is_some()
        || state.hidden_entities.contains(&owner.to_bits()) || state.locked_entities.contains(&owner.to_bits()) { return None; }
    let joint = *app.world.get::<Joint>(owner)?;
    if !joint.enabled { return None; }
    let target = author::resolve(&app.world, joint.connected_body).ok()??;
    Some((joint, target, author::frames(&app.world, owner, joint)?))
}

pub(super) fn press(state: &mut EditorState, app: &App, owner: Entity, cursor: [f32; 2], viewport: UiRect) -> bool {
    let Some((joint, target, (a, b))) = editable(state, app, owner) else { return false; };
    let Some(g) = wheel_joint_geometry_2d(a, b, joint) else { return false; };
    let points = [(Anchor::A, screen(state, viewport, g.anchor_a)), (Anchor::B, screen(state, viewport, g.anchor_b))];
    let origin = Vec2::from_array(cursor);
    let selected = points.into_iter().find(|(which, p)| (origin - *p).abs().max_element() <= HIT * 0.5
        && p.is_finite() && (*which == Anchor::A || !joint.auto_configure_connected_anchor));
    let Some((anchor, point)) = selected else { return false; };
    state.physics_ui.wheel_drag = Some(Drag { owner, target, anchor, viewport, origin, offset: point - origin, before: joint, preview: joint });
    state.focus_panel = FocusPanel::Scene;
    true
}

pub(super) fn motion(state: &mut EditorState, app: &App, cursor: [f32; 2]) -> bool {
    let Some(mut drag) = state.physics_ui.wheel_drag.take() else { return false; };
    let Some((joint, target, (a, b))) = editable(state, app, drag.owner).filter(|(joint, target, _)| *joint == drag.before && *target == drag.target)
        else { return true; };
    let mut joint = joint;
    let cursor = Vec2::from_array(cursor);
    if cursor != drag.origin {
        let point = crate::rect_tool::world_at(state, (cursor + drag.offset).to_array(), drag.viewport).truncate();
        match drag.anchor {
            Anchor::A => {
                let Some(anchor) = a.local_anchor(point) else { return true; };
                joint.local_anchor_a = anchor;
                if joint.auto_configure_connected_anchor {
                    let Some(anchor) = capture_wheel_joint_anchor_2d(a, b, anchor) else { return true; };
                    joint.local_anchor_b = anchor;
                }
            }
            Anchor::B => {
                let Some(anchor) = b.local_anchor(point) else { return true; };
                joint.local_anchor_b = anchor;
            }
        }
        if wheel_joint_geometry_2d(a, b, joint).is_none() { return true; }
    }
    drag.preview = joint;
    state.physics_ui.wheel_drag = Some(drag);
    true
}

pub(super) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.physics_ui.wheel_drag.take() else { return false; };
    if commit && drag.preview != drag.before && let Some((current, target, (a, b))) = editable(state, app, drag.owner)
        && current == drag.before && target == drag.target && wheel_joint_geometry_2d(a, b, drag.preview).is_some() {
        // The author transaction captures B from the committed A anchor and endpoint frames.
        let value = if drag.anchor == Anchor::A && current.auto_configure_connected_anchor {
            Joint { local_anchor_b: current.local_anchor_b, ..drag.preview }
        } else { drag.preview };
        edit_components(state, app, drag.owner, "Move Wheel Joint Anchor 2D", [Edit::WheelJoint2D(Some(value))]);
    }
    true
}

pub(super) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, viewport: UiRect) {
    if !state.show_gizmos { return; }
    let Some(owner) = state.selected.filter(|owner| !state.hidden_entities.contains(&owner.to_bits())) else { return; };
    let world = &app.world;
    let Some(authored) = world.get::<Joint>(owner).copied() else { return; };
    let preview = state.physics_ui.wheel_drag.as_ref().filter(|drag| drag.owner == owner && drag.before == authored);
    let joint = preview.map_or(authored, |drag| drag.preview).normalized();
    let frames = || author::frames(world, owner, joint).and_then(|(a, b)| wheel_joint_geometry_2d(a, b, joint));
    let (geometry, fallback, active) = if state.is_playing {
        let report = world.get_resource::<PhysicsWorld2D>().and_then(|physics| physics.wheel_joint_report(owner));
        let visible = report.filter(|report| matches!(report.status, WheelJointStatus2D::Active { .. } | WheelJointStatus2D::Disabled));
        (visible.and_then(|report| report.geometry), report.and_then(|report| report.anchor_a),
            report.is_some_and(|report| matches!(report.status, WheelJointStatus2D::Active { .. })))
    } else {
        (frames(), wheel_joint_frame_2d(world, owner).and_then(|frame| frame.world_anchor(joint.local_anchor_a)), joint.enabled)
    };
    let canvas = Overlay { parent, bounds: Vec2::new(viewport.width, viewport.height), transparent: true };
    let project = |point| screen(state, viewport, point);
    let Some(g) = geometry else {
        if let Some(a) = fallback {
            let a = project(a);
            draw_a(tree, &canvas, a, INACTIVE);
            relative::label(tree, &canvas, "WheelJointInactive", "Inactive", a);
        }
        return;
    };
    let (a, b) = (project(g.anchor_a), project(g.anchor_b));
    let a_color = if active { SENSOR } else { INACTIVE };
    let b_color = if active { pk::WARN } else { INACTIVE };
    if let Some(direction) = (project(g.axis) - project(Vec2::ZERO)).try_normalize() {
        let tip = b + direction * 48.0;
        let root = tip - direction * 6.0;
        canvas.line(tree, "WheelJointAxis", b - direction * 48.0, tip, 1.0, b_color, false);
        for sign in [-1.0, 1.0] {
            canvas.line(tree, "WheelJointAxisArrow", root + direction.perp() * (sign * 3.0), tip, 1.0, b_color, false);
        }
    }
    if active {
        let axis = g.axis.as_dvec2();
        let zero = g.anchor_b.as_dvec2();
        let foot = project((zero + axis * axis.dot(g.anchor_a.as_dvec2() - zero)).as_vec2());
        if b.distance(foot) > 2.0 { canvas.line(tree, "WheelJointTravel", b, foot, 1.0, b_color, false); }
        if foot.distance(a) > 2.0 { canvas.line(tree, "WheelJointLateral", foot, a, 1.0, a_color, true); }
    }
    relative::outline(tree, &canvas, "WheelJointAnchorB", b, [Vec2::NEG_Y * 5.0, Vec2::X * 5.0, Vec2::Y * 5.0, Vec2::NEG_X * 5.0], b_color);
    draw_a(tree, &canvas, a, a_color);
    if editable(state, app, owner).is_some() {
        let hit = Overlay { transparent: false, ..canvas };
        if !joint.auto_configure_connected_anchor { hit.rect(tree, Anchor::B.id(), b - Vec2::splat(HIT * 0.5), Vec2::splat(HIT), [0.0; 4]); }
        hit.rect(tree, Anchor::A.id(), a - Vec2::splat(HIT * 0.5), Vec2::splat(HIT), [0.0; 4]);
    }
}

fn draw_a(tree: &mut UiTree, canvas: &Overlay, center: Vec2, color: [f32; 4]) {
    relative::outline(tree, canvas, "WheelJointAnchorA", center, relative::square(4.0), color);
    for axis in [Vec2::X, Vec2::Y] {
        canvas.line(tree, "WheelJointAnchorACross", center - axis * 2.0, center + axis * 2.0, 1.0, color, false);
    }
}
