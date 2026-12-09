//! Responsive Wheel Joint 2D Inspector.

use super::{Field, form::Form, joints, joints_picker, wheel as w};
use crate::{insp_widgets::{component_header_checkable, picker_field}, kit, theme_ext::pk};
use me_ecs::{Entity, World};
use me_physics::{RelativeJointBindingIssue2D as Issue, WheelJoint2D as Joint, WheelJointStatus2D as Status};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number { AnchorA, AnchorB, Axis, Frequency, Damping, Speed, Torque }

impl Number {
    const ALL: [Self; 7] = [Self::AnchorA, Self::AnchorB, Self::Axis, Self::Frequency, Self::Damping, Self::Speed, Self::Torque];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::AnchorA => "WheelAnchorA", Self::AnchorB => "WheelAnchorB", Self::Axis => "WheelAxisAngle",
            Self::Frequency => "WheelFrequency", Self::Damping => "WheelDampingRatio",
            Self::Speed => "WheelTargetSpeed", Self::Torque => "WheelMaxMotorTorque",
        }
    }

    pub(super) fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|number| number.name() == name) }

    pub(super) fn values(self, joint: Joint) -> [f32; 2] {
        match self {
            Self::AnchorA => joint.local_anchor_a, Self::AnchorB => joint.local_anchor_b, Self::Axis => [joint.suspension_axis_deg, 0.0],
            Self::Frequency => [joint.frequency_hz, 0.0], Self::Damping => [joint.damping_ratio, 0.0],
            Self::Speed => [joint.target_speed_deg_per_sec, 0.0], Self::Torque => [joint.max_motor_torque, 0.0],
        }
    }

    pub(super) fn read(self, world: &World, owner: Entity) -> Option<([f32; 2], bool)> {
        let joint = *world.get::<Joint>(owner)?;
        let editable = match self {
            Self::AnchorB => !joint.auto_configure_connected_anchor,
            Self::Speed | Self::Torque => joint.motor_enabled,
            _ => true,
        };
        Some((self.values(joint), editable))
    }

    pub(super) fn write(self, mut joint: Joint, values: [f32; 2]) -> Joint {
        match self {
            Self::AnchorA => joint.local_anchor_a = values, Self::AnchorB => joint.local_anchor_b = values, Self::Axis => joint.suspension_axis_deg = values[0],
            Self::Frequency => joint.frequency_hz = values[0], Self::Damping => joint.damping_ratio = values[0],
            Self::Speed => joint.target_speed_deg_per_sec = values[0], Self::Torque => joint.max_motor_torque = values[0],
        }
        joint.normalized()
    }
}

pub(super) fn wide(form: &Form<'_>) -> bool { form.width >= 280.0 }

pub(super) fn row(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, title: &str) -> UiNodeId {
    let wide = wide(form);
    let row = kit::row(tree, id, 24.0, 8.0, [0.0; 2]);
    if !title.is_empty() {
        let caption = kit::text(tree, format!("{id}::title"), title, 11.0, pk::TEXT, FontKind::Sans, wide.then_some(116.0));
        tree.add_child(if wide { row } else { parent }, caption);
    }
    tree.add_child(parent, row);
    row
}

fn runtime_status(status: Option<Status>) -> (&'static str, [f32; 4]) {
    let issue = match status {
        Some(Status::Active { .. }) => return ("Active", super::SOLID),
        Some(Status::Disabled) => return ("Joint disabled", pk::MUTED),
        Some(Status::Unassigned) => return ("No connected body", pk::WARN),
        Some(Status::SolveUnavailable) => return ("Joint solve unavailable", pk::WARN),
        Some(Status::InvalidPose { host: true }) => return ("Host pose unavailable", pk::WARN),
        Some(Status::InvalidPose { host: false }) => return ("Target pose unavailable", pk::WARN),
        Some(Status::Invalid(reason)) => reason,
        None => return ("Host physics body unavailable", pk::WARN),
    };
    (match issue {
        Issue::HostInactive => "Host inactive", Issue::HostNoRigidBody => "Host has no Rigidbody 2D",
        Issue::HostBodyDisabled => "Host Rigidbody 2D disabled", Issue::HostNotDynamic => "Host must be a dynamic Rigidbody 2D",
        Issue::HostFrozen => "Host frozen", Issue::HostBodyUnavailable => "Host physics body unavailable",
        Issue::MissingTarget => "Connected body missing", Issue::SelfConnection => "Cannot connect to this object",
        Issue::CrossScene => "Connected body belongs to another scene", Issue::TargetInactive => "Target inactive",
        Issue::TargetNoRigidBody => "Target has no Rigidbody 2D", Issue::TargetBodyDisabled => "Target Rigidbody 2D disabled",
        Issue::TargetFrozen => "Target frozen", Issue::TargetBodyUnavailable => "Target physics body unavailable",
    }, pk::WARN)
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity) {
    let world = &form.app.world;
    let state = form.state;
    let Some(joint) = w::authored_joint(state, world, owner) else { return; };
    let playing = state.is_playing;
    let open = !state.canvas_fields_folded.contains(w::FOLD);
    let check = component_header_checkable(tree, state, parent, w::FOLD, if playing { "P2WheelEnabled::readonly" } else { w::ENABLE },
        joint.enabled, None, "Wheel Joint 2D", open, if playing { "" } else { w::MENU });
    tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), flex_shrink: 0.0, hit_test_transparent: playing, ..tree.get(check).unwrap().style });
    if !open { return; }
    let section = tree.spawn("P2WheelSection", WidgetKind::Panel, UiStyle { gap: 4.0, pad: Some([8.0, 4.0, 8.0, 8.0]), flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, section);
    let form = Form { width: (form.width - 16.0).max(0.0), ..*form };
    let target = w::resolve(world, joint.connected_body);
    let host = w::host_frame(world, owner);
    let connected = match target {
        Ok(Some(target)) => w::target_allowed(world, owner, target).map_err(str::to_owned),
        Ok(None) => Err("No connected body".into()),
        Err(id) => Err(format!("Missing (#{id})")),
    };
    if playing {
        let report = w::runtime_report(world, owner);
        if let Some(report) = report.filter(|report| report.endpoint_issues.iter().any(Option::is_some)) {
            for (id, issue) in ["P2WheelHostStatus", "P2WheelTargetStatus"].into_iter().zip(report.endpoint_issues) {
                if issue.is_some() {
                    let (status, color) = runtime_status(issue);
                    form.message(tree, section, id, status, color);
                }
            }
        } else {
            let (status, color) = runtime_status(report.map(|report| report.status));
            form.message(tree, section, "P2WheelStatus", status, color);
        }
    } else {
        if !joint.enabled { form.message(tree, section, "P2WheelStatus", "Joint disabled", pk::MUTED); }
        if let Err(error) = host { form.message(tree, section, "P2WheelHostStatus", error, pk::WARN); }
        if let Err(error) = &connected { form.message(tree, section, "P2WheelTargetStatus", error, pk::WARN); }
        if joint.enabled && host.is_ok() && connected.is_ok() { form.message(tree, section, "P2WheelStatus", "Ready", super::SOLID); }
    }
    connection(tree, &form, section, owner, target);
    form.toggle(tree, section, w::COLLIDE, "Collide Connected", joint.collide_connected, true);
    if connected.is_err() { form.message(tree, section, "P2WheelCollideHint", "Applies when connected", pk::MUTED); }
    form.toggle(tree, section, w::AUTO, "Auto Configure Anchor", joint.auto_configure_connected_anchor, true);
    form.number(tree, section, Field::Wheel(Number::AnchorA), "Local Anchor A (m)");
    form.number(tree, section, Field::Wheel(Number::AnchorB), "Connected Anchor B (m)");
    if joint.auto_configure_connected_anchor {
        form.message(tree, section, "P2WheelAutoHint", if host.is_err() || connected.is_err() { "Auto · Last saved anchor retained" } else { "Auto" }, pk::MUTED);
    }
    heading(tree, section, "P2WheelSuspension", "Suspension");
    form.number(tree, section, Field::Wheel(Number::Axis), "Axis Angle (°)");
    form.number(tree, section, Field::Wheel(Number::Frequency), "Frequency (Hz)");
    if joint.frequency_hz == 0.0 { form.message(tree, section, "P2WheelFrequencyHint", "Spring and damping off", pk::MUTED); }
    form.number(tree, section, Field::Wheel(Number::Damping), "Damping Ratio");
    heading(tree, section, "P2WheelMotor", "Motor");
    form.toggle(tree, section, w::MOTOR, "Use Motor", joint.motor_enabled, true);
    form.number(tree, section, Field::Wheel(Number::Speed), "Target Speed (°/s)");
    form.number(tree, section, Field::Wheel(Number::Torque), "Max Motor Torque (N·m)");
    let motor_hint = if !joint.motor_enabled { "Motor off" } else if joint.max_motor_torque == 0.0 { "Motor off at zero torque" }
        else if joint.target_speed_deg_per_sec == 0.0 { "Brake" } else { "" };
    if !motor_hint.is_empty() { form.message(tree, section, "P2WheelMotorHint", motor_hint, pk::MUTED); }
}

fn heading(tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str) {
    let title = kit::text(tree, id, title, 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(parent, title);
}

fn connection(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity, target: Result<Option<Entity>, u64>) {
    let world = &form.app.world;
    let state = form.state;
    let label = match target { Ok(None) => "None (Unassigned)".into(), Ok(Some(target)) => joints::body_label(world, target), Err(id) => format!("Missing (#{id})") };
    let wide = wide(form);
    if state.is_playing {
        form.message(tree, parent, "P2WheelBodyReadonly", &format!("Connected Body · {label}"), pk::MUTED);
        return;
    }
    let slot = row(tree, form, parent, "P2WheelBodyRow", "Connected Body");
    let clear_width = if wide { kit::text_btn_width("Clear", false, false) + 8.0 } else { 0.0 };
    let available = if wide { form.width - 124.0 - clear_width } else { form.width };
    let display = joints::fit_label(&label, available - 28.0);
    let button = picker_field(tree, state, w::PICK, None, &display, joints_picker::wheel_open(state, owner));
    tree.get_mut(button).unwrap().accessible_label = Some(label.clone());
    tree.add_child(slot, button);
    let clear_row = if wide { slot } else { row(tree, form, parent, "P2WheelClearRow", "") };
    let clear = kit::text_btn(tree, state, w::CLEAR, None, "Clear", false, 24.0, false, false, pk::TEXT);
    tree.add_child(clear_row, clear);
    if display != label && (state.hovered == w::PICK || state.physics_ui.keyboard_target.as_deref() == Some(w::PICK)) {
        form.message(tree, parent, "P2WheelBodyFullLabel", &label, pk::TEXT);
    }
    if let Some(drag) = state.hier_drag_entity.filter(|_| state.hovered == w::PICK) {
        let (message, color) = match w::target_allowed(world, owner, drag) { Ok(()) => ("Connect body", super::SOLID), Err(reason) => (reason, pk::ERR) };
        tree.set_style(button, UiStyle { border_color: color, ..tree.get(button).unwrap().style });
        form.message(tree, parent, "P2WheelBodyDropHint", message, color);
    } else if let Some((entity, error)) = state.physics_ui.wheel_binding_error && entity == owner {
        form.message(tree, parent, "P2WheelBindingError", error, pk::ERR);
    }
}
