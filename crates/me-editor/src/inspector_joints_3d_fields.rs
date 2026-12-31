//! Kind-specific 3D joint Inspector fields, validation, commands, and telemetry.

use super::*;
use me_physics::JointSpringModel;

pub(super) fn build_kind_fields(
    tree: &mut UiTree,
    form: &Form<'_>,
    body: UiNodeId,
    id: &str,
    joint: Joint,
    geometry: Option<EffectiveJointGizmo3D>,
) {
    match joint {
        Joint::Fixed(j) => {
            let q = geometry.filter(|_| joint.auto()).map_or(j.reference_rotation, |g| g.reference_rotation);
            form.button(tree, body, "Seg_Fj3dRotMode", if form.state.physics_3d_ui.joints.euler { "Euler (°)" } else { "Quaternion XYZW" }, true);
            if form.state.physics_3d_ui.joints.euler { vector(tree, form, body, id, "RefEuler", "Reference Rotation (°)", &euler(q), !joint.auto()); }
            else { vector(tree, form, body, id, "RefQuat", "Reference Rotation", &q, !joint.auto()); }
            form.button(tree, body, "Btn_Fj3dCaptureRot", "Capture Current", !joint.auto() && geometry.is_some_and(|g| g.world_frame_b.is_some()));
        }
        Joint::Hinge(j) => {
            vector(tree, form, body, id, "AxisA", "Local Axis A", &j.local_axis_a, true);
            for axis in &AXES[..3] { form.button(tree, body, &format!("Btn_Hj3dAxisPreset_{axis}"), &format!("+{axis}"), true); }
            vector(tree, form, body, id, "AxisB", "Connected Axis B", &geometry.filter(|_| joint.auto()).map_or(j.local_axis_b, |g| g.local_axis_b), !joint.auto());
            form.button(tree, body, "Btn_Hj3dAlignAxisB", "Align B→A", !joint.auto() && geometry.is_some_and(|g| g.world_axis_b.is_some()));
            if let Some(g) = geometry {
                let axis = g.world_axis_a;
                let skew = g.world_axis_b.map_or(String::new(), |b| format!(" · Skew {:.1}°", axis.dot(b).clamp(-1.0, 1.0).acos().to_degrees()));
                form.message(tree, body, "Lbl_Hj3dWorldAxis", &format!("World Hinge Axis ({:.3}, {:.3}, {:.3}){skew}", axis.x, axis.y, axis.z), pk::MUTED);
            }
            vector(tree, form, body, id, "RefAngle", "Reference Angle (°)", &[j.reference_angle_deg], true);
            form.toggle(tree, body, "Chk_Hj3dUseLimits", "Use Limits", j.use_limits, true);
            if j.use_limits {
                vector(tree, form, body, id, "LimitMin", "Min Angle (°)", &[j.limits.min_angle_deg], true);
                vector(tree, form, body, id, "LimitMax", "Max Angle (°)", &[j.limits.max_angle_deg], true);
                if j.limits.min_angle_deg > j.limits.max_angle_deg {
                    form.message(tree, body, "Lbl_Hj3dBadLimits", "Min > Max: runtime clamps Max to Min", pk::WARN);
                    form.button(tree, body, "Btn_Hj3dSwapLimits", "Swap Min/Max", true);
                }
            }
            form.toggle(tree, body, "Chk_Hj3dUseMotor", "Use Motor", j.use_motor, true);
            if j.use_motor {
                vector(tree, form, body, id, "MotorSpeed", "Target Speed (°/s)", &[j.motor.target_speed_deg], true);
                vector(tree, form, body, id, "MotorTorque", "Max Torque (N·m)", &[j.motor.max_torque], true);
                if j.motor.max_torque <= 0.0 { form.message(tree, body, "Lbl_Hj3dNoTorque", "0 N·m: motor exerts zero torque", pk::MUTED); }
            }
        }
        Joint::Distance(j) => {
            form.toggle(tree, body, "Chk_Dj3dAutoDist", "Auto Configure Distance", j.auto_configure_distance, true);
            let shown = if j.auto_configure_distance {
                geometry.and_then(|g| g.target_distance).unwrap_or(j.distance)
            } else {
                j.distance
            };
            vector(
                tree,
                form,
                body,
                id,
                "Distance",
                if j.auto_configure_distance { "Distance (Auto)" } else { "Distance (m)" },
                &[shown],
                !j.auto_configure_distance,
            );
            form.toggle(tree, body, "Chk_Dj3dMaxOnly", "Max Distance Only", j.max_distance_only, true);
        }
        Joint::Spring(j) => {
            form.toggle(tree, body, "Chk_Sj3dAutoDist", "Auto Configure Distance", j.auto_configure_distance, true);
            let shown = if j.auto_configure_distance {
                geometry.and_then(|g| g.target_distance).unwrap_or(j.rest_length)
            } else {
                j.rest_length
            };
            vector(
                tree,
                form,
                body,
                id,
                "RestLen",
                if j.auto_configure_distance { "Rest Length (Auto)" } else { "Rest Length (m)" },
                &[shown],
                !j.auto_configure_distance,
            );
            vector(tree, form, body, id, "Stiffness", "Stiffness", &[j.stiffness], true);
            vector(tree, form, body, id, "Damping", "Damping", &[j.damping], true);
            let model_label = match j.spring_model {
                JointSpringModel::ForceBased => "Spring Model: Force Based",
                JointSpringModel::AccelerationBased => "Spring Model: Acceleration Based",
            };
            form.button(tree, body, "Btn_Sj3dSpringModel", model_label, true);
        }
        Joint::Prismatic(j) => {
            vector(tree, form, body, id, "AxisA", "Local Axis A", &j.local_axis_a, true);
            for axis in &AXES[..3] { form.button(tree, body, &format!("Btn_Pj3dAxisPreset_{axis}"), &format!("+{axis}"), true); }
            vector(tree, form, body, id, "AxisB", "Connected Axis B", &geometry.filter(|_| joint.auto()).map_or(j.local_axis_b, |g| g.local_axis_b), !joint.auto());
            form.button(tree, body, "Btn_Pj3dAlignAxisB", "Align B→A", !joint.auto() && geometry.is_some_and(|g| g.world_axis_b.is_some()));
            if let Some(g) = geometry {
                let axis = g.world_axis_a;
                let skew = g.world_axis_b.map_or(String::new(), |b| format!(" · Skew {:.1}°", axis.dot(b).clamp(-1.0, 1.0).acos().to_degrees()));
                form.message(tree, body, "Lbl_Pj3dWorldAxis", &format!("World Slide Axis ({:.3}, {:.3}, {:.3}){skew}", axis.x, axis.y, axis.z), pk::MUTED);
            }
            vector(tree, form, body, id, "RefAngle", "Reference Twist (°)", &[j.reference_angle_deg], true);
            form.toggle(tree, body, "Chk_Pj3dUseLimits", "Use Limits", j.use_limits, true);
            if j.use_limits {
                vector(tree, form, body, id, "LimitMin", "Min Distance (m)", &[j.limits.min_distance], true);
                vector(tree, form, body, id, "LimitMax", "Max Distance (m)", &[j.limits.max_distance], true);
                if j.limits.min_distance > j.limits.max_distance {
                    form.message(tree, body, "Lbl_Pj3dBadLimits", "Min > Max: runtime clamps Max to Min", pk::WARN);
                    form.button(tree, body, "Btn_Pj3dSwapLimits", "Swap Min/Max", true);
                }
            }
            form.toggle(tree, body, "Chk_Pj3dUseMotor", "Use Motor", j.use_motor, true);
            if j.use_motor {
                vector(tree, form, body, id, "MotorSpeed", "Target Speed (m/s)", &[j.motor.target_speed], true);
                vector(tree, form, body, id, "MotorForce", "Max Force (N)", &[j.motor.max_force], true);
                if j.motor.max_force <= 0.0 { form.message(tree, body, "Lbl_Pj3dNoForce", "0 N: motor exerts zero force", pk::MUTED); }
            }
        }
        Joint::Configurable(j) => configurable::build(tree, form, body, id, j, geometry),
    }
}

pub(super) fn telemetry_line(
    world: &World,
    entity: Entity,
    kind: JointKind3D,
    geometry: Option<EffectiveJointGizmo3D>,
) -> (&'static str, String) {
    let physics = world.get_resource::<PhysicsWorld3D>();
    let active = geometry.is_some_and(|g| g.active);
    let mut line = if active { "Active".to_owned() } else { "Paused".to_owned() };
    let label_id = match kind {
        JointKind3D::Fixed => "Lbl_J3dFixedTelemetry",
        JointKind3D::Hinge => {
            if let Some(angle) = physics.and_then(|phys| phys.hinge_angle_deg(entity)) {
                let speed = physics.and_then(|phys| phys.hinge_angular_speed_deg(entity)).unwrap_or(0.0);
                let limit = geometry.and_then(|g| g.limits).map_or("", |limits| {
                    if (angle - limits.min_angle_deg).abs() <= 1.0 { " [AT MIN LIMIT]" }
                    else if (angle - limits.max_angle_deg).abs() <= 1.0 { " [AT MAX LIMIT]" }
                    else { "" }
                });
                line.push_str(&format!(" · Angle: {angle:.1}° · ω: {speed:.1}°/s{limit}"));
            }
            "Lbl_J3dTelemetry"
        }
        JointKind3D::Distance => {
            if let Some(dist) = physics.and_then(|phys| phys.joint_distance(entity, kind)) {
                line.push_str(&format!(" · Distance: {dist:.3} m"));
            }
            "Lbl_J3dDistanceTelemetry"
        }
        JointKind3D::Spring => {
            if let Some(dist) = physics.and_then(|phys| phys.joint_distance(entity, kind)) {
                line.push_str(&format!(" · Distance: {dist:.3} m"));
            }
            "Lbl_J3dSpringTelemetry"
        }
        JointKind3D::Prismatic => {
            if let Some(pos) = physics.and_then(|phys| phys.prismatic_position(entity)) {
                let speed = physics.and_then(|phys| phys.prismatic_speed(entity)).unwrap_or(0.0);
                let limit = geometry.and_then(|g| g.linear_limits).map_or("", |limits| {
                    if (pos - limits.min_distance).abs() <= 0.01 { " [AT MIN LIMIT]" }
                    else if (pos - limits.max_distance).abs() <= 0.01 { " [AT MAX LIMIT]" }
                    else { "" }
                });
                line.push_str(&format!(" · Pos: {pos:.3} m · v: {speed:.3} m/s{limit}"));
            }
            "Lbl_J3dPrismaticTelemetry"
        }
        JointKind3D::Configurable => return configurable::telemetry_line(world, entity, geometry),
    };
    (label_id, line)
}

pub(super) fn vector(
    tree: &mut UiTree,
    form: &Form<'_>,
    parent: UiNodeId,
    prefix: &str,
    field: &str,
    title: &str,
    values: &[f32],
    enabled: bool,
) {
    let id = format!("Input_{prefix}{field}");
    let mut row = form.row(tree, parent, &id, title, values.len() > 1 && form.width < 220.0);
    for (i, value) in values.iter().enumerate() {
        let id = if values.len() == 1 { id.clone() } else { format!("{id}_{}", AXES[i]) };
        if i > 0 && form.width < 220.0 {
            row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
            tree.add_child(parent, row);
        }
        let state = form.state;
        let editable = enabled && !state.is_playing;
        let focused = editable && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id.as_str());
        let control = crate::insp_widgets::field_box(tree, &id, editable && state.hovered == id);
        if !editable { make_readonly(tree, control); }
        let style = tree.get(control).unwrap().style;
        if focused || !value.is_finite() {
            tree.set_style(control, UiStyle { border_color: if focused && state.physics_3d_ui.joints.error.is_none() { pk::PINK } else { pk::ERR }, ..style });
        }
        if values.len() > 1 {
            let axis = kit::text(tree, format!("{id}::axis"), AXES[i], 10.0, pk::MUTED, FontKind::Sans, Some(10.0));
            tree.add_child(control, axis);
        }
        let text = if focused {
            tree.spawn(
                format!("{id}::draft"),
                WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 11.0, ..Default::default() },
            )
        } else {
            kit::text_grow(tree, format!("{id}::value"), &value.to_string(), 11.0, pk::HI, FontKind::Sans)
        };
        tree.add_child(control, text);
        tree.add_child(row, control);
    }
    if form.state.numeric_field.as_deref().is_some_and(|focus| focus.starts_with(&id))
        && let Some(error) = form.state.physics_3d_ui.joints.error
    {
        form.message(tree, parent, &format!("{id}::error"), error, pk::ERR);
    }
}

pub(super) fn euler(q: [f32; 4]) -> [f32; 3] {
    let q = Quat::from_array(q);
    let (x, y, z) = if q.is_finite() && q.length_squared() > 1e-12 { q.normalize().to_euler(EulerRot::XYZ) } else { (0.0, 0.0, 0.0) };
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

pub(super) fn axis_field(field: &str) -> (&str, usize) {
    field.rsplit_once('_').and_then(|(f, axis)| AXES.iter().position(|&x| x == axis).map(|i| (f, i))).unwrap_or((field, 0))
}

pub(super) fn number(joint: &mut Joint, field: &str, change: Option<f32>) -> Option<f32> {
    let (base, axis) = axis_field(field);
    let value = match base {
        "AnchorA" if axis < 3 => &mut joint_field_mut!(joint, local_anchor_a)[axis],
        "AnchorB" if axis < 3 && !joint.auto() => &mut joint_field_mut!(joint, local_anchor_b)[axis],
        _ => match joint {
            Joint::Fixed(j) if !j.auto_configure_connected_anchor && base == "RefQuat" => &mut j.reference_rotation[axis],
            Joint::Fixed(j) if !j.auto_configure_connected_anchor && base == "RefEuler" && axis < 3 => {
                let mut values = euler(j.reference_rotation);
                let prior = values[axis];
                if let Some(value) = change {
                    values[axis] = value;
                    let [x, y, z] = values.map(f32::to_radians);
                    j.reference_rotation = Quat::from_euler(EulerRot::XYZ, x, y, z).to_array();
                }
                return Some(prior);
            }
            Joint::Hinge(j) => match base {
                "AxisA" if axis < 3 => &mut j.local_axis_a[axis],
                "AxisB" if axis < 3 && !j.auto_configure_connected_anchor => &mut j.local_axis_b[axis],
                "RefAngle" => &mut j.reference_angle_deg,
                "LimitMin" if j.use_limits => &mut j.limits.min_angle_deg,
                "LimitMax" if j.use_limits => &mut j.limits.max_angle_deg,
                "MotorSpeed" if j.use_motor => &mut j.motor.target_speed_deg,
                "MotorTorque" if j.use_motor => &mut j.motor.max_torque,
                _ => return None,
            },
            Joint::Distance(j) => match base {
                "Distance" if !j.auto_configure_distance => &mut j.distance,
                _ => return None,
            },
            Joint::Spring(j) => match base {
                "RestLen" if !j.auto_configure_distance => &mut j.rest_length,
                "Stiffness" => &mut j.stiffness,
                "Damping" => &mut j.damping,
                _ => return None,
            },
            Joint::Prismatic(j) => match base {
                "AxisA" if axis < 3 => &mut j.local_axis_a[axis],
                "AxisB" if axis < 3 && !j.auto_configure_connected_anchor => &mut j.local_axis_b[axis],
                "RefAngle" => &mut j.reference_angle_deg,
                "LimitMin" if j.use_limits => &mut j.limits.min_distance,
                "LimitMax" if j.use_limits => &mut j.limits.max_distance,
                "MotorSpeed" if j.use_motor => &mut j.motor.target_speed,
                "MotorForce" if j.use_motor => &mut j.motor.max_force,
                _ => return None,
            },
            Joint::Configurable(j) => return configurable::number(j, field, change),
            _ => return None,
        },
    };
    let old = *value;
    if let Some(change) = change {
        *value = if base == "RefAngle" { me_physics::wrap_joint_angle_3d(change.to_radians()).to_degrees() } else { change };
    }
    Some(old)
}

pub(super) fn validate_field(kind: JointKind3D, field: &str, value: Option<f32>) -> Option<&'static str> {
    match (field, value) {
        (_, None) => Some("Enter a finite number"),
        ("MotorTorque", Some(v)) if v < 0.0 => Some("Max Torque must be ≥ 0 N·m"),
        ("MotorForce", Some(v)) if v < 0.0 => Some("Max Force must be ≥ 0 N"),
        ("Distance", Some(v)) if v < 0.0 => Some("Distance must be ≥ 0 m"),
        ("RestLen", Some(v)) if v < 0.0 => Some("Rest Length must be ≥ 0 m"),
        ("Stiffness", Some(v)) if v < 0.0 => Some("Stiffness must be ≥ 0"),
        ("Damping", Some(v)) if v < 0.0 => Some("Damping must be ≥ 0"),
        ("LimitMin" | "LimitMax", Some(v)) if kind == JointKind3D::Hinge && !(-180.0..=180.0).contains(&v) => {
            Some("Enter an angle from -180° to 180°")
        }
        _ => None,
    }
}

pub(super) fn kind_command(next: &mut Joint, world: &World, entity: Entity, kind: JointKind3D, field: &str) -> bool {
    match next {
        Joint::Hinge(j) => match field {
            "UseLimits" => j.use_limits ^= true,
            "UseMotor" => j.use_motor ^= true,
            "SwapLimits" => std::mem::swap(&mut j.limits.min_angle_deg, &mut j.limits.max_angle_deg),
            "AxisPreset_X" => j.local_axis_a = [1.0, 0.0, 0.0],
            "AxisPreset_Y" => j.local_axis_a = [0.0, 1.0, 0.0],
            "AxisPreset_Z" => j.local_axis_a = [0.0, 0.0, 1.0],
            _ => return false,
        },
        Joint::Distance(j) => match field {
            "AutoDist" => {
                if j.auto_configure_distance
                    && let Some(dist) = effective_joint_gizmo_3d(world, entity, kind).and_then(|g| g.target_distance)
                {
                    j.distance = dist;
                }
                j.auto_configure_distance ^= true;
            }
            "MaxOnly" => j.max_distance_only ^= true,
            _ => return false,
        },
        Joint::Spring(j) => match field {
            "AutoDist" => {
                if j.auto_configure_distance
                    && let Some(dist) = effective_joint_gizmo_3d(world, entity, kind).and_then(|g| g.target_distance)
                {
                    j.rest_length = dist;
                }
                j.auto_configure_distance ^= true;
            }
            "SpringModel" => {
                j.spring_model = match j.spring_model {
                    JointSpringModel::ForceBased => JointSpringModel::AccelerationBased,
                    JointSpringModel::AccelerationBased => JointSpringModel::ForceBased,
                };
            }
            _ => return false,
        },
        Joint::Prismatic(j) => match field {
            "UseLimits" => j.use_limits ^= true,
            "UseMotor" => j.use_motor ^= true,
            "SwapLimits" => std::mem::swap(&mut j.limits.min_distance, &mut j.limits.max_distance),
            "AxisPreset_X" => j.local_axis_a = [1.0, 0.0, 0.0],
            "AxisPreset_Y" => j.local_axis_a = [0.0, 1.0, 0.0],
            "AxisPreset_Z" => j.local_axis_a = [0.0, 0.0, 1.0],
            _ => return false,
        },
        Joint::Configurable(j) => return configurable::command(j, field),
        Joint::Fixed(_) => return false,
    }
    true
}
