//! Shared QuickJS value-decoding and staged-op helpers for Wave 12/13 host APIs.

use crate::host_api::{Invocation, ScriptRuntimeComponent, StagedOp};
use crate::physics_3d::{RaycastScope, entity_world_matches};
use me_ecs::Entity;
use rquickjs::{Array, Ctx, Object, Value};
use std::cell::RefCell;

pub(crate) fn get_prop<'js>(obj: &Object<'js>, key: &str) -> rquickjs::Result<Option<Value<'js>>> {
    match obj.get::<_, Value<'js>>(key) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.is_exception() => Err(e),
        Err(_) => Ok(None),
    }
}

pub(crate) fn get_elem<'js>(arr: &Array<'js>, index: usize) -> rquickjs::Result<Option<Value<'js>>> {
    match arr.get::<Value<'js>>(index) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.is_exception() => Err(e),
        Err(_) => Ok(None),
    }
}

pub(crate) fn string_value(value: &Value<'_>) -> rquickjs::Result<Option<String>> {
    let Some(s) = value.as_string() else { return Ok(None); };
    match s.to_string() {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.is_exception() => Err(e),
        Err(_) => Ok(None),
    }
}

pub(crate) fn read_bounded_string(value: &Value<'_>, max_bytes: usize) -> rquickjs::Result<Option<String>> {
    let Some(text) = string_value(value)? else { return Ok(None); };
    Ok((!text.is_empty() && text.len() <= max_bytes && !text.contains('\0')).then_some(text))
}

pub(crate) fn read_finite_f32(value: &Value<'_>) -> Option<f32> {
    let n = value.as_number()?;
    if !n.is_finite() { return None; }
    let f = n as f32;
    f.is_finite().then_some(f)
}

pub(crate) fn read_int_in_range(value: &Value<'_>, min: f64, max: f64) -> Option<i64> {
    let n = value.as_number()?;
    if !n.is_finite() || n.fract() != 0.0 || n < min || n > max { return None; }
    Some(n as i64)
}

pub(crate) fn unpack_pair<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<(Value<'js>, Value<'js>)> {
    if let Some(arr) = value.as_array() {
        let first = get_elem(arr, 0)?.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
        let second = get_elem(arr, 1)?.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
        Ok((first, second))
    } else {
        Ok((value, Value::new_undefined(ctx.clone())))
    }
}

pub(crate) fn read_vec3(value: &Value<'_>) -> rquickjs::Result<Option<[f32; 3]>> {
    let (x, y, z) = if let Some(arr) = value.as_array() {
        if arr.len() != 3 { return Ok(None); }
        let (Some(x), Some(y), Some(z)) = (get_elem(arr, 0)?, get_elem(arr, 1)?, get_elem(arr, 2)?) else { return Ok(None); };
        (x, y, z)
    } else if let Some(obj) = value.as_object() {
        let (Some(x), Some(y), Some(z)) = (get_prop(obj, "x")?, get_prop(obj, "y")?, get_prop(obj, "z")?) else { return Ok(None); };
        (x, y, z)
    } else {
        return Ok(None);
    };
    Ok((|| Some([read_finite_f32(&x)?, read_finite_f32(&y)?, read_finite_f32(&z)?]))())
}

pub(crate) fn vec3_object<'js>(ctx: &Ctx<'js>, [x, y, z]: [f32; 3]) -> rquickjs::Result<Value<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("x", x)?;
    obj.set("y", y)?;
    obj.set("z", z)?;
    Ok(obj.into_value())
}

pub(crate) fn resolve_target<'js>(value: &Value<'js>, default: Option<Entity>) -> rquickjs::Result<Option<Entity>> {
    if value.is_null() || value.is_undefined() { return Ok(default); }
    if !entity_world_matches(value)? { return Ok(None); }
    let Some(obj) = value.as_object() else { return Ok(None); };
    let (Some(lo_val), Some(hi_val)) = (get_prop(obj, "lo")?, get_prop(obj, "hi")?) else { return Ok(None); };
    let (Some(lo), Some(hi)) = (
        read_int_in_range(&lo_val, 0.0, f64::from(u32::MAX)).map(|n| n as u32),
        read_int_in_range(&hi_val, 0.0, f64::from(u32::MAX)).map(|n| n as u32),
    ) else {
        return Ok(None);
    };
    Ok(Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)))
}

pub(crate) fn can_target_component(scope: &RaycastScope, entity: Entity, component: ScriptRuntimeComponent) -> bool {
    scope
        .read(|world, adapter| world.get_entity(entity).is_ok() && adapter.has_runtime_component(world, entity, component))
        .unwrap_or(false)
}

pub(crate) fn stage_op(current: &RefCell<Option<Invocation>>, token: u32, op: StagedOp) -> bool {
    let mut active = current.borrow_mut();
    let Some(invocation) = active.as_mut().filter(|inv| token == 0 || inv.token == token) else {
        return false;
    };
    invocation.ops.push(op);
    true
}
