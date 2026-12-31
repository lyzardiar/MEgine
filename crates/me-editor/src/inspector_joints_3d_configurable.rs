//! Inspector UI, validation, commands, and telemetry for 6-DOF `ConfigurableJoint3D`.

use super::{fields::{axis_field, vector}, *};
use me_physics::{
    ConfigurableJoint3D, JointDrive3D, JointMotion3D, JointSpringModel, validate_configurable_axes,
};

const LINEAR_MOTIONS: [(&str, &str); 3] = [("MotionX", "X Motion"), ("MotionY", "Y Motion"), ("MotionZ", "Z Motion")];
const ANGULAR_MOTIONS: [(&str, &str); 3] = [("AngMotionX", "Ang X Motion"), ("AngMotionY", "Ang Y Motion"), ("AngMotionZ", "Ang Z Motion")];
const DRIVE_SPECS: [(&str, &str); 6] = [
    ("DriveX", "X Drive"),
    ("DriveY", "Y Drive"),
    ("DriveZ", "Z Drive"),
    ("AngDriveX", "Ang X Drive"),
    ("AngDriveY", "Ang Y Drive"),
    ("AngDriveZ", "Ang Z Drive"),
];

fn cycle_motion(motion: JointMotion3D) -> JointMotion3D {
    match motion {
        JointMotion3D::Free => JointMotion3D::Limited,
        JointMotion3D::Limited => JointMotion3D::Locked,
        JointMotion3D::Locked => JointMotion3D::Free,
    }
}

fn motion_label(motion: JointMotion3D) -> &'static str {
    match motion {
        JointMotion3D::Free => "Free",
        JointMotion3D::Limited => "Limited",
        JointMotion3D::Locked => "Locked",
    }
}

fn motion_slot(j: &mut ConfigurableJoint3D, index: usize) -> &mut JointMotion3D {
    match index {
        0 => &mut j.x_motion,
        1 => &mut j.y_motion,
        2 => &mut j.z_motion,
        3 => &mut j.angular_x_motion,
        4 => &mut j.angular_y_motion,
        _ => &mut j.angular_z_motion,
    }
}

fn drive_slot(j: &mut ConfigurableJoint3D, index: usize) -> &mut JointDrive3D {
    match index {
        0 => &mut j.x_drive,
        1 => &mut j.y_drive,
        2 => &mut j.z_drive,
        3 => &mut j.angular_x_drive,
        4 => &mut j.angular_y_drive,
        _ => &mut j.angular_z_drive,
    }
}

fn model_label(model: JointSpringModel) -> &'static str {
    match model {
        JointSpringModel::ForceBased => "ForceBased",
        JointSpringModel::AccelerationBased => "AccelerationBased",
    }
}

pub(super) fn build(
    tree: &mut UiTree,
    form: &Form<'_>,
    body: UiNodeId,
    id: &str,
    j: ConfigurableJoint3D,
    geometry: Option<EffectiveJointGizmo3D>,
) {
    let auto = j.auto_configure_connected_anchor;
    vector(tree, form, body, id, "AxisA", "Primary Axis A", &j.local_axis_a, true);
    vector(tree, form, body, id, "SecAxisA", "Secondary Axis A", &j.local_secondary_axis_a, true);
    let shown_axis_b = geometry.filter(|_| auto).map_or(j.local_axis_b, |g| g.local_axis_b);
    let shown_sec_axis_b = if auto {
        geometry
            .filter(|g| g.world_frame_b.is_some())
            .zip(target(j.connected_body))
            .map_or(j.local_secondary_axis_b, |(g, target_entity)| {
                picker::aligned_secondary_axis_b(&form.app.world, target_entity, g, shown_axis_b)
            })
    } else {
        j.local_secondary_axis_b
    };
    vector(tree, form, body, id, "AxisB", "Primary Axis B", &shown_axis_b, !auto);
    vector(tree, form, body, id, "SecAxisB", "Secondary Axis B", &shown_sec_axis_b, !auto);
    form.button(tree, body, &format!("Btn_{id}AlignAxisB"), "Align B→A", !auto && geometry.is_some_and(|g| g.world_axis_b.is_some()));

    if !validate_configurable_axes(j.local_axis_a, j.local_secondary_axis_a) {
        form.message(tree, body, &format!("Lbl_{id}BadAxesA"), "Axes A are degenerate or collinear", pk::WARN);
    }
    if !auto && !validate_configurable_axes(j.local_axis_b, j.local_secondary_axis_b) {
        form.message(tree, body, &format!("Lbl_{id}BadAxesB"), "Axes B are degenerate or collinear", pk::WARN);
    }

    let lin_motions = [j.x_motion, j.y_motion, j.z_motion];
    let ang_motions = [j.angular_x_motion, j.angular_y_motion, j.angular_z_motion];
    let lin_limits = [j.linear_limit_x, j.linear_limit_y, j.linear_limit_z];
    let ang_limits = [j.angular_limit_x, j.angular_limit_y, j.angular_limit_z];
    let axes = ["X", "Y", "Z"];

    for (i, (key, title)) in LINEAR_MOTIONS.iter().enumerate() {
        form.button(tree, body, &format!("Btn_{id}{key}"), &format!("{title}: {}", motion_label(lin_motions[i])), true);
        if lin_motions[i] == JointMotion3D::Limited {
            let ax = axes[i];
            vector(tree, form, body, id, &format!("LinLimit{ax}Min"), &format!("Linear {ax} Min (m)"), &[lin_limits[i].min], true);
            vector(tree, form, body, id, &format!("LinLimit{ax}Max"), &format!("Linear {ax} Max (m)"), &[lin_limits[i].max], true);
        }
    }
    for (i, (key, title)) in ANGULAR_MOTIONS.iter().enumerate() {
        form.button(tree, body, &format!("Btn_{id}{key}"), &format!("{title}: {}", motion_label(ang_motions[i])), true);
        if ang_motions[i] == JointMotion3D::Limited {
            let ax = axes[i];
            vector(tree, form, body, id, &format!("AngLimit{ax}Min"), &format!("Angular {ax} Min (°)"), &[ang_limits[i].min_deg], true);
            vector(tree, form, body, id, &format!("AngLimit{ax}Max"), &format!("Angular {ax} Max (°)"), &[ang_limits[i].max_deg], true);
        }
    }

    vector(tree, form, body, id, "TargetPos", "Target Position (m)", &j.target_position, true);
    vector(tree, form, body, id, "TargetVel", "Target Velocity (m/s)", &j.target_velocity, true);
    vector(tree, form, body, id, "TargetRot", "Target Rotation (°)", &j.target_rotation_deg, true);
    vector(tree, form, body, id, "TargetAngVel", "Target Ang Vel (°/s)", &j.target_angular_velocity_deg, true);

    let drives = [j.x_drive, j.y_drive, j.z_drive, j.angular_x_drive, j.angular_y_drive, j.angular_z_drive];
    for (i, (key, label)) in DRIVE_SPECS.iter().enumerate() {
        let d = drives[i];
        form.message(tree, body, &format!("Lbl_{id}{key}"), label, pk::HI);
        vector(tree, form, body, id, &format!("{key}Stiff"), &format!("{label} Stiffness"), &[d.stiffness], true);
        vector(tree, form, body, id, &format!("{key}Damp"), &format!("{label} Damping"), &[d.damping], true);
        vector(tree, form, body, id, &format!("{key}MaxForce"), &format!("{label} Max Force"), &[d.max_force], true);
        form.button(tree, body, &format!("Btn_{id}{key}Model"), &format!("{label} Model: {}", model_label(d.model)), true);
    }

    vector(tree, form, body, id, "LimitStiff", "Limit Stiffness", &[j.limit_stiffness], true);
    vector(tree, form, body, id, "LimitDamp", "Limit Damping", &[j.limit_damping], true);
    vector(tree, form, body, id, "BreakForce", "Break Force (N)", &[j.break_force], true);
    vector(tree, form, body, id, "BreakTorque", "Break Torque (N·m)", &[j.break_torque], true);
}

pub(super) fn build_runtime_status(tree: &mut UiTree, form: &Form<'_>, body: UiNodeId, entity: Entity) {
    let broken = form
        .app
        .world
        .get_resource::<PhysicsWorld3D>()
        .and_then(|phys| phys.configurable_reaction(entity))
        .is_some_and(|r| r.broken);
    if broken {
        form.message(tree, body, "Lbl_Cfg3DBroken", "[BROKEN] Joint exceeded break threshold", pk::ERR);
        let btn = kit::text_btn(tree, form.state, "Btn_Cfg3DResetBroken", None, "Reset Broken", false, 24.0, true, false, pk::HI);
        tree.add_child(body, btn);
    }
}

pub(super) fn telemetry_line(
    world: &World,
    entity: Entity,
    geometry: Option<EffectiveJointGizmo3D>,
) -> (&'static str, String) {
    let physics = world.get_resource::<PhysicsWorld3D>();
    let reaction = physics.and_then(|phys| phys.configurable_reaction(entity));
    let active = geometry.is_some_and(|g| g.active);
    let mut line = if reaction.is_some_and(|r| r.broken) {
        "[BROKEN]".to_owned()
    } else if active {
        "Active".to_owned()
    } else {
        "Paused".to_owned()
    };
    if let Some(lin) = physics.and_then(|phys| phys.configurable_linear_offset(entity)) {
        line.push_str(&format!(" · Lin: ({:.3}, {:.3}, {:.3}) m", lin[0], lin[1], lin[2]));
    }
    if let Some(ang) = physics.and_then(|phys| phys.configurable_angular_offset_deg(entity)) {
        line.push_str(&format!(" · Ang: ({:.1}, {:.1}, {:.1})°", ang[0], ang[1], ang[2]));
    }
    if let Some(r) = reaction {
        line.push_str(&format!(" · F: {:.2} N · T: {:.2} N·m", r.force, r.torque));
    }
    ("Lbl_Cfg3DTelemetry", line)
}

pub(super) fn number(j: &mut ConfigurableJoint3D, field: &str, change: Option<f32>) -> Option<f32> {
    let (field, axis) = axis_field(field);
    let slot = match field {
        "AxisA" if axis < 3 => &mut j.local_axis_a[axis],
        "SecAxisA" if axis < 3 => &mut j.local_secondary_axis_a[axis],
        "AxisB" if axis < 3 && !j.auto_configure_connected_anchor => &mut j.local_axis_b[axis],
        "SecAxisB" if axis < 3 && !j.auto_configure_connected_anchor => &mut j.local_secondary_axis_b[axis],
        "TargetPos" if axis < 3 => &mut j.target_position[axis],
        "TargetVel" if axis < 3 => &mut j.target_velocity[axis],
        "TargetRot" if axis < 3 => &mut j.target_rotation_deg[axis],
        "TargetAngVel" if axis < 3 => &mut j.target_angular_velocity_deg[axis],
        "LinLimitXMin" => &mut j.linear_limit_x.min,
        "LinLimitXMax" => &mut j.linear_limit_x.max,
        "LinLimitYMin" => &mut j.linear_limit_y.min,
        "LinLimitYMax" => &mut j.linear_limit_y.max,
        "LinLimitZMin" => &mut j.linear_limit_z.min,
        "LinLimitZMax" => &mut j.linear_limit_z.max,
        "AngLimitXMin" => &mut j.angular_limit_x.min_deg,
        "AngLimitXMax" => &mut j.angular_limit_x.max_deg,
        "AngLimitYMin" => &mut j.angular_limit_y.min_deg,
        "AngLimitYMax" => &mut j.angular_limit_y.max_deg,
        "AngLimitZMin" => &mut j.angular_limit_z.min_deg,
        "AngLimitZMax" => &mut j.angular_limit_z.max_deg,
        "LimitStiff" => &mut j.limit_stiffness,
        "LimitDamp" => &mut j.limit_damping,
        "BreakForce" => &mut j.break_force,
        "BreakTorque" => &mut j.break_torque,
        _ => {
            let (i, (key, _)) = DRIVE_SPECS.iter().enumerate().find(|(_, (k, _))| field.starts_with(*k))?;
            let drive = drive_slot(j, i);
            match field.strip_prefix(*key)? {
                "Stiff" => &mut drive.stiffness,
                "Damp" => &mut drive.damping,
                "MaxForce" => &mut drive.max_force,
                _ => return None,
            }
        }
    };
    let prior = *slot;
    if let Some(value) = change { *slot = value; }
    Some(prior)
}

pub(super) fn validate_edit(candidate: &ConfigurableJoint3D, field: &str) -> Option<&'static str> {
    let (base, _) = axis_field(field);
    match base {
        "AxisA" | "SecAxisA" => {
            if !validate_configurable_axes(candidate.local_axis_a, candidate.local_secondary_axis_a) {
                return Some("Primary and secondary axes A must be non-zero and non-collinear");
            }
        }
        "AxisB" | "SecAxisB" => {
            if !validate_configurable_axes(candidate.local_axis_b, candidate.local_secondary_axis_b) {
                return Some("Primary and secondary axes B must be non-zero and non-collinear");
            }
        }
        "LinLimitXMin" | "LinLimitXMax" if candidate.linear_limit_x.min > candidate.linear_limit_x.max => {
            return Some("Linear limit Min must be ≤ Max");
        }
        "LinLimitYMin" | "LinLimitYMax" if candidate.linear_limit_y.min > candidate.linear_limit_y.max => {
            return Some("Linear limit Min must be ≤ Max");
        }
        "LinLimitZMin" | "LinLimitZMax" if candidate.linear_limit_z.min > candidate.linear_limit_z.max => {
            return Some("Linear limit Min must be ≤ Max");
        }
        "AngLimitXMin" | "AngLimitXMax" => {
            let l = candidate.angular_limit_x;
            if !(-180.0..=180.0).contains(&l.min_deg) || !(-180.0..=180.0).contains(&l.max_deg) {
                return Some("Enter an angle from -180° to 180°");
            }
            if l.min_deg > l.max_deg { return Some("Angular limit Min must be ≤ Max"); }
        }
        "AngLimitYMin" | "AngLimitYMax" => {
            let l = candidate.angular_limit_y;
            if !(-180.0..=180.0).contains(&l.min_deg) || !(-180.0..=180.0).contains(&l.max_deg) {
                return Some("Enter an angle from -180° to 180°");
            }
            if l.min_deg > l.max_deg { return Some("Angular limit Min must be ≤ Max"); }
        }
        "AngLimitZMin" | "AngLimitZMax" => {
            let l = candidate.angular_limit_z;
            if !(-180.0..=180.0).contains(&l.min_deg) || !(-180.0..=180.0).contains(&l.max_deg) {
                return Some("Enter an angle from -180° to 180°");
            }
            if l.min_deg > l.max_deg { return Some("Angular limit Min must be ≤ Max"); }
        }
        "LimitStiff" if candidate.limit_stiffness < 0.0 => return Some("Limit Stiffness must be ≥ 0"),
        "LimitDamp" if candidate.limit_damping < 0.0 => return Some("Limit Damping must be ≥ 0"),
        "BreakForce" if candidate.break_force < 0.0 => return Some("Break Force must be ≥ 0"),
        "BreakTorque" if candidate.break_torque < 0.0 => return Some("Break Torque must be ≥ 0"),
        _ => {
            if let Some((i, (key, _))) = DRIVE_SPECS.iter().enumerate().find(|(_, (k, _))| base.starts_with(*k)) {
                let mut copy = *candidate;
                let d = drive_slot(&mut copy, i);
                match base.strip_prefix(*key) {
                    Some("Stiff") if d.stiffness < 0.0 => return Some("Drive Stiffness must be ≥ 0"),
                    Some("Damp") if d.damping < 0.0 => return Some("Drive Damping must be ≥ 0"),
                    Some("MaxForce") if d.max_force < 0.0 => return Some("Drive Max Force must be ≥ 0"),
                    _ => {}
                }
            }
        }
    }
    None
}

pub(super) fn command(j: &mut ConfigurableJoint3D, field: &str) -> bool {
    if let Some(i) = LINEAR_MOTIONS.iter().position(|(k, _)| *k == field) {
        let slot = motion_slot(j, i);
        *slot = cycle_motion(*slot);
        return true;
    }
    if let Some(i) = ANGULAR_MOTIONS.iter().position(|(k, _)| *k == field) {
        let slot = motion_slot(j, 3 + i);
        *slot = cycle_motion(*slot);
        return true;
    }
    if let Some((i, _)) = DRIVE_SPECS.iter().enumerate().find(|(_, (k, _))| field == format!("{k}Model")) {
        let drive = drive_slot(j, i);
        drive.model = match drive.model {
            JointSpringModel::ForceBased => JointSpringModel::AccelerationBased,
            JointSpringModel::AccelerationBased => JointSpringModel::ForceBased,
        };
        return true;
    }
    false
}
