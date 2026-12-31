//! Extended 3D joint snapshot values and validated QuickJS commands.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::array;
use crate::joints_3d_host::{ScriptJoint3DCommand, ScriptJoint3DState};
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, Object, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptJointSpringModel {
    ForceBased,
    AccelerationBased,
}

impl ScriptJointSpringModel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForceBased => "force",
            Self::AccelerationBased => "acceleration",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "force" => Some(Self::ForceBased),
            "acceleration" => Some(Self::AccelerationBased),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptJointMotion3D {
    Locked,
    Limited,
    Free,
}

impl ScriptJointMotion3D {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Limited => "limited",
            Self::Free => "free",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "locked" => Some(Self::Locked),
            "limited" => Some(Self::Limited),
            "free" => Some(Self::Free),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptConfigurableAxis3D {
    LinearX,
    LinearY,
    LinearZ,
    AngularX,
    AngularY,
    AngularZ,
}

impl ScriptConfigurableAxis3D {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LinearX => "x",
            Self::LinearY => "y",
            Self::LinearZ => "z",
            Self::AngularX => "angularX",
            Self::AngularY => "angularY",
            Self::AngularZ => "angularZ",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "x" => Some(Self::LinearX),
            "y" => Some(Self::LinearY),
            "z" => Some(Self::LinearZ),
            "angularX" => Some(Self::AngularX),
            "angularY" => Some(Self::AngularY),
            "angularZ" => Some(Self::AngularZ),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptJointDrive3D {
    pub stiffness: f32,
    pub damping: f32,
    pub max_force: f32,
    pub model: ScriptJointSpringModel,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptJointDrive3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("stiffness", self.stiffness)?;
        object.set("damping", self.damping)?;
        object.set("maxForce", self.max_force)?;
        object.set("model", self.model.as_str())?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptDistanceJoint3D {
    pub joint: ScriptJoint3DState,
    pub auto_configure_distance: bool,
    pub distance: f32,
    pub max_distance_only: bool,
    pub current_distance: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptDistanceJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("autoConfigureDistance", self.auto_configure_distance)?;
        object.set("distance", self.distance)?;
        object.set("maxDistanceOnly", self.max_distance_only)?;
        set_opt_f32(ctx, &object, "currentDistance", self.current_distance)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptSpringJoint3D {
    pub joint: ScriptJoint3DState,
    pub auto_configure_distance: bool,
    pub rest_length: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub spring_model: ScriptJointSpringModel,
    pub current_distance: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptSpringJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("autoConfigureDistance", self.auto_configure_distance)?;
        object.set("restLength", self.rest_length)?;
        object.set("stiffness", self.stiffness)?;
        object.set("damping", self.damping)?;
        object.set("springModel", self.spring_model.as_str())?;
        set_opt_f32(ctx, &object, "currentDistance", self.current_distance)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptPrismaticJoint3D {
    pub joint: ScriptJoint3DState,
    pub local_axis_a: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub min_distance: f32,
    pub max_distance: f32,
    pub use_motor: bool,
    pub motor_speed: f32,
    pub max_force: f32,
    pub current_position: Option<f32>,
    pub current_speed: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptPrismaticJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("localAxisA", array(ctx, self.local_axis_a)?)?;
        object.set("localAxisB", array(ctx, self.local_axis_b)?)?;
        object.set("referenceAngleDeg", self.reference_angle_deg)?;
        object.set("useLimits", self.use_limits)?;
        object.set("minDistance", self.min_distance)?;
        object.set("maxDistance", self.max_distance)?;
        object.set("useMotor", self.use_motor)?;
        object.set("motorSpeed", self.motor_speed)?;
        object.set("maxForce", self.max_force)?;
        set_opt_f32(ctx, &object, "currentPosition", self.current_position)?;
        set_opt_f32(ctx, &object, "currentSpeed", self.current_speed)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptConfigurableJoint3D {
    pub joint: ScriptJoint3DState,
    pub local_axis_a: [f32; 3],
    pub local_secondary_axis_a: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub local_secondary_axis_b: [f32; 3],
    pub x_motion: ScriptJointMotion3D,
    pub y_motion: ScriptJointMotion3D,
    pub z_motion: ScriptJointMotion3D,
    pub angular_x_motion: ScriptJointMotion3D,
    pub angular_y_motion: ScriptJointMotion3D,
    pub angular_z_motion: ScriptJointMotion3D,
    pub linear_limit_x: [f32; 2],
    pub linear_limit_y: [f32; 2],
    pub linear_limit_z: [f32; 2],
    pub angular_limit_x_deg: [f32; 2],
    pub angular_limit_y_deg: [f32; 2],
    pub angular_limit_z_deg: [f32; 2],
    pub target_position: [f32; 3],
    pub target_velocity: [f32; 3],
    pub target_rotation_deg: [f32; 3],
    pub target_angular_velocity_deg: [f32; 3],
    pub x_drive: ScriptJointDrive3D,
    pub y_drive: ScriptJointDrive3D,
    pub z_drive: ScriptJointDrive3D,
    pub angular_x_drive: ScriptJointDrive3D,
    pub angular_y_drive: ScriptJointDrive3D,
    pub angular_z_drive: ScriptJointDrive3D,
    pub limit_stiffness: f32,
    pub limit_damping: f32,
    pub break_force: f32,
    pub break_torque: f32,
    pub current_linear_offset: Option<[f32; 3]>,
    pub current_angular_offset_deg: Option<[f32; 3]>,
    pub current_force: f32,
    pub current_torque: f32,
    pub is_broken: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptConfigurableJoint3D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("localAxisA", array(ctx, self.local_axis_a)?)?;
        object.set("localSecondaryAxisA", array(ctx, self.local_secondary_axis_a)?)?;
        object.set("localAxisB", array(ctx, self.local_axis_b)?)?;
        object.set("localSecondaryAxisB", array(ctx, self.local_secondary_axis_b)?)?;
        object.set("xMotion", self.x_motion.as_str())?;
        object.set("yMotion", self.y_motion.as_str())?;
        object.set("zMotion", self.z_motion.as_str())?;
        object.set("angularXMotion", self.angular_x_motion.as_str())?;
        object.set("angularYMotion", self.angular_y_motion.as_str())?;
        object.set("angularZMotion", self.angular_z_motion.as_str())?;
        object.set("linearLimitX", array(ctx, self.linear_limit_x)?)?;
        object.set("linearLimitY", array(ctx, self.linear_limit_y)?)?;
        object.set("linearLimitZ", array(ctx, self.linear_limit_z)?)?;
        object.set("angularLimitXDeg", array(ctx, self.angular_limit_x_deg)?)?;
        object.set("angularLimitYDeg", array(ctx, self.angular_limit_y_deg)?)?;
        object.set("angularLimitZDeg", array(ctx, self.angular_limit_z_deg)?)?;
        object.set("targetPosition", array(ctx, self.target_position)?)?;
        object.set("targetVelocity", array(ctx, self.target_velocity)?)?;
        object.set("targetRotationDeg", array(ctx, self.target_rotation_deg)?)?;
        object.set("targetAngularVelocityDeg", array(ctx, self.target_angular_velocity_deg)?)?;
        object.set("xDrive", self.x_drive.to_js(ctx)?)?;
        object.set("yDrive", self.y_drive.to_js(ctx)?)?;
        object.set("zDrive", self.z_drive.to_js(ctx)?)?;
        object.set("angularXDrive", self.angular_x_drive.to_js(ctx)?)?;
        object.set("angularYDrive", self.angular_y_drive.to_js(ctx)?)?;
        object.set("angularZDrive", self.angular_z_drive.to_js(ctx)?)?;
        object.set("limitStiffness", self.limit_stiffness)?;
        object.set("limitDamping", self.limit_damping)?;
        object.set("breakForce", self.break_force)?;
        object.set("breakTorque", self.break_torque)?;
        for (key, value) in [
            ("currentLinearOffset", self.current_linear_offset),
            ("currentAngularOffsetDeg", self.current_angular_offset_deg),
        ] {
            match value {
                Some(vec) => object.set(key, array(ctx, vec)?)?,
                None => object.set(key, Value::new_null(ctx.clone()))?,
            }
        }
        object.set("currentForce", self.current_force)?;
        object.set("currentTorque", self.current_torque)?;
        object.set("isBroken", self.is_broken)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptJoint3DKind {
    Fixed,
    Hinge,
    Distance,
    Spring,
    Prismatic,
    Configurable,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn set_opt_f32<'js>(ctx: &Ctx<'js>, object: &Object<'js>, key: &str, value: Option<f32>) -> rquickjs::Result<()> {
    match value {
        Some(v) => object.set(key, v),
        None => object.set(key, Value::new_null(ctx.clone())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write_extended(op: &str) -> bool {
    matches!(
        op,
        "setDistanceJoint3DEnabled"
            | "setDistanceJoint3DConnectedBody"
            | "setDistanceJoint3DCollideConnected"
            | "setDistanceJoint3DSettings"
            | "setSpringJoint3DEnabled"
            | "setSpringJoint3DConnectedBody"
            | "setSpringJoint3DCollideConnected"
            | "setSpringJoint3DSettings"
            | "setPrismaticJoint3DEnabled"
            | "setPrismaticJoint3DConnectedBody"
            | "setPrismaticJoint3DCollideConnected"
            | "setPrismaticJoint3DLimits"
            | "setPrismaticJoint3DMotor"
            | "setConfigurableJoint3DEnabled"
            | "setConfigurableJoint3DConnectedBody"
            | "setConfigurableJoint3DCollideConnected"
            | "setConfigurableJoint3DMotion"
            | "setConfigurableJoint3DLimits"
            | "setConfigurableJoint3DDrive"
            | "setConfigurableJoint3DTarget"
            | "setConfigurableJoint3DBreak"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_f64<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, key: &str, label: &str) -> rquickjs::Result<f64> {
    let value: Value = obj.get(key)?;
    value
        .as_number()
        .filter(|n| n.is_finite() && n.abs() <= f64::from(f32::MAX))
        .ok_or_else(|| Exception::throw_range(ctx, label))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_number<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, key: &str, label: &str) -> rquickjs::Result<f32> {
    parse_f64(ctx, obj, key, label).map(|n| n as f32)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_non_neg<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, key: &str, label: &str) -> rquickjs::Result<f32> {
    let value = parse_f64(ctx, obj, key, label)?;
    if value < 0.0 {
        return Err(Exception::throw_range(ctx, label));
    }
    let out = value as f32;
    Ok(if out == 0.0 { 0.0 } else { out })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_opt_bool<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, key: &str, label: &str) -> rquickjs::Result<Option<bool>> {
    let value: Value = obj.get(key)?;
    if value.is_undefined() {
        return Ok(None);
    }
    value.as_bool().map(Some).ok_or_else(|| Exception::throw_range(ctx, label))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_opt_spring_model<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, key: &str) -> rquickjs::Result<Option<ScriptJointSpringModel>> {
    let value: Value = obj.get(key)?;
    if value.is_undefined() {
        return Ok(None);
    }
    let text = value.as_string().and_then(|s| s.to_string().ok())
        .ok_or_else(|| Exception::throw_range(ctx, "expected spring model string ('force' or 'acceleration')"))?;
    ScriptJointSpringModel::parse(&text)
        .map(Some)
        .ok_or_else(|| Exception::throw_range(ctx, "spring model must be 'force' or 'acceleration'"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_write_extended<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    value: Value<'js>,
    binding: impl FnOnce(Value<'js>) -> rquickjs::Result<Option<(Entity, u64)>>,
) -> rquickjs::Result<ScriptJoint3DCommand> {
    use ScriptJoint3DCommand::*;
    let flag = |v: Value| v.as_bool().ok_or_else(|| Exception::throw_range(ctx, "expected a boolean 3D joint flag"));
    let obj = |v: Value<'js>, label: &str| v.into_object().ok_or_else(|| Exception::throw_range(ctx, label));
    Ok(match op {
        "setDistanceJoint3DEnabled" => DistanceEnabled(flag(value)?),
        "setDistanceJoint3DConnectedBody" => DistanceBody(binding(value)?),
        "setDistanceJoint3DCollideConnected" => DistanceCollideConnected(flag(value)?),
        "setDistanceJoint3DSettings" => {
            let s = obj(value, "expected 3D distance joint settings")?;
            let auto_configure_distance = parse_opt_bool(ctx, &s, "autoConfigureDistance", "expected boolean autoConfigureDistance")?;
            let distance = parse_non_neg(ctx, &s, "distance", "3D distance must be finite and non-negative")?;
            let max_distance_only = flag(s.get("maxDistanceOnly")?)?;
            DistanceSettings { auto_configure_distance, distance, max_distance_only }
        }
        "setSpringJoint3DEnabled" => SpringEnabled(flag(value)?),
        "setSpringJoint3DConnectedBody" => SpringBody(binding(value)?),
        "setSpringJoint3DCollideConnected" => SpringCollideConnected(flag(value)?),
        "setSpringJoint3DSettings" => {
            let s = obj(value, "expected 3D spring joint settings")?;
            let auto_configure_distance = parse_opt_bool(ctx, &s, "autoConfigureDistance", "expected boolean autoConfigureDistance")?;
            let rest_length = parse_non_neg(ctx, &s, "restLength", "3D spring restLength must be finite and non-negative")?;
            let stiffness = parse_non_neg(ctx, &s, "stiffness", "3D spring stiffness must be finite and non-negative")?;
            let damping = parse_non_neg(ctx, &s, "damping", "3D spring damping must be finite and non-negative")?;
            let spring_model = parse_opt_spring_model(ctx, &s, "springModel")?;
            SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model }
        }
        "setPrismaticJoint3DEnabled" => PrismaticEnabled(flag(value)?),
        "setPrismaticJoint3DConnectedBody" => PrismaticBody(binding(value)?),
        "setPrismaticJoint3DCollideConnected" => PrismaticCollideConnected(flag(value)?),
        "setPrismaticJoint3DLimits" => {
            let s = obj(value, "expected 3D prismatic limits")?;
            let enabled = flag(s.get("enabled")?)?;
            let min_distance = parse_f64(ctx, &s, "minDistance", "expected finite minDistance")?;
            let max_distance = parse_f64(ctx, &s, "maxDistance", "expected finite maxDistance")?;
            if min_distance > max_distance {
                return Err(Exception::throw_range(ctx, "3D prismatic limits require minDistance <= maxDistance"));
            }
            PrismaticLimits { enabled, min_distance: min_distance as f32, max_distance: max_distance as f32 }
        }
        "setPrismaticJoint3DMotor" => {
            let s = obj(value, "expected 3D prismatic motor settings")?;
            let enabled = flag(s.get("enabled")?)?;
            let speed = parse_number(ctx, &s, "speed", "expected finite prismatic motor speed")?;
            let max_force = parse_non_neg(ctx, &s, "maxForce", "3D prismatic maxForce must be finite and non-negative")?;
            PrismaticMotor { enabled, speed, max_force }
        }
        "setConfigurableJoint3DEnabled" => ConfigurableEnabled(flag(value)?),
        "setConfigurableJoint3DConnectedBody" => ConfigurableBody(binding(value)?),
        "setConfigurableJoint3DCollideConnected" => ConfigurableCollideConnected(flag(value)?),
        "setConfigurableJoint3DMotion" => {
            let s = obj(value, "expected 3D configurable motion settings")?;
            let motion = |key| -> rquickjs::Result<Option<ScriptJointMotion3D>> {
                let v: Value = s.get(key)?;
                if v.is_undefined() { return Ok(None); }
                let text = v.as_string().and_then(|t| t.to_string().ok())
                    .ok_or_else(|| Exception::throw_range(ctx, "expected motion string ('locked', 'limited', or 'free')"))?;
                ScriptJointMotion3D::parse(&text)
                    .map(Some)
                    .ok_or_else(|| Exception::throw_range(ctx, "motion must be 'locked', 'limited', or 'free'"))
            };
            ConfigurableMotion {
                x: motion("x")?, y: motion("y")?, z: motion("z")?,
                angular_x: motion("angularX")?, angular_y: motion("angularY")?, angular_z: motion("angularZ")?,
            }
        }
        "setConfigurableJoint3DLimits" => {
            let s = obj(value, "expected 3D configurable limits")?;
            let pair = |key, angular: bool| -> rquickjs::Result<Option<[f32; 2]>> {
                let v: Value = s.get(key)?;
                if v.is_undefined() { return Ok(None); }
                let err = || Exception::throw_range(ctx, "expected finite [min, max] limit pair");
                let arr = v.into_array().ok_or_else(err)?;
                if arr.len() != 2 { return Err(err()); }
                let num = |i| -> rquickjs::Result<f64> {
                    arr.get::<Value>(i)?.as_number()
                        .filter(|n| n.is_finite() && n.abs() <= f64::from(f32::MAX))
                        .ok_or_else(err)
                };
                let (min, max) = (num(0)?, num(1)?);
                if min > max {
                    return Err(Exception::throw_range(ctx, "configurable joint limits require min <= max"));
                }
                if angular && (!(-180.0..=180.0).contains(&min) || !(-180.0..=180.0).contains(&max)) {
                    return Err(Exception::throw_range(ctx, "configurable joint angular limits must be within -180..=180"));
                }
                Ok(Some([min as f32, max as f32]))
            };
            ConfigurableLimits {
                linear_x: pair("linearX", false)?, linear_y: pair("linearY", false)?, linear_z: pair("linearZ", false)?,
                angular_x_deg: pair("angularXDeg", true)?, angular_y_deg: pair("angularYDeg", true)?, angular_z_deg: pair("angularZDeg", true)?,
            }
        }
        "setConfigurableJoint3DDrive" => {
            let s = obj(value, "expected 3D configurable drive settings")?;
            let axis_val: Value = s.get("axis")?;
            let axis_str = axis_val.as_string().and_then(|t| t.to_string().ok())
                .ok_or_else(|| Exception::throw_range(ctx, "expected configurable drive axis string"))?;
            let axis = ScriptConfigurableAxis3D::parse(&axis_str)
                .ok_or_else(|| Exception::throw_range(ctx, "invalid configurable drive axis"))?;
            let stiffness = parse_non_neg(ctx, &s, "stiffness", "drive stiffness must be finite and non-negative")?;
            let damping = parse_non_neg(ctx, &s, "damping", "drive damping must be finite and non-negative")?;
            let max_force = parse_non_neg(ctx, &s, "maxForce", "drive maxForce must be finite and non-negative")?;
            let model_val: Value = s.get("model")?;
            let model_str = model_val.as_string().and_then(|t| t.to_string().ok())
                .ok_or_else(|| Exception::throw_range(ctx, "expected drive model ('force' or 'acceleration')"))?;
            let model = ScriptJointSpringModel::parse(&model_str)
                .ok_or_else(|| Exception::throw_range(ctx, "drive model must be 'force' or 'acceleration'"))?;
            ConfigurableDrive { axis, drive: ScriptJointDrive3D { stiffness, damping, max_force, model } }
        }
        "setConfigurableJoint3DTarget" => {
            let s = obj(value, "expected 3D configurable target settings")?;
            let opt_vec3 = |key| -> rquickjs::Result<Option<[f32; 3]>> {
                let v: Value = s.get(key)?;
                if v.is_undefined() { return Ok(None); }
                crate::host_api::finite_vector::<3>(ctx, v, "expected finite 3D vector target")
                    .map(Some)
                    .map_err(|_| Exception::throw_range(ctx, "expected finite 3D vector target"))
            };
            ConfigurableTarget {
                position: opt_vec3("position")?,
                velocity: opt_vec3("velocity")?,
                rotation_deg: opt_vec3("rotationDeg")?,
                angular_velocity_deg: opt_vec3("angularVelocityDeg")?,
            }
        }
        "setConfigurableJoint3DBreak" => {
            let s = obj(value, "expected 3D configurable break settings")?;
            let break_force = parse_non_neg(ctx, &s, "breakForce", "breakForce must be finite and non-negative")?;
            let break_torque = parse_non_neg(ctx, &s, "breakTorque", "breakTorque must be finite and non-negative")?;
            ConfigurableBreak { break_force, break_torque }
        }
        _ => unreachable!("only extended 3D joint setters are dispatched here"),
    })
}
