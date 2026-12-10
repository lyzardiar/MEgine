//! JS values shared by the browser callbacks and the typed ECS bridge.

use js_sys::{Array, Object, Reflect};
use me_ecs::Entity;
use wasm_bindgen::{JsCast, JsValue};

pub(crate) type JsResult<T> = Result<T, JsValue>;

pub(crate) fn get(target: &JsValue, key: &str) -> JsResult<JsValue> {
    Reflect::get(target, &key.into())
}

pub(crate) fn set(target: &JsValue, key: &str, value: impl Into<JsValue>) -> JsResult<()> {
    if Reflect::set(target, &key.into(), &value.into())? { Ok(()) } else { Err(type_error("JavaScript property assignment failed")) }
}

pub(crate) fn object<const N: usize>(fields: [(&str, JsValue); N]) -> JsResult<JsValue> {
    let value = Object::new();
    for (key, field) in fields { set(&value, key, field)?; }
    Ok(value.into())
}

pub(crate) fn array<const N: usize>(values: [f32; N]) -> JsValue {
    values.into_iter().map(JsValue::from).collect::<Array>().into()
}

pub(crate) fn entity(e: Entity) -> JsValue {
    let bits = e.to_bits();
    let value = object([("lo", (bits as u32).into()), ("hi", ((bits >> 32) as u32).into())]).expect("fresh entity object");
    if let Some(world) = crate::physics_3d::SCRIPT_ENTITY_WORLD.get() {
        let descriptor = object([("value", world.to_string().into())]).expect("fresh property descriptor");
        let handle: &Object = value.unchecked_ref();
        Object::define_property(handle, &"__meWorld".into(), descriptor.unchecked_ref());
    }
    value
}

pub(crate) fn optional_entity(target: Option<Entity>) -> JsValue {
    target.map_or(JsValue::NULL, entity)
}

pub(crate) fn parse_entity(value: &JsValue, default: Option<Entity>) -> JsResult<Option<Entity>> {
    if value.is_undefined() { return Ok(default); }
    if value.is_null() { return Ok(None); }
    if !value.is_object() { return Err(type_error("expected an entity reference")); }
    let part = |key| -> JsResult<u32> {
        let value = get(value, key)?;
        let number = number(&value)?;
        if number.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&number) { return Err(range_error("invalid entity reference")); }
        Ok(number as u32)
    };
    Ok(Entity::try_from_bits(u64::from(part("lo")?) | (u64::from(part("hi")?) << 32)))
}

pub(crate) fn type_error(message: &str) -> JsValue { js_sys::TypeError::new(message).into() }
pub(crate) fn range_error(message: &str) -> JsValue { js_sys::RangeError::new(message).into() }

pub(crate) fn number(value: &JsValue) -> JsResult<f64> {
    let n = value.as_f64().ok_or_else(|| type_error("expected a number"))?;
    if n.is_finite() { Ok(n) } else { Err(range_error("number must be finite")) }
}

pub(crate) fn scalar(value: &JsValue) -> JsResult<f32> {
    let n = number(value)? as f32;
    if n.is_finite() { Ok(n) } else { Err(range_error("number exceeds f32 range")) }
}

pub(crate) fn string(value: &JsValue) -> JsResult<String> { value.as_string().ok_or_else(|| type_error("expected a string")) }
pub(crate) fn boolean(value: &JsValue) -> JsResult<bool> { value.as_bool().ok_or_else(|| type_error("expected a boolean")) }

pub(crate) fn vector<const N: usize>(value: &JsValue) -> JsResult<[f32; N]> {
    if !Array::is_array(value) { return Err(type_error("expected an array")); }
    let values = Array::from(value);
    if values.length() as usize != N { return Err(range_error("incorrect vector length")); }
    let mut result = [0.0; N];
    for (i, slot) in result.iter_mut().enumerate() { *slot = scalar(&values.get(i as u32))?; }
    Ok(result)
}
