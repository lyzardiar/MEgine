//! Inspector controls and binding diagnostics for fixed and hinge joints.

use super::{Field, SOLID, form::Form, joints::{self, Joint, Number}};
use crate::insp_widgets::{component_header_checkable, field_box, picker_field};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_physics::{BodyKind, FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Unassigned,
    Missing(u64),
    NoBody(Entity),
    Inactive(Entity),
    SelfConnection,
    Bound(Entity),
}

impl Binding {
    fn get(app: &App, owner: Entity, joint: Joint) -> Self {
        let world = &app.world;
        match joint.common.connected_body {
            RuntimeBodyBinding::Unassigned => Self::Unassigned,
            RuntimeBodyBinding::Missing(id) => Self::Missing(id),
            RuntimeBodyBinding::Entity { entity, .. } if entity == owner => Self::SelfConnection,
            RuntimeBodyBinding::Entity { stable_id, .. } => {
                let Some(entity) = joint.target(world) else { return Self::Missing(stable_id); };
                let Some(body) = world.get::<RigidBody2D>(entity) else { return Self::NoBody(entity); };
                if !body.enabled || !EditorState::is_entity_active(app, entity) { Self::Inactive(entity) } else { Self::Bound(entity) }
            }
        }
    }

    fn target(self) -> Option<Entity> {
        match self { Self::NoBody(e) | Self::Inactive(e) | Self::Bound(e) => Some(e), _ => None }
    }

    fn appearance(self, app: &App, owner: Entity) -> (String, [f32; 4], &str) {
        let world = &app.world;
        match self {
            Self::Unassigned => ("None (RigidBody 2D)".into(), pk::INPUT_BORDER, "Assign a Connected Body to activate this joint."),
            Self::Missing(id) => (format!("✖ Missing (Entity #{id})"), pk::ERR, "Connected GameObject was deleted · joint inactive"),
            Self::NoBody(e) => (format!("⚠ {}", joints::body_label(world, e)), pk::WARN, "Connected target requires a RigidBody 2D"),
            Self::Inactive(e) => (format!("{} (Inactive / Body Disabled)", joints::body_label(world, e)), pk::WARN, "Target RigidBody 2D is disabled or inactive · standby"),
            Self::SelfConnection => (format!("✖ Self-Connection ({})", joints::body_name(world, owner)), pk::ERR, "A joint cannot connect a body to itself"),
            Self::Bound(e) => (joints::body_label(world, e), pk::INPUT_BORDER, ""),
        }
    }
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity) {
    let mut host_repair = false;
    let mut target_repair = None;
    for kind in joints::KINDS {
        let Some(joint) = Joint::read(&form.app.world, owner, kind) else { continue; };
        let fold = joints::fold_id(kind);
        let expanded = !form.state.canvas_fields_folded.contains(fold);
        let id = |suffix: &str| joints::control(kind, suffix);
        let guard = if form.state.is_playing { "::readonly" } else { "" };
        let check = component_header_checkable(tree, form.state, parent, fold, &id(&format!("Enabled{guard}")), joint.common.enabled,
            Some((ic::LINK, pk::MUTED)), joints::title(kind), expanded, &id(&format!("Menu{guard}")));
        tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(check).unwrap().style });
        if !expanded { continue; }
        let section = form.section(tree, parent, &format!("{fold}::body"));
        let binding = Binding::get(form.app, owner, joint);
        let a = joint.common;
        let host_body = form.app.world.get::<RigidBody2D>(owner);
        let allowed = a.enabled && !form.state.is_playing;
        let body_missing = host_body.is_none();
        if !host_body.is_some_and(|rb| rb.enabled) || !EditorState::is_entity_active(form.app, owner) {
            form.message(tree, section, &id("HostWarning"), "Host requires an enabled RigidBody 2D", pk::WARN);
            if allowed && body_missing && !host_repair {
                button(tree, form, section, "P2JointAddHostBody", "Add RigidBody 2D");
                host_repair = true;
            }
        }
        if degenerate(form.app, owner, binding) {
            form.message(tree, section, &id("ScaleWarning"), "Joint paused · check zero/degenerate Transform scale", pk::ERR);
        }
        if a.enabled && EditorState::is_entity_active(form.app, owner) && !degenerate(form.app, owner, binding) && let Binding::Bound(target) = binding
            && let Some(a) = host_body.filter(|rb| rb.enabled)
            && a.kind != BodyKind::Dynamic && form.app.world.get::<RigidBody2D>(target).is_some_and(|b| b.kind != BodyKind::Dynamic) {
            form.message(tree, section, &id("NonDynamic"), "Both bodies are non-dynamic · joint registered with zero relative motion", super::SENSOR);
        }
        slot(tree, form, section, owner, kind, binding, allowed);
        if allowed && binding == Binding::SelfConnection { button(tree, form, section, &id("ClearBinding"), "Clear Binding"); }
        if let Binding::NoBody(e) = binding && allowed && target_repair != Some(e) {
            let repair_id = if target_repair.is_none() { "P2JointAddBodyToTarget".into() } else { format!("P2JointAddBodyToTarget_{}", joints::prefix(kind)) };
            button(tree, form, section, &repair_id, "Add RigidBody 2D to Target");
            target_repair = Some(e);
        }
        form.toggle(tree, section, &id("Collide"), "Collide Connected", a.collide_connected, allowed);
        form.toggle(tree, section, &id("AutoAnchor"), "Auto Configure Anchor", a.auto_configure_connected_anchor, allowed);
        form.number(tree, section, Field::Joint(kind, Number::AnchorA), "Local Anchor A");
        if allowed && !a.auto_configure_connected_anchor && matches!(binding, Binding::Bound(_)) {
            button(tree, form, section, &id("SnapBtn"), "Snap B to A");
        }
        let title_b = if a.auto_configure_connected_anchor { "Connected Anchor B (Auto-derived)" } else { "Connected Anchor B" };
        let title_ref = if a.auto_configure_connected_anchor && kind == JointKind2D::Fixed { "Reference Angle (°) (Auto-derived)" } else { "Reference Angle (°)" };
        form.number(tree, section, Field::Joint(kind, Number::AnchorB), title_b);
        form.number(tree, section, Field::Joint(kind, Number::RefAngle), title_ref);
        if let Some(hinge) = joint.hinge {
            hinge_fields(tree, form, section, hinge, allowed);
        }
        if form.state.is_playing { telemetry(tree, form, section, owner, kind); }
    }
}

fn slot(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity, kind: JointKind2D, binding: Binding, allowed: bool) {
    let id = |suffix: &str| joints::control(kind, suffix);
    let pick_id = id("BodyPick");
    let (value, mut color, message) = binding.appearance(form.app, owner);
    let mut drag_message = None;
    if let Some(target) = form.state.hier_drag_entity
        && allowed && form.state.hovered == pick_id {
        color = match joints::target_allowed(&form.app.world, owner, target) {
            Ok(()) => SOLID,
            Err(reason) => { drag_message = Some(reason); pk::ERR }
        };
    }
    let row = form.row(tree, parent, &format!("{pick_id}::row"), "Connected Body");
    let wide = form.width >= 300.0;
    let stacked = form.width < 300.0;
    let slot_width = if form.width < 260.0 { form.width - 48.0 }
        else if stacked { form.width - 150.0 } else { form.width - 126.0 - 76.0 - 74.0 };
    let value = joints::fit_label(&value, slot_width.max(22.0));
    let slot = if allowed {
        picker_field(tree, form.state, &pick_id, None, &value, super::joints_picker::connected_open(form.state, owner, kind))
    } else {
        let slot = field_box(tree, &format!("{pick_id}::readonly"), false);
        let text = kit::text_grow(tree, format!("{pick_id}::value"), &value, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(slot, text);
        slot
    };
    let style = tree.get(slot).unwrap().style;
    tree.set_style(slot, UiStyle { border_color: color, ..style });
    tree.add_child(row, slot);
    let actions = if stacked {
        let actions = kit::row(tree, format!("{pick_id}::actions"), 24.0, 5.0, [0.0; 2]);
        tree.add_child(parent, actions);
        actions
    } else { row };
    for (suffix, icon, text, enabled) in [
        ("BodyLocate", ic::LOCATE_FIXED, if wide { "Locate" } else { "" }, allowed && binding.target().is_some()),
        ("BodyClear", ic::X, "", allowed && binding != Binding::Unassigned),
    ] {
        let name = id(suffix);
        let name = if enabled { name } else { format!("{name}::readonly") };
        let color = if enabled { pk::TEXT } else { pk::MUTED };
        let action = if text.is_empty() { kit::icon_btn(tree, form.state, &name, icon, 22.0, 13.0, false, color) }
            else { kit::text_btn(tree, form.state, &name, Some(icon), text, false, 24.0, false, false, color) };
        let style = tree.get(action).unwrap().style;
        tree.set_style(action, UiStyle { width: Some(if text.is_empty() { 22.0 } else { 54.0 }), height: Some(24.0), flex_shrink: 0.0,
            pad: if text.is_empty() { style.pad } else { Some([3.0, 0.0, 3.0, 0.0]) }, ..style });
        tree.add_child(actions, action);
    }
    let message = drag_message.unwrap_or(message);
    if !message.is_empty() {
        let tint = if color == pk::INPUT_BORDER { pk::MUTED } else { color };
        form.message(tree, parent, &id("BodyDiagnostic"), message, tint);
    }
}

fn button(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, title: &str) {
    let row = kit::row(tree, format!("{id}::row"), 26.0, 0.0, [0.0; 2]);
    let btn = kit::text_btn(tree, form.state, id, None, title, false, 24.0, true, false, pk::TEXT);
    tree.set_style(btn, UiStyle { flex_grow: 1.0, width: Some(0.0), ..tree.get(btn).unwrap().style });
    tree.add_child(row, btn);
    tree.add_child(parent, row);
}

fn hinge_fields(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, hinge: HingeJoint2D, allowed: bool) {
    let kind = JointKind2D::Hinge;
    form.toggle(tree, parent, "P2HingeUseLimits", "Use Limits", hinge.use_limits, allowed);
    if hinge.use_limits {
        form.number(tree, parent, Field::Joint(kind, Number::LimitMin), "Lower Angle (°)");
        form.number(tree, parent, Field::Joint(kind, Number::LimitMax), "Upper Angle (°)");
        let min = hinge.limits.min_angle_deg;
        if min > hinge.limits.max_angle_deg {
            form.message(tree, parent, "P2HingeLimitOrder", &format!("Lower > Upper: runtime clamps Upper to Lower (locked at {min}°)"), pk::WARN);
            if allowed { button(tree, form, parent, "P2HingeSwapLimits", "Swap Min/Max"); }
        }
    }
    form.toggle(tree, parent, "P2HingeUseMotor", "Use Motor", hinge.use_motor, allowed);
    if hinge.use_motor {
        form.number(tree, parent, Field::Joint(kind, Number::MotorSpeed), "Motor Speed (°/s)");
        form.number(tree, parent, Field::Joint(kind, Number::MotorTorque), "Max Torque (N·m)");
        if hinge.motor.max_torque == 0.0 {
            form.message(tree, parent, "P2HingeMotorNoForce", "Zero max torque: motor applies no force", pk::MUTED);
        }
    }
}

fn telemetry(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity, kind: JointKind2D) {
    let physics = form.app.world.get_resource::<PhysicsWorld2D>();
    let data = match kind {
        JointKind2D::Fixed if physics.is_some_and(|p| p.fixed_joint_handle(owner).is_some()) => "Active".into(),
        JointKind2D::Hinge if physics.is_some_and(|p| p.hinge_joint_handle(owner).is_some()) => {
            let p = physics.unwrap();
            let angle = p.hinge_angle_deg(owner).unwrap_or_default();
            let speed = p.hinge_angular_speed_deg(owner).unwrap_or_default();
            format!("Angle: {angle:.1}° · Speed: {speed:.1}°/s · Active")
        }
        _ => "Inactive".into(),
    };
    form.message(tree, parent, "P2JointTelemetry", "Runtime Telemetry", pk::MUTED);
    let node = kit::text(tree, "P2JointTelemetry::lbl", &data, 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(parent, node);
}

fn degenerate(app: &App, owner: Entity, binding: Binding) -> bool {
    !joints::scale_valid(&app.world, owner) || binding.target().is_some_and(|e| !joints::scale_valid(&app.world, e))
}

pub(super) fn collect_diagnostics(app: &mut App, active: &mut HashSet<(Entity, &'static str)>) {
    let mut fixed = app.world.query_filtered::<Entity, me_ecs::With<FixedJoint2D>>();
    let mut hinge = app.world.query_filtered::<Entity, me_ecs::With<HingeJoint2D>>();
    let owners = fixed.iter(&app.world).map(|e| (e, JointKind2D::Fixed)).chain(hinge.iter(&app.world).map(|e| (e, JointKind2D::Hinge)));
    for (owner, kind) in owners {
        let Some(joint) = Joint::read(&app.world, owner, kind).filter(|j| j.common.enabled) else { continue; };
        let a = joint.common;
        let binding = Binding::get(app, owner, joint);
        if binding == Binding::SelfConnection { active.insert((owner, "JointSelfConnection")); }
        if degenerate(app, owner, binding) { active.insert((owner, "DegenerateJointScale")); }
        if a.local_anchor_a.into_iter().chain(a.local_anchor_b).chain([a.reference_angle_deg]).any(|n| !n.is_finite()) {
            active.insert((owner, "InvalidJointAnchor2D"));
        }
        if joint.hinge.is_some_and(|h| !h.limits.min_angle_deg.is_finite() || !h.limits.max_angle_deg.is_finite()) {
            active.insert((owner, "InvalidJointLimits2D"));
        }
    }
}
