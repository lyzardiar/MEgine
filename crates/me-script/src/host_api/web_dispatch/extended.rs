//! Browser (`wasm32`) serialization for extended joints, 3D animator state, and IK weight writes.

use crate::animator_state_3d::{validate_ik_weight, validate_rig_constraint_index};
use crate::host_api::staging::EntitySnapshot;
use crate::joints_3d_host::ScriptJoint3DState;
use crate::runtime_api::ScriptRuntimeCommand;
use crate::web_value::*;
use js_sys::Array;
use wasm_bindgen::JsValue;

fn joint_3d_state(state: ScriptJoint3DState) -> JsResult<JsValue> {
    object([
        ("enabled", state.enabled.into()),
        ("connectedEntity", optional_entity(state.connected_entity)),
        ("collideConnected", state.collide_connected.into()),
        ("autoConfigureConnectedAnchor", state.auto_configure.into()),
        ("localAnchorA", array(state.local_anchor_a)),
        ("localAnchorB", array(state.local_anchor_b)),
        ("isActive", state.is_active.into()),
    ])
}

pub(super) fn read(op: &str, state: Option<&EntitySnapshot>) -> Option<JsResult<JsValue>> {
    Some(match op {
        "getDistanceJoint2D" => (|| {
            let Some(j) = state.and_then(|e| e.distance_joint_2d.as_deref()) else { return Ok(JsValue::NULL); };
            object([
                ("enabled", j.enabled.into()), ("connectedEntity", optional_entity(j.connected_entity)),
                ("collideConnected", j.collide_connected.into()), ("autoConfigureConnectedAnchor", j.auto_configure_connected_anchor.into()),
                ("localAnchorA", array(j.local_anchor_a)), ("localAnchorB", array(j.local_anchor_b)),
                ("autoConfigureDistance", j.auto_configure_distance.into()), ("distance", j.distance.into()),
                ("maxDistanceOnly", j.max_distance_only.into()),
                ("currentDistance", j.current_distance.map_or(JsValue::NULL, Into::into)),
                ("isActive", j.is_active.into()),
            ])
        })(),
        "getSpringJoint2D" => (|| {
            let Some(j) = state.and_then(|e| e.spring_joint_2d.as_deref()) else { return Ok(JsValue::NULL); };
            object([
                ("enabled", j.enabled.into()), ("connectedEntity", optional_entity(j.connected_entity)),
                ("collideConnected", j.collide_connected.into()), ("autoConfigureConnectedAnchor", j.auto_configure_connected_anchor.into()),
                ("localAnchorA", array(j.local_anchor_a)), ("localAnchorB", array(j.local_anchor_b)),
                ("autoConfigureDistance", j.auto_configure_distance.into()), ("restLength", j.rest_length.into()),
                ("stiffness", j.stiffness.into()), ("damping", j.damping.into()),
                ("springModel", j.spring_model.as_str().into()),
                ("currentDistance", j.current_distance.map_or(JsValue::NULL, Into::into)),
                ("isActive", j.is_active.into()),
            ])
        })(),
        "getPrismaticJoint2D" => (|| {
            let Some(j) = state.and_then(|e| e.prismatic_joint_2d.as_deref()) else { return Ok(JsValue::NULL); };
            object([
                ("enabled", j.enabled.into()), ("connectedEntity", optional_entity(j.connected_entity)),
                ("collideConnected", j.collide_connected.into()), ("autoConfigureConnectedAnchor", j.auto_configure_connected_anchor.into()),
                ("localAnchorA", array(j.local_anchor_a)), ("localAnchorB", array(j.local_anchor_b)),
                ("localAxisA", array(j.local_axis_a)), ("localAxisB", array(j.local_axis_b)),
                ("referenceAngleDeg", j.reference_angle_deg.into()), ("useLimits", j.use_limits.into()),
                ("minDistance", j.min_distance.into()), ("maxDistance", j.max_distance.into()),
                ("useMotor", j.use_motor.into()), ("motorSpeed", j.motor_speed.into()), ("maxForce", j.max_force.into()),
                ("currentPosition", j.current_position.map_or(JsValue::NULL, Into::into)),
                ("currentSpeed", j.current_speed.map_or(JsValue::NULL, Into::into)),
                ("isActive", j.is_active.into()),
            ])
        })(),
        "getFixedJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.fixed_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let obj = joint_3d_state(j.joint)?;
            set(&obj, "referenceRotation", array(j.reference_rotation))?;
            Ok(obj)
        })(),
        "getHingeJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.hinge_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let obj = joint_3d_state(j.joint)?;
            for (k, v) in [
                ("localAxisA", array(j.local_axis_a)),
                ("localAxisB", array(j.local_axis_b)),
                ("referenceAngleDeg", j.reference_angle_deg.into()),
                ("useLimits", j.use_limits.into()),
                ("minAngleDeg", j.min_angle_deg.into()),
                ("maxAngleDeg", j.max_angle_deg.into()),
                ("useMotor", j.use_motor.into()),
                ("motorSpeedDeg", j.motor_speed_deg.into()),
                ("maxTorque", j.max_torque.into()),
                ("currentAngleDeg", j.current_angle_deg.map_or(JsValue::NULL, Into::into)),
                ("currentSpeedDeg", j.current_speed_deg.map_or(JsValue::NULL, Into::into)),
            ] { set(&obj, k, v)?; }
            Ok(obj)
        })(),
        "getDistanceJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.distance_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let obj = joint_3d_state(j.joint)?;
            for (k, v) in [
                ("autoConfigureDistance", j.auto_configure_distance.into()),
                ("distance", j.distance.into()),
                ("maxDistanceOnly", j.max_distance_only.into()),
                ("currentDistance", j.current_distance.map_or(JsValue::NULL, Into::into)),
            ] { set(&obj, k, v)?; }
            Ok(obj)
        })(),
        "getSpringJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.spring_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let obj = joint_3d_state(j.joint)?;
            for (k, v) in [
                ("autoConfigureDistance", j.auto_configure_distance.into()),
                ("restLength", j.rest_length.into()),
                ("stiffness", j.stiffness.into()),
                ("damping", j.damping.into()),
                ("springModel", j.spring_model.as_str().into()),
                ("currentDistance", j.current_distance.map_or(JsValue::NULL, Into::into)),
            ] { set(&obj, k, v)?; }
            Ok(obj)
        })(),
        "getPrismaticJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.prismatic_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let obj = joint_3d_state(j.joint)?;
            for (k, v) in [
                ("localAxisA", array(j.local_axis_a)), ("localAxisB", array(j.local_axis_b)),
                ("referenceAngleDeg", j.reference_angle_deg.into()), ("useLimits", j.use_limits.into()),
                ("minDistance", j.min_distance.into()), ("maxDistance", j.max_distance.into()),
                ("useMotor", j.use_motor.into()), ("motorSpeed", j.motor_speed.into()), ("maxForce", j.max_force.into()),
                ("currentPosition", j.current_position.map_or(JsValue::NULL, Into::into)),
                ("currentSpeed", j.current_speed.map_or(JsValue::NULL, Into::into)),
            ] { set(&obj, k, v)?; }
            Ok(obj)
        })(),
        "getConfigurableJoint3D" => (|| {
            let Some(j) = state.and_then(|e| e.configurable_joint_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let drive = |d: crate::ScriptJointDrive3D| object([
                ("stiffness", d.stiffness.into()), ("damping", d.damping.into()),
                ("maxForce", d.max_force.into()), ("model", d.model.as_str().into()),
            ]);
            let obj = joint_3d_state(j.joint)?;
            for (k, v) in [
                ("localAxisA", array(j.local_axis_a)), ("localSecondaryAxisA", array(j.local_secondary_axis_a)),
                ("localAxisB", array(j.local_axis_b)), ("localSecondaryAxisB", array(j.local_secondary_axis_b)),
                ("xMotion", j.x_motion.as_str().into()), ("yMotion", j.y_motion.as_str().into()), ("zMotion", j.z_motion.as_str().into()),
                ("angularXMotion", j.angular_x_motion.as_str().into()), ("angularYMotion", j.angular_y_motion.as_str().into()), ("angularZMotion", j.angular_z_motion.as_str().into()),
                ("linearLimitX", array(j.linear_limit_x)), ("linearLimitY", array(j.linear_limit_y)), ("linearLimitZ", array(j.linear_limit_z)),
                ("angularLimitXDeg", array(j.angular_limit_x_deg)), ("angularLimitYDeg", array(j.angular_limit_y_deg)), ("angularLimitZDeg", array(j.angular_limit_z_deg)),
                ("targetPosition", array(j.target_position)), ("targetVelocity", array(j.target_velocity)),
                ("targetRotationDeg", array(j.target_rotation_deg)), ("targetAngularVelocityDeg", array(j.target_angular_velocity_deg)),
                ("xDrive", drive(j.x_drive)?), ("yDrive", drive(j.y_drive)?), ("zDrive", drive(j.z_drive)?),
                ("angularXDrive", drive(j.angular_x_drive)?), ("angularYDrive", drive(j.angular_y_drive)?), ("angularZDrive", drive(j.angular_z_drive)?),
                ("limitStiffness", j.limit_stiffness.into()), ("limitDamping", j.limit_damping.into()),
                ("breakForce", j.break_force.into()), ("breakTorque", j.break_torque.into()),
                ("currentLinearOffset", j.current_linear_offset.map_or(JsValue::NULL, array)),
                ("currentAngularOffsetDeg", j.current_angular_offset_deg.map_or(JsValue::NULL, array)),
                ("currentForce", j.current_force.into()), ("currentTorque", j.current_torque.into()),
                ("isBroken", j.is_broken.into()),
            ] { set(&obj, k, v)?; }
            Ok(obj)
        })(),
        "getAnimatorState3D" => (|| {
            let Some(anim) = state.and_then(|e| e.animator_state_3d.as_deref()) else { return Ok(JsValue::NULL); };
            let path: Array = anim.sub_state_path.iter().map(|s| JsValue::from_str(s)).collect();
            object([
                ("currentState", anim.current_state.as_str().into()),
                ("stateTime", anim.state_time.into()),
                ("normalizedTime", anim.normalized_time.into()),
                ("subStatePath", path.into()),
            ])
        })(),
        _ => return None,
    })
}

pub(super) fn parse_ik(op: &str, value: &JsValue) -> Option<JsResult<ScriptRuntimeCommand>> {
    match op {
        "setFootIkWeight3D" => Some((|| {
            let weight = value.as_f64().ok_or_else(|| type_error("expected a numeric IK weight"))?;
            let weight = validate_ik_weight(weight)
                .ok_or_else(|| range_error("IK weight must be finite and within [0, 1]"))?;
            Ok(ScriptRuntimeCommand::SetFootIkWeight3D(weight))
        })()),
        "setRigConstraintWeight3D" => Some((|| {
            if !value.is_object() { return Err(range_error("expected { index, weight }")); }
            let index = get(value, "index")?.as_f64().ok_or_else(|| type_error("expected a numeric rig constraint index"))?;
            let index = validate_rig_constraint_index(index)
                .ok_or_else(|| range_error("rig constraint index must be an integer in [0, u32::MAX]"))?;
            let weight = get(value, "weight")?.as_f64().ok_or_else(|| type_error("expected a numeric IK weight"))?;
            let weight = validate_ik_weight(weight)
                .ok_or_else(|| range_error("IK weight must be finite and within [0, 1]"))?;
            Ok(ScriptRuntimeCommand::SetRigConstraintWeight3D { index, weight })
        })()),
        _ => None,
    }
}
