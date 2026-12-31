//! Extended 2D joint snapshot values and validated QuickJS commands.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, entity_object};
use crate::joints_3d_extended::ScriptJointSpringModel;
#[cfg(not(target_arch = "wasm32"))]
use crate::joints_3d_extended::{parse_f64, parse_non_neg, parse_number, parse_opt_bool, parse_opt_spring_model, set_opt_f32};
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, Object, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptDistanceJoint2D {
    pub enabled: bool,
    pub connected_entity: Option<Entity>,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub auto_configure_distance: bool,
    pub distance: f32,
    pub max_distance_only: bool,
    pub current_distance: Option<f32>,
    pub is_active: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptDistanceJoint2D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = base_joint_2d_to_js(
            ctx,
            self.enabled,
            self.connected_entity,
            self.collide_connected,
            self.auto_configure_connected_anchor,
            self.local_anchor_a,
            self.local_anchor_b,
            self.is_active,
        )?;
        object.set("autoConfigureDistance", self.auto_configure_distance)?;
        object.set("distance", self.distance)?;
        object.set("maxDistanceOnly", self.max_distance_only)?;
        set_opt_f32(ctx, &object, "currentDistance", self.current_distance)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptSpringJoint2D {
    pub enabled: bool,
    pub connected_entity: Option<Entity>,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub auto_configure_distance: bool,
    pub rest_length: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub spring_model: ScriptJointSpringModel,
    pub current_distance: Option<f32>,
    pub is_active: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptSpringJoint2D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = base_joint_2d_to_js(
            ctx,
            self.enabled,
            self.connected_entity,
            self.collide_connected,
            self.auto_configure_connected_anchor,
            self.local_anchor_a,
            self.local_anchor_b,
            self.is_active,
        )?;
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
pub struct ScriptPrismaticJoint2D {
    pub enabled: bool,
    pub connected_entity: Option<Entity>,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub local_axis_a: [f32; 2],
    pub local_axis_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub min_distance: f32,
    pub max_distance: f32,
    pub use_motor: bool,
    pub motor_speed: f32,
    pub max_force: f32,
    pub current_position: Option<f32>,
    pub current_speed: Option<f32>,
    pub is_active: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptPrismaticJoint2D {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = base_joint_2d_to_js(
            ctx,
            self.enabled,
            self.connected_entity,
            self.collide_connected,
            self.auto_configure_connected_anchor,
            self.local_anchor_a,
            self.local_anchor_b,
            self.is_active,
        )?;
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

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn base_joint_2d_to_js<'js>(
    ctx: &Ctx<'js>,
    enabled: bool,
    connected_entity: Option<Entity>,
    collide_connected: bool,
    auto_configure_connected_anchor: bool,
    local_anchor_a: [f32; 2],
    local_anchor_b: [f32; 2],
    is_active: bool,
) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    object.set("enabled", enabled)?;
    let connected = connected_entity
        .map(|entity| entity_object(ctx, entity).map(Object::into_value))
        .transpose()?;
    object.set("connectedEntity", connected.unwrap_or_else(|| Value::new_null(ctx.clone())))?;
    object.set("collideConnected", collide_connected)?;
    object.set("autoConfigureConnectedAnchor", auto_configure_connected_anchor)?;
    object.set("localAnchorA", array(ctx, local_anchor_a)?)?;
    object.set("localAnchorB", array(ctx, local_anchor_b)?)?;
    object.set("isActive", is_active)?;
    Ok(object)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptJoint2DExtendedCommand {
    DistanceEnabled(bool),
    DistanceBody(Option<(Entity, u64)>),
    DistanceCollideConnected(bool),
    DistanceSettings {
        auto_configure_distance: Option<bool>,
        distance: f32,
        max_distance_only: bool,
    },
    SpringEnabled(bool),
    SpringBody(Option<(Entity, u64)>),
    SpringCollideConnected(bool),
    SpringSettings {
        auto_configure_distance: Option<bool>,
        rest_length: f32,
        stiffness: f32,
        damping: f32,
        spring_model: Option<ScriptJointSpringModel>,
    },
    PrismaticEnabled(bool),
    PrismaticBody(Option<(Entity, u64)>),
    PrismaticCollideConnected(bool),
    PrismaticLimits {
        enabled: bool,
        min_distance: f32,
        max_distance: f32,
    },
    PrismaticMotor {
        enabled: bool,
        speed: f32,
        max_force: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptJoint2DExtendedKind {
    Distance,
    Spring,
    Prismatic,
}

impl ScriptJoint2DExtendedCommand {
    pub(crate) fn kind(self) -> ScriptJoint2DExtendedKind {
        use ScriptJoint2DExtendedCommand::*;
        match self {
            DistanceEnabled(_) | DistanceBody(_) | DistanceCollideConnected(_) | DistanceSettings { .. } => {
                ScriptJoint2DExtendedKind::Distance
            }
            SpringEnabled(_) | SpringBody(_) | SpringCollideConnected(_) | SpringSettings { .. } => {
                ScriptJoint2DExtendedKind::Spring
            }
            PrismaticEnabled(_) | PrismaticBody(_) | PrismaticCollideConnected(_) | PrismaticLimits { .. } | PrismaticMotor { .. } => {
                ScriptJoint2DExtendedKind::Prismatic
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "setDistanceJoint2DEnabled"
            | "setDistanceJoint2DConnectedBody"
            | "setDistanceJoint2DCollideConnected"
            | "setDistanceJoint2DSettings"
            | "setSpringJoint2DEnabled"
            | "setSpringJoint2DConnectedBody"
            | "setSpringJoint2DCollideConnected"
            | "setSpringJoint2DSettings"
            | "setPrismaticJoint2DEnabled"
            | "setPrismaticJoint2DConnectedBody"
            | "setPrismaticJoint2DCollideConnected"
            | "setPrismaticJoint2DLimits"
            | "setPrismaticJoint2DMotor"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_write<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    value: Value<'js>,
    owner: Option<Entity>,
    stable_id: impl Fn(Entity) -> Option<u64>,
) -> rquickjs::Result<ScriptJoint2DExtendedCommand> {
    use ScriptJoint2DExtendedCommand::*;
    let flag = |v: Value| v.as_bool().ok_or_else(|| Exception::throw_range(ctx, "expected a boolean 2D joint flag"));
    let obj = |v: Value<'js>, label: &str| v.into_object().ok_or_else(|| Exception::throw_range(ctx, label));
    let binding = |value: Value| -> rquickjs::Result<Option<(Entity, u64)>> {
        if value.is_null() {
            return Ok(None);
        }
        if !crate::physics_3d::entity_world_matches(&value)? {
            return Err(Exception::throw_range(ctx, "2D joint entity belongs to another world"));
        }
        let body = crate::joints_3d_host::entity_ref_with_message(ctx, value, "invalid 2D joint entity reference")?;
        if Some(body) == owner {
            return Err(Exception::throw_range(ctx, "self-connected 2D joint"));
        }
        let id = stable_id(body)
            .ok_or_else(|| Exception::throw_range(ctx, "2D joint body must be a live entity in the joint's scene"))?;
        Ok(Some((body, id)))
    };
    Ok(match op {
        "setDistanceJoint2DEnabled" => DistanceEnabled(flag(value)?),
        "setDistanceJoint2DConnectedBody" => DistanceBody(binding(value)?),
        "setDistanceJoint2DCollideConnected" => DistanceCollideConnected(flag(value)?),
        "setDistanceJoint2DSettings" => {
            let s = obj(value, "expected 2D distance joint settings")?;
            let auto_configure_distance = parse_opt_bool(ctx, &s, "autoConfigureDistance", "expected boolean autoConfigureDistance")?;
            let distance = parse_non_neg(ctx, &s, "distance", "2D distance must be finite and non-negative")?;
            let max_distance_only = flag(s.get("maxDistanceOnly")?)?;
            DistanceSettings { auto_configure_distance, distance, max_distance_only }
        }
        "setSpringJoint2DEnabled" => SpringEnabled(flag(value)?),
        "setSpringJoint2DConnectedBody" => SpringBody(binding(value)?),
        "setSpringJoint2DCollideConnected" => SpringCollideConnected(flag(value)?),
        "setSpringJoint2DSettings" => {
            let s = obj(value, "expected 2D spring joint settings")?;
            let auto_configure_distance = parse_opt_bool(ctx, &s, "autoConfigureDistance", "expected boolean autoConfigureDistance")?;
            let rest_length = parse_non_neg(ctx, &s, "restLength", "2D spring restLength must be finite and non-negative")?;
            let stiffness = parse_non_neg(ctx, &s, "stiffness", "2D spring stiffness must be finite and non-negative")?;
            let damping = parse_non_neg(ctx, &s, "damping", "2D spring damping must be finite and non-negative")?;
            let spring_model = parse_opt_spring_model(ctx, &s, "springModel")?;
            SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model }
        }
        "setPrismaticJoint2DEnabled" => PrismaticEnabled(flag(value)?),
        "setPrismaticJoint2DConnectedBody" => PrismaticBody(binding(value)?),
        "setPrismaticJoint2DCollideConnected" => PrismaticCollideConnected(flag(value)?),
        "setPrismaticJoint2DLimits" => {
            let s = obj(value, "expected 2D prismatic limits")?;
            let enabled = flag(s.get("enabled")?)?;
            let min_distance = parse_f64(ctx, &s, "minDistance", "expected finite minDistance")?;
            let max_distance = parse_f64(ctx, &s, "maxDistance", "expected finite maxDistance")?;
            if min_distance > max_distance {
                return Err(Exception::throw_range(ctx, "2D prismatic limits require minDistance <= maxDistance"));
            }
            PrismaticLimits { enabled, min_distance: min_distance as f32, max_distance: max_distance as f32 }
        }
        "setPrismaticJoint2DMotor" => {
            let s = obj(value, "expected 2D prismatic motor settings")?;
            let enabled = flag(s.get("enabled")?)?;
            let speed = parse_number(ctx, &s, "speed", "expected finite prismatic motor speed")?;
            let max_force = parse_non_neg(ctx, &s, "maxForce", "2D prismatic maxForce must be finite and non-negative")?;
            PrismaticMotor { enabled, speed, max_force }
        }
        _ => unreachable!("only extended 2D joint setters are dispatched here"),
    })
}
