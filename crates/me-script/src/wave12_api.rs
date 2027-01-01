//! Wave 12 AI, Vehicle, Cloth & Soft-Body script host API.

use me_ecs::Entity;

pub const MAX_BLACKBOARD_KEY_BYTES: usize = 128;
pub const MAX_BLACKBOARD_STRING_BYTES: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptBlackboardValue {
    Bool(bool),
    Number(f64),
    String(String),
    Vec3([f32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptPerceivedTarget {
    pub target: Option<Entity>,
    pub last_known_pos: [f32; 3],
    pub awareness: f32,
    pub visible: bool,
    pub heard: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptBehaviorAction {
    pub name: String,
    pub payload: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptVehicleInput {
    pub throttle: Option<f32>,
    pub brake: Option<f32>,
    pub steer: Option<f32>,
    pub handbrake: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptVehicleTelemetry {
    pub speed_mps: f32,
    pub grounded_wheels: u32,
    pub wheel_count: u32,
}

pub(crate) fn handles(op: &str) -> bool {
    matches!(
        op,
        "setBlackboardValue"
            | "getBlackboardValue"
            | "getPerceivedTarget"
            | "emitAiNoise"
            | "drainBehaviorActions"
            | "setVehicleInput"
            | "getVehicleTelemetry"
            | "setClothWind"
            | "addSoftBodyImpulse"
    )
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "setBlackboardValue"
            | "emitAiNoise"
            | "drainBehaviorActions"
            | "setVehicleInput"
            | "setClothWind"
            | "addSoftBodyImpulse"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native {
    use super::*;
    use crate::host_api::js_util::{
        can_target_component, get_elem, read_bounded_string, read_finite_f32, read_int_in_range,
        read_vec3, resolve_target, stage_op, string_value, vec3_object,
    };
    use crate::host_api::{Invocation, ScriptRuntimeComponent, StagedOp, entity_object};
    use crate::physics_3d::RaycastScope;
    use rquickjs::{Array, Ctx, Exception, IntoJs, Object, Value};
    use std::cell::RefCell;

    fn read_key(value: &Value<'_>) -> rquickjs::Result<Option<String>> {
        read_bounded_string(value, MAX_BLACKBOARD_KEY_BYTES)
    }

    fn read_blackboard_value(
        value: &Value<'_>,
    ) -> rquickjs::Result<Result<Option<ScriptBlackboardValue>, ()>> {
        if value.is_null() || value.is_undefined() {
            return Ok(Ok(None));
        }
        if let Some(b) = value.as_bool() {
            return Ok(Ok(Some(ScriptBlackboardValue::Bool(b))));
        }
        if let Some(n) = value.as_number() {
            return Ok(n
                .is_finite()
                .then_some(Some(ScriptBlackboardValue::Number(n)))
                .ok_or(()));
        }
        if value.is_string() {
            let Some(text) = string_value(value)? else {
                return Ok(Err(()));
            };
            if text.len() > MAX_BLACKBOARD_STRING_BYTES || text.contains('\0') {
                return Ok(Err(()));
            }
            return Ok(Ok(Some(ScriptBlackboardValue::String(text))));
        }
        if value.is_object() {
            return Ok(read_vec3(value)?
                .map(|v| Some(ScriptBlackboardValue::Vec3(v)))
                .ok_or(()));
        }
        Ok(Err(()))
    }

    fn write_blackboard_value<'js>(
        ctx: &Ctx<'js>,
        value: ScriptBlackboardValue,
    ) -> rquickjs::Result<Value<'js>> {
        match value {
            ScriptBlackboardValue::Bool(b) => b.into_js(ctx),
            ScriptBlackboardValue::Number(n) => {
                if n.is_finite() { n.into_js(ctx) } else { Ok(Value::new_null(ctx.clone())) }
            }
            ScriptBlackboardValue::String(s) => s.into_js(ctx),
            ScriptBlackboardValue::Vec3(v) => vec3_object(ctx, v),
        }
    }

    fn parse_vehicle_input(value: &Value<'_>) -> rquickjs::Result<Option<ScriptVehicleInput>> {
        use crate::host_api::js_util::get_prop;
        let Some(obj) = value.as_object() else {
            return Ok(None);
        };
        if obj.is_array() {
            return Ok(None);
        }
        let opt_f32 = |key: &str| -> rquickjs::Result<Option<Option<f32>>> {
            let Some(v) = get_prop(obj, key)? else {
                return Ok(None);
            };
            if v.is_undefined() || v.is_null() {
                return Ok(Some(None));
            }
            Ok(read_finite_f32(&v).map(Some))
        };
        let Some(throttle) = opt_f32("throttle")? else { return Ok(None); };
        let Some(brake) = opt_f32("brake")? else { return Ok(None); };
        let Some(steer) = opt_f32("steer")? else { return Ok(None); };
        let Some(hb_val) = get_prop(obj, "handbrake")? else { return Ok(None); };
        let handbrake = if hb_val.is_undefined() || hb_val.is_null() {
            None
        } else {
            let Some(b) = hb_val.as_bool() else { return Ok(None); };
            Some(b)
        };
        Ok(Some(ScriptVehicleInput { throttle, brake, steer, handbrake }))
    }

    fn parse_team_id(value: &Value<'_>) -> Option<u32> {
        if value.is_undefined() || value.is_null() {
            return Some(0);
        }
        read_int_in_range(value, 0.0, f64::from(u32::MAX)).map(|n| n as u32)
    }

    pub(crate) fn dispatch<'js>(
        ctx: &Ctx<'js>,
        current: &RefCell<Option<Invocation>>,
        scope: &RaycastScope,
        token: u32,
        op: &str,
        [a, b, c]: [Value<'js>; 3],
    ) -> rquickjs::Result<Value<'js>> {
        let default = {
            let active = current.borrow();
            let Some(invocation) = active
                .as_ref()
                .filter(|inv| token == 0 || inv.token == token)
            else {
                return Err(Exception::throw_type(
                    ctx,
                    "script host API requires an active callback",
                ));
            };
            invocation.entity
        };

        match op {
            "setBlackboardValue" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return false.into_js(ctx);
                };
                let Some(key) = read_key(&b)? else {
                    return false.into_js(ctx);
                };
                let Ok(value) = read_blackboard_value(&c)? else {
                    return false.into_js(ctx);
                };
                if !can_target_component(scope, target, ScriptRuntimeComponent::BehaviorTreeAgent3D) {
                    return false.into_js(ctx);
                }
                let ok = stage_op(current, token, StagedOp::SetBlackboardValue { entity: target, key, value });
                ok.into_js(ctx)
            }
            "getBlackboardValue" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let Some(key) = read_key(&b)? else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let staged = current
                    .borrow()
                    .as_ref()
                    .filter(|inv| token == 0 || inv.token == token)
                    .and_then(|inv| {
                        inv.ops.iter().rev().find_map(|op| match op {
                            StagedOp::SetBlackboardValue { entity, key: k, value }
                                if *entity == target && k == &key =>
                            {
                                Some(value.clone())
                            }
                            _ => None,
                        })
                    });
                let value = match staged {
                    Some(value) => value,
                    None => scope
                        .read(|world, adapter| adapter.get_blackboard_value(world, target, &key))
                        .flatten(),
                };
                match value {
                    Some(value) => write_blackboard_value(ctx, value),
                    None => Ok(Value::new_null(ctx.clone())),
                }
            }
            "getPerceivedTarget" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let Some(perceived) = scope
                    .read(|world, adapter| adapter.get_perceived_target(world, target))
                    .flatten()
                else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let obj = Object::new(ctx.clone())?;
                let target_val = match perceived.target {
                    Some(entity) => entity_object(ctx, entity)?.into_value(),
                    None => Value::new_null(ctx.clone()),
                };
                obj.set("target", target_val)?;
                obj.set("lastKnownPos", vec3_object(ctx, perceived.last_known_pos)?)?;
                obj.set("awareness", perceived.awareness)?;
                obj.set("visible", perceived.visible)?;
                obj.set("heard", perceived.heard)?;
                Ok(obj.into_value())
            }
            "emitAiNoise" => {
                let Some(position) = read_vec3(&a)? else {
                    return false.into_js(ctx);
                };
                let (radius_val, loudness_val, team_val) = if let Some(arr) = b.as_array() {
                    let r = get_elem(arr, 0)?.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    let l = get_elem(arr, 1)?.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    let t = get_elem(arr, 2)?.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    (r, l, t)
                } else {
                    (b, c, Value::new_undefined(ctx.clone()))
                };
                let Some(radius) = read_finite_f32(&radius_val).filter(|v| *v >= 0.0) else {
                    return false.into_js(ctx);
                };
                let Some(loudness) = read_finite_f32(&loudness_val).filter(|v| *v >= 0.0) else {
                    return false.into_js(ctx);
                };
                let Some(team_id) = parse_team_id(&team_val) else {
                    return false.into_js(ctx);
                };
                let ok = stage_op(
                    current,
                    token,
                    StagedOp::EmitAiNoise {
                        source: default,
                        position,
                        radius,
                        loudness,
                        team_id,
                    },
                );
                ok.into_js(ctx)
            }
            "drainBehaviorActions" => {
                let out = Array::new(ctx.clone())?;
                let Some(target) = resolve_target(&a, default)? else {
                    return Ok(out.into_value());
                };
                let already_drained = current
                    .borrow()
                    .as_ref()
                    .filter(|inv| token == 0 || inv.token == token)
                    .is_some_and(|inv| {
                        inv.ops.iter().any(|op| {
                            matches!(op, StagedOp::ClearBehaviorActions { entity } if *entity == target)
                        })
                    });
                if already_drained {
                    return Ok(out.into_value());
                }
                let actions = scope
                    .read(|world, adapter| adapter.peek_behavior_actions(world, target))
                    .unwrap_or_default();
                if !actions.is_empty() {
                    stage_op(current, token, StagedOp::ClearBehaviorActions { entity: target });
                }
                for (i, action) in actions.into_iter().enumerate() {
                    let item = Object::new(ctx.clone())?;
                    item.set("name", action.name)?;
                    item.set("payload", action.payload)?;
                    out.set(i, item)?;
                }
                Ok(out.into_value())
            }
            "setVehicleInput" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return false.into_js(ctx);
                };
                let Some(input) = parse_vehicle_input(&b)? else {
                    return false.into_js(ctx);
                };
                if !can_target_component(scope, target, ScriptRuntimeComponent::Vehicle3D) {
                    return false.into_js(ctx);
                }
                let ok = stage_op(current, token, StagedOp::SetVehicleInput { entity: target, input });
                ok.into_js(ctx)
            }
            "getVehicleTelemetry" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let Some(telemetry) = scope
                    .read(|world, adapter| adapter.get_vehicle_telemetry(world, target))
                    .flatten()
                else {
                    return Ok(Value::new_null(ctx.clone()));
                };
                let obj = Object::new(ctx.clone())?;
                obj.set("speedMps", telemetry.speed_mps)?;
                obj.set("groundedWheels", telemetry.grounded_wheels)?;
                obj.set("wheelCount", telemetry.wheel_count)?;
                Ok(obj.into_value())
            }
            "setClothWind" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return false.into_js(ctx);
                };
                let Some(wind) = read_vec3(&b)? else {
                    return false.into_js(ctx);
                };
                let turbulence = if c.is_undefined() || c.is_null() {
                    None
                } else {
                    let Some(t) = read_finite_f32(&c).filter(|v| *v >= 0.0) else {
                        return false.into_js(ctx);
                    };
                    Some(t)
                };
                if !can_target_component(scope, target, ScriptRuntimeComponent::Cloth3D) {
                    return false.into_js(ctx);
                }
                let ok = stage_op(
                    current,
                    token,
                    StagedOp::SetClothWind { entity: target, wind, turbulence },
                );
                ok.into_js(ctx)
            }
            "addSoftBodyImpulse" => {
                let Some(target) = resolve_target(&a, default)? else {
                    return false.into_js(ctx);
                };
                let Some(impulse) = read_vec3(&b)? else {
                    return false.into_js(ctx);
                };
                if !can_target_component(scope, target, ScriptRuntimeComponent::SoftBody3D) {
                    return false.into_js(ctx);
                }
                let ok = stage_op(
                    current,
                    token,
                    StagedOp::AddSoftBodyImpulse { entity: target, impulse },
                );
                ok.into_js(ctx)
            }
            _ => unreachable!("wave12_api op checked via handles()"),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web {
    use wasm_bindgen::JsValue;

    pub(crate) fn dispatch(op: &str) -> Result<JsValue, JsValue> {
        Ok(match op {
            "drainBehaviorActions" => js_sys::Array::new().into(),
            "getBlackboardValue" | "getPerceivedTarget" | "getVehicleTelemetry" => JsValue::NULL,
            _ => JsValue::from(false),
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "wave12_api_tests.rs"]
mod tests;
