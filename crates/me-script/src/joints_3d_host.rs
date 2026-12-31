//! Native QuickJS values and validated, staged 3D joint commands.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, entity_object};
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, Object, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptJoint3DState {
    pub enabled: bool,
    pub connected_entity: Option<Entity>,
    pub collide_connected: bool,
    pub auto_configure: bool,
    pub local_anchor_a: [f32; 3],
    pub local_anchor_b: [f32; 3],
    pub is_active: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptJoint3DState {
    fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("enabled", self.enabled)?;
        let connected = self.connected_entity.map(|entity| entity_object(ctx, entity).map(Object::into_value)).transpose()?;
        object.set("connectedEntity", connected.unwrap_or_else(|| Value::new_null(ctx.clone())))?;
        object.set("collideConnected", self.collide_connected)?;
        object.set("autoConfigureConnectedAnchor", self.auto_configure)?;
        object.set("localAnchorA", array(ctx, self.local_anchor_a)?)?;
        object.set("localAnchorB", array(ctx, self.local_anchor_b)?)?;
        object.set("isActive", self.is_active)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptFixedJoint3D {
    pub joint: ScriptJoint3DState,
    pub reference_rotation: [f32; 4],
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptFixedJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("referenceRotation", array(ctx, self.reference_rotation)?)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptHingeJoint3D {
    pub joint: ScriptJoint3DState,
    pub local_axis_a: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub min_angle_deg: f32,
    pub max_angle_deg: f32,
    pub use_motor: bool,
    pub motor_speed_deg: f32,
    pub max_torque: f32,
    pub current_angle_deg: Option<f32>,
    pub current_speed_deg: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptHingeJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("localAxisA", array(ctx, self.local_axis_a)?)?;
        object.set("localAxisB", array(ctx, self.local_axis_b)?)?;
        object.set("referenceAngleDeg", self.reference_angle_deg)?;
        object.set("useLimits", self.use_limits)?;
        object.set("minAngleDeg", self.min_angle_deg)?;
        object.set("maxAngleDeg", self.max_angle_deg)?;
        object.set("useMotor", self.use_motor)?;
        object.set("motorSpeedDeg", self.motor_speed_deg)?;
        object.set("maxTorque", self.max_torque)?;
        for (key, value) in [("currentAngleDeg", self.current_angle_deg), ("currentSpeedDeg", self.current_speed_deg)] {
            match value {
                Some(value) => object.set(key, value)?,
                None => object.set(key, Value::new_null(ctx.clone()))?,
            }
        }
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptJoint3DCommand {
    FixedEnabled(bool),
    FixedBody(Option<(Entity, u64)>),
    FixedCollideConnected(bool),
    HingeEnabled(bool),
    HingeBody(Option<(Entity, u64)>),
    HingeCollideConnected(bool),
    HingeLimits { enabled: bool, min_deg: f32, max_deg: f32 },
    HingeMotor { enabled: bool, speed_deg: f32, max_torque: f32 },
}

impl ScriptJoint3DCommand {
    pub(crate) fn is_fixed(self) -> bool {
        matches!(self, Self::FixedEnabled(_) | Self::FixedBody(_) | Self::FixedCollideConnected(_))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write(op: &str) -> bool {
    matches!(op, "setFixedJoint3DEnabled" | "setFixedJoint3DConnectedBody" | "setFixedJoint3DCollideConnected"
        | "setHingeJoint3DEnabled" | "setHingeJoint3DConnectedBody" | "setHingeJoint3DCollideConnected"
        | "setHingeJoint3DLimits" | "setHingeJoint3DMotor")
}

#[cfg(not(target_arch = "wasm32"))]
fn boolean(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<bool> {
    value.as_bool().ok_or_else(|| Exception::throw_range(ctx, "expected a boolean 3D joint flag"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn entity_ref(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<Entity> {
    entity_ref_with_message(ctx, value, "invalid 3D joint entity reference")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn entity_ref_with_message(ctx: &Ctx<'_>, value: Value<'_>, message: &str) -> rquickjs::Result<Entity> {
    let invalid = || Exception::throw_range(ctx, message);
    let object = value.as_object().ok_or_else(invalid)?;
    let half = |key| -> rquickjs::Result<u32> {
        let part: Value = object.get(key)?;
        part.as_number().filter(|n| (0.0..=f64::from(u32::MAX)).contains(n) && n.fract() == 0.0)
            .map(|n| n as u32).ok_or_else(invalid)
    };
    Entity::try_from_bits(u64::from(half("lo")?) | u64::from(half("hi")?) << 32).ok_or_else(invalid)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_write<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>, owner: Option<Entity>, stable_id: impl Fn(Entity) -> Option<u64>) -> rquickjs::Result<ScriptJoint3DCommand> {
    use ScriptJoint3DCommand::*;
    let binding = |value: Value| -> rquickjs::Result<Option<(Entity, u64)>> {
        if value.is_null() { return Ok(None); }
        let body = entity_ref(ctx, value)?;
        if Some(body) == owner { return Err(Exception::throw_range(ctx, "self-connected 3D joint")); }
        stable_id(body).map(|id| Some((body, id))).ok_or_else(|| Exception::throw_range(ctx, "3D joint body is not a live scene entity"))
    };
    Ok(match op {
        "setFixedJoint3DEnabled" => FixedEnabled(boolean(ctx, value)?),
        "setFixedJoint3DConnectedBody" => FixedBody(binding(value)?),
        "setFixedJoint3DCollideConnected" => FixedCollideConnected(boolean(ctx, value)?),
        "setHingeJoint3DEnabled" => HingeEnabled(boolean(ctx, value)?),
        "setHingeJoint3DConnectedBody" => HingeBody(binding(value)?),
        "setHingeJoint3DCollideConnected" => HingeCollideConnected(boolean(ctx, value)?),
        "setHingeJoint3DLimits" | "setHingeJoint3DMotor" => {
            let settings = value.as_object().ok_or_else(|| Exception::throw_range(ctx, "expected 3D hinge settings"))?;
            let enabled = boolean(ctx, settings.get("enabled")?)?;
            let number = |key| -> rquickjs::Result<f64> {
                let value: Value = settings.get(key)?;
                value.as_number().filter(|n| n.is_finite() && n.abs() <= f64::from(f32::MAX))
                    .ok_or_else(|| Exception::throw_range(ctx, "expected a finite 3D hinge parameter"))
            };
            if op.ends_with("Limits") {
                let (min, max) = (number("minDeg")?, number("maxDeg")?);
                if min < -180.0 || max > 180.0 || min > max {
                    return Err(Exception::throw_range(ctx, "3D hinge limits must satisfy -180 <= min <= max <= 180"));
                }
                HingeLimits { enabled, min_deg: min as f32, max_deg: max as f32 }
            } else {
                let (speed, torque) = (number("speedDeg")?, number("maxTorque")?);
                if torque < 0.0 { return Err(Exception::throw_range(ctx, "3D hinge torque must be non-negative")); }
                HingeMotor { enabled, speed_deg: speed as f32, max_torque: torque as f32 }
            }
        }
        _ => unreachable!("only 3D joint setters are dispatched here"),
    })
}
