use super::*;
use crate::web_value::{JsResult, array, boolean, entity, get, object, parse_entity, range_error, string, type_error, vector};
use js_sys::{Array, Reflect};
use wasm_bindgen::JsValue;

impl RaycastScope {
    pub(crate) fn dispatch_web(&self, value: &JsValue, owner: Option<Entity>) -> JsResult<JsValue> {
        let Some(hit) = self.raycast(parse_ray(value, owner)?) else { return Ok(JsValue::NULL); };
        object([
            ("entity", entity(hit.entity)), ("toi", hit.toi.into()), ("point", array(hit.point)),
            ("normal", array(hit.normal)), ("isSensor", hit.is_sensor.into()),
        ])
    }

    pub(crate) fn dispatch_shape_web(&self, value: &JsValue, owner: Option<Entity>, cast: bool) -> JsResult<JsValue> {
        let query = parse_shape(value, owner)?;
        if cast {
            let direction = normalize_ray_direction(finite_vector(&get(value, "direction")?, "non-finite cast direction")?)
                .ok_or_else(|| range_error("cast direction must be nonzero"))?;
            let distance = checked_dimension(js_number(&get(value, "maxDistance")?)?, true)
                .ok_or_else(|| range_error("cast distance must be finite and nonnegative"))?;
            let Some(hit) = self.shape_cast(query, direction, distance) else { return Ok(JsValue::NULL); };
            return object([
                ("entity", entity(hit.entity)), ("isSensor", hit.is_sensor.into()), ("distance", hit.distance.into()),
                ("center", array(hit.center)), ("point", array(hit.point)), ("normal", array(hit.normal)),
            ]);
        }
        let hits = Array::new();
        for hit in self.overlap_shape(query) {
            hits.push(&object([("entity", entity(hit.entity)), ("isSensor", hit.is_sensor.into())])?);
        }
        Ok(hits.into())
    }
}

impl ScriptCharacterMovement3D {
    pub(crate) fn to_web(self) -> JsResult<JsValue> {
        object([
            ("translation", array(self.translation)), ("grounded", self.grounded.into()), ("slidingDownSlope", self.sliding_down_slope.into()),
        ])
    }
}

fn js_number(value: &JsValue) -> JsResult<f64> { value.as_f64().ok_or_else(|| type_error("expected a number")) }

pub(crate) fn finite_vector<const N: usize>(value: &JsValue, message: &str) -> JsResult<[f32; N]> {
    if !Array::is_array(value) { return Err(type_error("expected an array")); }
    if get(value, "length")?.as_f64() != Some(N as f64) { return Err(range_error("incorrect vector length")); }
    let mut result = [0.0; N];
    for (index, slot) in result.iter_mut().enumerate() {
        *slot = js_number(&Reflect::get(value, &(index as u32).into())?)? as f32;
        if !slot.is_finite() { return Err(range_error(message)); }
    }
    Ok(result)
}

pub(crate) fn character_displacement(value: &JsValue) -> JsResult<[f32; 3]> {
    finite_vector(value, "non-finite character displacement")
}

fn parse_ray(value: &JsValue, owner: Option<Entity>) -> JsResult<ScriptRayQuery3D> {
    if !value.is_object() { return Err(type_error("expected a ray request")); }
    let origin = vector(&get(value, "origin")?)?;
    let direction = normalize_ray_direction(vector(&get(value, "direction")?)?)
        .ok_or_else(|| range_error("ray direction must be nonzero"))?;
    let max_distance = checked_dimension(js_number(&get(value, "maxDistance")?)?, true)
        .ok_or_else(|| range_error("ray distance must be finite and nonnegative"))?;
    let options = get(value, "options")?;
    let solid = if options.is_undefined() { true } else {
        if !options.is_object() { return Err(type_error("expected ray options")); }
        bool_option(&options, "solid", true)?
    };
    let (include_sensors, include_solids, layer_mask, exclude_entity) = query_filter(&options, owner, false)?;
    Ok(ScriptRayQuery3D { origin, direction, max_distance, solid, layer_mask, include_sensors, include_solids, exclude_entity })
}

fn parse_shape(value: &JsValue, owner: Option<Entity>) -> JsResult<ScriptShapeQuery3D> {
    if !value.is_object() { return Err(type_error("expected a shape request")); }
    let shape = get(value, "shape")?;
    if !shape.is_object() { return Err(type_error("expected a 3D query shape")); }
    let dimension = |key, allow_zero| {
        checked_dimension(js_number(&get(&shape, key)?)?, allow_zero).ok_or_else(|| range_error("invalid shape dimension"))
    };
    let shape = match string(&get(&shape, "kind")?)?.as_str() {
        "box" => box_shape(finite_vector(&get(&shape, "halfExtents")?, "non-finite shape half extents")?)
            .ok_or_else(|| range_error("shape half extents must be positive"))?,
        "sphere" => ScriptQueryShape3D::Sphere { radius: dimension("radius", false)? },
        "capsule" => {
            let axis = get(&shape, "axis")?;
            let axis = if axis.is_undefined() || axis.is_null() { None } else { Some(string(&axis)?) };
            let axis = capsule_axis(axis.as_deref()).ok_or_else(|| type_error("invalid capsule axis"))?;
            ScriptQueryShape3D::Capsule { half_height: dimension("halfHeight", true)?, radius: dimension("radius", false)?, axis }
        }
        _ => return Err(type_error("invalid 3D query shape")),
    };
    let origin = finite_vector(&get(value, "origin")?, "non-finite shape origin")?;
    let rotation = finite_vector(&get(value, "rotation")?, "non-finite shape rotation")?;
    if rotation == [0.0; 4] { return Err(range_error("shape rotation must be nonzero")); }
    let (include_sensors, include_solids, layer_mask, exclude_entity) = query_filter(&get(value, "options")?, owner, true)?;
    Ok(ScriptShapeQuery3D { shape, origin, rotation, layer_mask, include_sensors, include_solids, exclude_entity })
}

fn bool_option(options: &JsValue, key: &str, default: bool) -> JsResult<bool> {
    let value = get(options, key)?;
    if value.is_undefined() { Ok(default) } else { boolean(&value) }
}

pub(crate) fn entity_world_matches(target: &JsValue) -> JsResult<bool> {
    if !target.is_object() { return Ok(true); }
    let stamp = get(target, "__meWorld")?;
    if stamp.is_undefined() { return Ok(valid_entity_world(None)); }
    Ok(stamp.as_string().is_some_and(|stamp| valid_entity_world(Some(&stamp))))
}

pub(crate) fn query_filter(options: &JsValue, owner: Option<Entity>, strict_entity: bool) -> JsResult<(bool, bool, u32, Option<Entity>)> {
    if options.is_undefined() { return Ok((false, true, u32::MAX, None)); }
    if !options.is_object() { return Err(type_error("expected query options")); }
    let include_sensors = bool_option(options, "includeSensors", false)?;
    let include_solids = bool_option(options, "includeSolids", true)?;
    let mask = get(options, "layerMask")?;
    let layer_mask = if mask.is_undefined() { u32::MAX } else {
        let mask = mask.as_f64().ok_or_else(|| type_error("expected an unsigned 32-bit mask"))?;
        checked_mask(mask).ok_or_else(|| range_error("mask must be an integer from 0 to 4294967295"))?
    };
    let exclude_entity = get(options, "excludeEntity")?;
    if strict_entity && !entity_world_matches(&exclude_entity)? { return Err(type_error("entity belongs to another world")); }
    let requested = parse_entity(&exclude_entity, None)?;
    if strict_entity && !exclude_entity.is_undefined() && !exclude_entity.is_null() && requested.is_none() {
        return Err(type_error("invalid entity reference"));
    }
    let exclude_self = bool_option(options, "excludeSelf", false)?.then_some(owner).flatten();
    Ok((include_sensors, include_solids, layer_mask, entity_exclusion(requested, exclude_self).map_err(type_error)?))
}
