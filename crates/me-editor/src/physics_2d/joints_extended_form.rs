//! Inspector fields, telemetry, and diagnostics for Distance, Spring, and Prismatic 2D joints.

use super::button;
use crate::kit;
use crate::physics_2d::{Field, form::Form, joints::{Joint, Number}};
use crate::theme_ext::pk;
use me_ecs::Entity;
use me_physics::{DistanceJoint2D, JointKind2D, JointSpringModel, PhysicsWorld2D, PrismaticJoint2D, SpringJoint2D};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(super) fn fields(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, joint: Joint, allowed: bool) {
    match joint {
        Joint::Distance(d) => distance_fields(tree, form, parent, d, allowed),
        Joint::Spring(s) => spring_fields(tree, form, parent, s, allowed),
        Joint::Prismatic(p) => prismatic_fields(tree, form, parent, p, allowed),
        Joint::Fixed(_) | Joint::Hinge(_) => {}
    }
}

fn distance_fields(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, joint: DistanceJoint2D, allowed: bool) {
    let kind = JointKind2D::Distance;
    form.toggle(tree, parent, "P2DistanceAutoDist", "Auto Configure Distance", joint.auto_configure_distance, allowed);
    let dist_title = if joint.auto_configure_distance { "Distance (Auto-derived)" } else { "Distance" };
    form.number(tree, parent, Field::Joint(kind, Number::Dist), dist_title);
    form.toggle(tree, parent, "P2DistanceMaxOnly", "Max Distance Only", joint.max_distance_only, allowed);
}

fn spring_fields(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, joint: SpringJoint2D, allowed: bool) {
    let kind = JointKind2D::Spring;
    form.toggle(tree, parent, "P2SpringAutoDist", "Auto Configure Distance", joint.auto_configure_distance, allowed);
    let len_title = if joint.auto_configure_distance { "Rest Length (Auto-derived)" } else { "Rest Length" };
    form.number(tree, parent, Field::Joint(kind, Number::RestLen), len_title);
    form.number(tree, parent, Field::Joint(kind, Number::Stiffness), "Stiffness");
    form.number(tree, parent, Field::Joint(kind, Number::Damping), "Damping");
    let model_label = match joint.spring_model {
        JointSpringModel::ForceBased => "Force Based",
        JointSpringModel::AccelerationBased => "Acceleration Based",
    };
    let row = form.row(tree, parent, "P2SpringModel::row", "Spring Model");
    let id = if allowed && !form.state.is_playing { "P2SpringModel" } else { "P2SpringModel::readonly" };
    let color = if allowed && !form.state.is_playing { pk::TEXT } else { pk::MUTED };
    let btn = kit::text_btn(tree, form.state, id, None, model_label, false, 24.0, true, false, color);
    let style = tree.get(btn).unwrap().style;
    tree.set_style(btn, UiStyle {
        flex_grow: 1.0,
        width: Some(0.0),
        hit_test_transparent: !allowed || form.state.is_playing,
        ..style
    });
    tree.add_child(row, btn);
}

fn prismatic_fields(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, joint: PrismaticJoint2D, allowed: bool) {
    let kind = JointKind2D::Prismatic;
    form.number(tree, parent, Field::Joint(kind, Number::Axis), "Local Axis");
    let [ax, ay] = joint.local_axis;
    if !ax.is_finite() || !ay.is_finite() || ax * ax + ay * ay <= 1e-12 {
        form.message(tree, parent, "P2PrismaticAxisFallback", "Zero or invalid axis: runtime uses (1, 0)", pk::WARN);
    }
    let title_ref = if joint.auto_configure_connected_anchor { "Reference Angle (°) (Auto-derived)" } else { "Reference Angle (°)" };
    form.number(tree, parent, Field::Joint(kind, Number::RefAngle), title_ref);
    form.toggle(tree, parent, "P2PrismaticUseLimits", "Use Limits", joint.use_limits, allowed);
    if joint.use_limits {
        form.number(tree, parent, Field::Joint(kind, Number::LimitMin), "Lower Distance");
        form.number(tree, parent, Field::Joint(kind, Number::LimitMax), "Upper Distance");
        let min = joint.limits.min_distance;
        if min > joint.limits.max_distance {
            form.message(tree, parent, "P2PrismaticLimitOrder", &format!("Lower > Upper: runtime clamps Upper to Lower (locked at {min})"), pk::WARN);
            if allowed { button(tree, form, parent, "P2PrismaticSwapLimits", "Swap Min/Max"); }
        }
    }
    form.toggle(tree, parent, "P2PrismaticUseMotor", "Use Motor", joint.use_motor, allowed);
    if joint.use_motor {
        form.number(tree, parent, Field::Joint(kind, Number::MotorSpeed), "Motor Speed");
        form.number(tree, parent, Field::Joint(kind, Number::MotorForce), "Max Force");
        if joint.motor.max_force == 0.0 {
            form.message(tree, parent, "P2PrismaticMotorNoForce", "Zero max force: motor applies no force", pk::MUTED);
        }
    }
}

pub(super) fn telemetry_text(physics: Option<&PhysicsWorld2D>, owner: Entity, kind: JointKind2D) -> String {
    let Some(p) = physics else { return "Inactive".into(); };
    match kind {
        JointKind2D::Fixed if p.fixed_joint_handle(owner).is_some() => "Active".into(),
        JointKind2D::Hinge if p.hinge_joint_handle(owner).is_some() => {
            let angle = p.hinge_angle_deg(owner).unwrap_or_default();
            let speed = p.hinge_angular_speed_deg(owner).unwrap_or_default();
            format!("Angle: {angle:.1}° · Speed: {speed:.1}°/s · Active")
        }
        JointKind2D::Distance if p.distance_joint_handle(owner).is_some() => {
            let d = p.joint_distance(owner, kind).unwrap_or_default();
            format!("Distance: {d:.2} m · Active")
        }
        JointKind2D::Spring if p.spring_joint_handle(owner).is_some() => {
            let d = p.joint_distance(owner, kind).unwrap_or_default();
            format!("Distance: {d:.2} m · Active")
        }
        JointKind2D::Prismatic if p.prismatic_joint_handle(owner).is_some() => {
            let pos = p.prismatic_position(owner).unwrap_or_default();
            let speed = p.prismatic_speed(owner).unwrap_or_default();
            format!("Pos: {pos:.2} m · Speed: {speed:.2} m/s · Active")
        }
        _ => "Inactive".into(),
    }
}

pub(super) fn has_invalid_params(joint: Joint) -> Option<&'static str> {
    match joint {
        Joint::Fixed(_) => None,
        Joint::Hinge(h) => (!h.limits.min_angle_deg.is_finite() || !h.limits.max_angle_deg.is_finite()).then_some("InvalidJointLimits2D"),
        Joint::Distance(d) => (!d.distance.is_finite() || d.distance < 0.0).then_some("InvalidJointDistance2D"),
        Joint::Spring(s) => (!s.rest_length.is_finite() || s.rest_length < 0.0 || !s.stiffness.is_finite() || s.stiffness < 0.0 || !s.damping.is_finite() || s.damping < 0.0).then_some("InvalidJointSpring2D"),
        Joint::Prismatic(p) => {
            let [ax, ay] = p.local_axis;
            if !p.limits.min_distance.is_finite() || !p.limits.max_distance.is_finite() { Some("InvalidJointLimits2D") }
            else if !ax.is_finite() || !ay.is_finite() || ax * ax + ay * ay <= 1e-12 { Some("InvalidJointAxis2D") }
            else if !p.motor.max_force.is_finite() || p.motor.max_force < 0.0 { Some("InvalidJointMotor2D") }
            else { None }
        }
    }
}

pub(super) fn ref_angle_title(kind: JointKind2D, auto_anchor: bool) -> Option<&'static str> {
    match kind {
        JointKind2D::Fixed | JointKind2D::Prismatic if auto_anchor => Some("Reference Angle (°) (Auto-derived)"),
        JointKind2D::Fixed | JointKind2D::Hinge | JointKind2D::Prismatic => Some("Reference Angle (°)"),
        JointKind2D::Distance | JointKind2D::Spring => None,
    }
}
