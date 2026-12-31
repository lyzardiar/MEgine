use super::*;
use crate::{physics_3d::{RaycastScope, web::{finite_vector, query_filter}}, web_value::{JsResult, array, boolean, entity, get, number, object, range_error, string, type_error}};
use js_sys::Array;
use wasm_bindgen::JsValue;

pub(crate) fn dispatch(scope: &RaycastScope, op: &str, request: &JsValue, owner: Option<Entity>) -> JsResult<JsValue> {
    let read = || {
        let options = get(request, "options")?;
        let strict = op != "boxCast2D";
        if strict && (Array::is_array(&options) || options.is_function()) { return Err(type_error("expected query options")); }
        let filters = || query_filter(&options, owner, strict);
        let pair = |name| finite_vector(&get(request, name)?, "non-finite query vector");
        let scalar = |name| -> JsResult<f32> {
            let value = number(&get(request, name)?)? as f32;
            if value.is_finite() { Ok(value) } else { Err(range_error("non-finite query distance or angle")) }
        };

        if op == "overlapPoint2D" {
            let (include_sensors, include_solids, layer_mask, exclude_entity) = filters()?;
            let query = ScriptOverlapPointQuery2D { point: pair("point")?, layer_mask, include_sensors, include_solids, exclude_entity };
            let result = Array::new();
            for hit in scope.read(|world, adapter| adapter.overlap_point_2d(world, query)).unwrap_or_default() { result.push(&entity(hit)); }
            return Ok(result.into());
        }
        if op == "raycast2D" {
            let origin = pair("origin")?;
            let direction = ray_direction(pair("direction")?).ok_or_else(|| range_error("ray direction must be nonzero"))?;
            let distance = number(&get(request, "maxDistance")?)?;
            let max_distance = distance as f32;
            if !max_distance.is_finite() || distance < 0.0 { return Err(range_error("ray distance must be finite and nonnegative")); }
            let raw_solid = if options.is_undefined() { JsValue::UNDEFINED } else { get(&options, "solid")? };
            let solid = raw_solid.is_undefined() || boolean(&raw_solid)?;
            let (include_sensors, include_solids, layer_mask, exclude_entity) = filters()?;
            let filter = ScriptQueryFilter2D { layer_mask, include_sensors, include_solids, exclude_entity };
            let Some(hit) = read_ray(scope, ScriptRayQuery2D { origin, direction, max_distance, solid, filter }) else { return Ok(JsValue::NULL); };
            return object([("entity", entity(hit.entity)), ("toi", hit.toi.into()), ("point", array(hit.point)),
                ("normal", array(hit.normal)), ("isSensor", hit.is_sensor.into())]);
        }

        let axis = if op == "boxCast2D" { None } else {
            Some(match string(&get(request, "axis")?)?.as_str() {
                "horizontal" => ScriptCapsuleAxis2D::Horizontal,
                "vertical" => ScriptCapsuleAxis2D::Vertical,
                _ => return Err(type_error("invalid capsule axis")),
            })
        };
        if op == "overlapCapsule2D" {
            let (include_sensors, include_solids, layer_mask, exclude_entity) = filters()?;
            let size = pair("size")?;
            let angle_degrees = scalar("angleDegrees")?;
            let query = ScriptCapsuleOverlapQuery2D { center: pair("center")?, size, axis: axis.unwrap(), angle_degrees, layer_mask, include_sensors, include_solids, exclude_entity };
            let hits = scope.read(|world, adapter| {
                adapter.overlap_capsule_2d(world, query).into_iter().filter(|hit| world.get_entity(hit.entity).is_ok()).collect::<Vec<_>>()
            }).unwrap_or_default();
            let result = Array::new();
            for hit in hits {
                let slot = match hit.slot {
                    ScriptColliderSlot2D::Single => object([("kind", "single".into())])?,
                    ScriptColliderSlot2D::Chunk([x, y]) => object([("kind", "chunk".into()), ("x", x.into()), ("y", y.into())])?,
                };
                result.push(&object([("entity", entity(hit.entity)), ("slot", slot), ("isSensor", hit.is_sensor.into())])?);
            }
            return Ok(result.into());
        }
        let (Some(origin), Some(size), Some(direction)) = (cast_vector(request, "origin")?, cast_vector(request, "size")?, cast_vector(request, "direction")?)
        else { return Ok(JsValue::NULL); };
        let angle_degrees = cast_number(&get(request, "angleDegrees")?)? as f32;
        let distance = cast_number(&get(request, "maxDistance")?)?;
        let max_distance = distance as f32;
        if distance < 0.0 || !origin.into_iter().chain(size).chain(direction).chain([angle_degrees, max_distance]).all(f32::is_finite) {
            return Ok(JsValue::NULL);
        }
        let (include_sensors, include_solids, layer_mask, exclude_entity) = filters()?;
        let query = ScriptBoxCastQuery2D { origin, direction, size, angle_degrees,
            max_distance, layer_mask, include_sensors, include_solids, exclude_entity };
        let Some(hit) = scope.query(|world, adapter| {
            let hit = if let Some(axis) = axis { adapter.capsule_cast_2d(world, ScriptCapsuleCastQuery2D { axis, sweep: query }) }
                else { adapter.box_cast_2d(world, query) }?;
            Some((hit.entity, hit))
        }) else { return Ok(JsValue::NULL); };
        object([("entity", entity(hit.entity)), ("distance", hit.distance.into()), ("center", array(hit.center)),
            ("normal", array(hit.normal)), ("isSensor", hit.is_sensor.into())])
    };
    match op {
        "overlapCapsule2D" | "overlapPoint2D" => Ok(read().unwrap_or_else(|_| Array::new().into())),
        "capsuleCast2D" => Ok(read().unwrap_or(JsValue::NULL)),
        _ => read(),
    }
}

fn cast_number(value: &JsValue) -> JsResult<f64> {
    value.as_f64().ok_or_else(|| type_error("expected a number"))
}

fn cast_vector(request: &JsValue, name: &str) -> JsResult<Option<[f32; 2]>> {
    let value = get(request, name)?;
    if !Array::is_array(&value) { return Err(type_error("expected an array")); }
    let values = Array::from(&value);
    if values.length() != 2 { return Ok(None); }
    Ok(Some([cast_number(&values.get(0))? as f32, cast_number(&values.get(1))? as f32]))
}
