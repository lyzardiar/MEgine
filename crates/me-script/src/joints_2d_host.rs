//! Validated QuickJS writes for fixed and hinge joints.

use crate::{joints_3d_host::entity_ref_with_message, physics_3d::entity_world_matches, runtime_api::{ScriptRuntimeCommand, joint_number}};
use me_ecs::Entity;
use rquickjs::{Ctx, Exception, Value};

pub(crate) fn is_write(op: &str) -> bool {
    matches!(op, "setFixedJoint2DEnabled" | "setFixedJoint2DConnectedBody" | "setFixedJoint2DCollideConnected"
        | "setHingeJoint2DEnabled" | "setHingeJoint2DConnectedBody" | "setHingeJoint2DCollideConnected"
        | "setHingeJoint2DLimits" | "setHingeJoint2DMotor")
}

pub(crate) fn target(ctx: &Ctx<'_>, value: Value<'_>, default: Option<Entity>) -> rquickjs::Result<Option<Entity>> {
    if value.is_undefined() { return Ok(default); }
    if value.is_null() { return Ok(None); }
    entity(ctx, value).map(Some)
}

fn entity(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<Entity> {
    if !entity_world_matches(&value)? { return Err(Exception::throw_range(ctx, "2D joint entity belongs to another world")); }
    entity_ref_with_message(ctx, value, "invalid 2D joint entity reference")
}

pub(crate) fn parse_write<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>, owner: Option<Entity>, stable_id: impl Fn(Entity) -> Option<u64>) -> rquickjs::Result<ScriptRuntimeCommand> {
    use ScriptRuntimeCommand::*;
    let boolean = |value: Value| value.as_bool().ok_or_else(|| Exception::throw_range(ctx, "expected a boolean 2D joint flag"));
    Ok(match op {
        "setFixedJoint2DEnabled" => FixedJointEnabled(boolean(value)?),
        "setHingeJoint2DEnabled" => HingeJointEnabled(boolean(value)?),
        "setFixedJoint2DCollideConnected" | "setHingeJoint2DCollideConnected" =>
            JointCollision2D { fixed: op.starts_with("setFixed"), collide: boolean(value)? },
        "setFixedJoint2DConnectedBody" | "setHingeJoint2DConnectedBody" => {
            let body = if value.is_null() { None } else {
                let body = entity(ctx, value)?;
                if Some(body) == owner { return Err(Exception::throw_range(ctx, "self-connected 2D joint")); }
                let id = stable_id(body).ok_or_else(|| Exception::throw_range(ctx, "2D joint body must be a live entity in the joint's scene"))?;
                Some((body, id))
            };
            JointBody2D { fixed: op.starts_with("setFixed"), body }
        }
        "setHingeJoint2DLimits" => {
            let settings = value.as_object().ok_or_else(|| Exception::throw_range(ctx, "expected 2D hinge limits"))?;
            let enabled = boolean(settings.get("enabled")?)?;
            let min = joint_number(ctx, settings, "minDeg", "expected a finite minimum hinge angle")?;
            let max = joint_number(ctx, settings, "maxDeg", "expected a finite maximum hinge angle")?;
            if min > max { return Err(Exception::throw_range(ctx, "2D hinge limits require minDeg <= maxDeg")); }
            HingeJointLimits { enabled, min_deg: min as f32, max_deg: max as f32 }
        }
        "setHingeJoint2DMotor" => {
            let settings = value.as_object().ok_or_else(|| Exception::throw_range(ctx, "expected 2D hinge motor settings"))?;
            let enabled = boolean(settings.get("enabled")?)?;
            let speed = joint_number(ctx, settings, "speedDeg", "expected a finite hinge motor speed")?;
            let torque = joint_number(ctx, settings, "maxTorque", "expected a finite hinge motor torque")?;
            if torque < 0.0 { return Err(Exception::throw_range(ctx, "2D hinge motor torque must be nonnegative")); }
            HingeJointMotor { enabled, speed_deg: speed as f32, max_torque: torque as f32 }
        }
        _ => unreachable!("only 2D joint setters are dispatched here"),
    })
}
