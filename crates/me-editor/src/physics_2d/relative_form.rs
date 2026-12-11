//! Inspector layout for Relative Joint 2D.

use super::{Field, form::Form, joints, joints_picker, relative as r};
use crate::{insp_widgets::{component_header_checkable, picker_field}, kit, theme_ext::pk};
use me_ecs::{Entity, World};
use me_physics::{RelativeBodyBinding2D as Binding, RelativeJoint2D as Joint};
use me_scene::format::RelativeJointNumericField;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number { Linear, Angular, Force, Torque, Correction }

impl Number {
    const ALL: [Self; 5] = [Self::Linear, Self::Angular, Self::Force, Self::Torque, Self::Correction];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Linear => "RelativeLinearOffset", Self::Angular => "RelativeAngularOffset", Self::Force => "RelativeMaxForce",
            Self::Torque => "RelativeMaxTorque", Self::Correction => "RelativeCorrectionFactor",
        }
    }

    pub(super) fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|number| number.name() == name) }

    pub(super) fn values(self, joint: Joint) -> [f32; 2] {
        match self {
            Self::Linear => joint.linear_offset, Self::Angular => [joint.angular_offset_deg, 0.0], Self::Force => [joint.max_force, 0.0],
            Self::Torque => [joint.max_torque, 0.0], Self::Correction => [joint.correction_factor, 0.0],
        }
    }

    pub(super) fn read(self, world: &World, owner: Entity) -> Option<([f32; 2], bool)> {
        let joint = *world.get::<Joint>(owner)?;
        Some((self.values(joint), !joint.auto_configure_offset || !matches!(self, Self::Linear | Self::Angular)))
    }

    pub(super) fn write(self, mut joint: Joint, values: [f32; 2]) -> Joint {
        let value = if values[0] == 0.0 { 0.0 } else { values[0] };
        match self {
            Self::Linear => joint.linear_offset = values.map(|v| if v == 0.0 { 0.0 } else { v }),
            Self::Angular => joint.angular_offset_deg = Joint { angular_offset_deg: value, ..Joint::default() }.normalized().angular_offset_deg,
            Self::Force => joint.max_force = value.max(0.0),
            Self::Torque => joint.max_torque = value.max(0.0),
            Self::Correction => joint.correction_factor = value.clamp(0.0, 1.0),
        }
        joint
    }
}

pub(super) fn row(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, title: &str) -> UiNodeId {
    let wide = form.width >= 280.0;
    let row = kit::row(tree, id, 24.0, 8.0, [0.0; 2]);
    if !title.is_empty() {
        let title = kit::text(tree, format!("{id}::title"), title, 11.0, pk::TEXT, FontKind::Sans, wide.then_some(112.0));
        tree.add_child(if wide { row } else { parent }, title);
    }
    tree.add_child(parent, row);
    row
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, owner: Entity) {
    let world = &form.app.world;
    let Some(joint) = r::authored_joint(form.state, world, owner) else { return; };
    let playing = form.state.is_playing;
    let open = !form.state.canvas_fields_folded.contains(r::FOLD);
    let cb = component_header_checkable(tree, form.state, parent, r::FOLD, if playing { "P2RelativeEnabled::readonly" } else { r::ENABLE },
        joint.enabled, None, "Relative Joint 2D", open, if playing { "" } else { r::MENU });
    tree.set_style(cb, UiStyle { width: Some(20.0), height: Some(20.0), hit_test_transparent: playing, ..tree.get(cb).unwrap().style });
    if !open { return; }
    let section = tree.spawn("P2RelativeSection", WidgetKind::Panel, UiStyle { gap: 4.0, pad: Some([8.0, 4.0, 8.0, 8.0]), flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, section);
    let form = Form { width: (form.width - 16.0).max(0.0), ..*form };

    let target = r::resolve(world, joint.connected_body);
    let host = r::host_pose(world, owner, playing);
    let connected = match target {
        Ok(e) => r::connected_pose(world, owner, e, playing).map_err(str::to_owned),
        Err(id) => Err(format!("Missing body #{id}")),
    };
    if let Err(error) = host { form.message(tree, section, "P2RelativeHostStatus", error, pk::WARN); }
    if let Err(error) = &connected { form.message(tree, section, "P2RelativeTargetStatus", error, pk::WARN); }
    let is_world = joint.connected_body == Binding::World;
    if !joint.enabled { form.message(tree, section, "P2RelativeStatus", "Joint disabled", pk::MUTED); }
    else if host.is_ok() && connected.is_ok() {
        let status = match (playing, is_world) {
            (false, true) => "World connection", (false, false) => "Body connection",
            (true, true) => "Active · World", (true, false) => "Active · Body",
        };
        form.message(tree, section, "P2RelativeStatus", status, super::SENSOR);
    }
    if joint.auto_configure_offset && (host.is_err() || connected.is_err()) {
        form.message(tree, section, "P2RelativeCaptureStatus", "Last saved offsets retained.", pk::MUTED);
    }
    let adjustments = &form.state.physics_ui.archive_diagnostics.relative_joint_normalization;
    if let Some(fields) = me_scene::scene_record_id(world, owner).and_then(|id| adjustments.get(&id)) {
        use RelativeJointNumericField::*;
        let labels: Vec<_> = fields.iter().map(|field| match field {
            LinearOffset => "Linear Offset", AngularOffset => "Angular Offset", MaxForce => "Max Force",
            MaxTorque => "Max Torque", CorrectionFactor => "Correction Factor",
        }).collect();
        form.message(tree, section, "P2RelativeNormalized", &format!("Stored values normalized. {}", labels.join(", ")), pk::WARN);
    }

    let label = match target {
        Ok(None) => "World".into(),
        Ok(Some(e)) => joints::body_label(world, e),
        Err(id) => format!("Missing (#{id})"),
    };
    let slot = row(tree, &form, section, "P2RelativeBodyRow", "Connected Body");
    let wide = form.width >= 280.0;
    let world_button_width = if wide && !is_world && !playing { kit::text_btn_width("Connect to World", false, false) + 8.0 } else { 0.0 };
    let available = if wide { form.width - 120.0 - world_button_width } else { form.width };
    if playing {
        form.message(tree, slot, "P2RelativeBodyPick::readonly", &label, pk::MUTED);
    } else {
        let display = joints::fit_label(&label, available - 28.0);
        let button = picker_field(tree, form.state, r::PICK, None, &display, joints_picker::relative_open(form.state, owner));
        tree.add_child(slot, button);
        if display != label && (form.state.hovered == r::PICK || form.state.physics_ui.keyboard_target.as_deref() == Some(r::PICK)) {
            form.message(tree, section, "P2RelativeBodyFullLabel", &label, pk::TEXT);
        }
        if !is_world {
            let link_row = if wide { slot } else { row(tree, &form, section, "P2RelativeWorldRow", "") };
            let button = kit::text_btn(tree, form.state, r::WORLD, None, "Connect to World", false, 24.0, false, false, pk::TEXT);
            tree.add_child(link_row, button);
        }
        if let Some((entity, error)) = form.state.physics_ui.relative_binding_error && entity == owner {
            form.message(tree, section, "P2RelativeBindingError", error, pk::ERR);
        }
    }
    form.toggle(tree, section, r::COLLIDE, "Collide Connected", joint.collide_connected, !is_world);
    if is_world { form.message(tree, section, "P2RelativeWorldHint", "World has no collision pair.", pk::MUTED); }
    form.toggle(tree, section, r::AUTO, "Auto Configure Offset", joint.auto_configure_offset, true);
    if joint.auto_configure_offset { form.message(tree, section, "P2RelativeAutoHint", "Auto", pk::MUTED); }
    form.number(tree, section, Field::Relative(Number::Linear), "Linear Offset (m)");
    form.message(tree, section, "P2RelativeLinearHint", if is_world { "World position" } else { "Connected body axes" }, pk::MUTED);
    form.number(tree, section, Field::Relative(Number::Angular), "Angular Offset (°)");
    form.message(tree, section, "P2RelativeAngularHint", if is_world { "World angle" } else { "Relative to connected body" }, pk::MUTED);
    form.number(tree, section, Field::Relative(Number::Force), "Max Force (N)");
    if joint.max_force == 0.0 { form.message(tree, section, "P2RelativeForceHint", "Linear drive off", pk::MUTED); }
    form.number(tree, section, Field::Relative(Number::Torque), "Max Torque (N·m)");
    if joint.max_torque == 0.0 { form.message(tree, section, "P2RelativeTorqueHint", "Angular motor off. Linear drive can still apply torque.", pk::MUTED); }
    form.number(tree, section, Field::Relative(Number::Correction), "Correction Factor");
    if joint.correction_factor == 0.0 { form.message(tree, section, "P2RelativeCorrectionHint", "Match velocity only", pk::MUTED); }
}
