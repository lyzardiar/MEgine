use me_ecs::Entity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptOverlapPointQuery2D {
    pub point: [f32; 2],
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dispatch_overlap<'js>(scope: &crate::physics_3d::RaycastScope, ctx: &rquickjs::Ctx<'js>, request: rquickjs::Value<'js>, owner: Option<Entity>) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::{host_api::{entity_object, finite_vector}, physics_3d::parse_query_filter};
    use rquickjs::{Array, Error, FromJs, Object, Value};

    let result = Array::new(ctx.clone())?;
    let parse = || -> rquickjs::Result<Option<ScriptOverlapPointQuery2D>> {
        let request = Object::from_js(ctx, request)?;
        let point = finite_vector(ctx, request.get("point")?, "non-finite overlap point")?;
        let options: Value = request.get("options")?;
        if options.is_array() || options.is_function() { return Ok(None); }
        let (include_sensors, include_solids, layer_mask, exclude_entity) = if options.is_undefined() { (false, true, u32::MAX, None) }
            else { parse_query_filter(ctx, &Object::from_js(ctx, options)?, owner, true)? };
        Ok(Some(ScriptOverlapPointQuery2D { point, layer_mask, include_sensors, include_solids, exclude_entity }))
    };
    let query = match parse() {
        Ok(Some(query)) => query,
        Ok(None) | Err(Error::FromJs { .. } | Error::Utf8(_)) => return Ok(result.into_value()),
        Err(Error::Exception) => { ctx.catch(); return Ok(result.into_value()); }
        Err(error) => return Err(error),
    };
    let hits = scope.read(|world, adapter| adapter.overlap_point_2d(world, query)).unwrap_or_default();
    for (index, entity) in hits.into_iter().enumerate() {
        result.set(index, entity_object(ctx, entity)?)?;
    }
    Ok(result.into_value())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptBoxCastQuery2D {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub angle_degrees: f32,
    pub direction: [f32; 2],
    pub max_distance: f32,
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptBoxCastHit2D {
    pub entity: Entity,
    pub distance: f32,
    pub center: [f32; 2],
    pub normal: [f32; 2],
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptCapsuleAxis2D { Horizontal, Vertical }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptCapsuleCastQuery2D {
    pub axis: ScriptCapsuleAxis2D,
    pub sweep: ScriptBoxCastQuery2D,
}

pub type ScriptCapsuleCastHit2D = ScriptBoxCastHit2D;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dispatch<'js>(scope: &crate::physics_3d::RaycastScope, ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>, owner: Option<Entity>, capsule: bool) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::host_api::{array, entity_object};
    use rquickjs::{Error, Object, Value};

    let (query, axis) = match parse_cast(ctx, value, owner, capsule) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return Ok(Value::new_null(ctx.clone())),
        Err(Error::Exception) if capsule => {
            ctx.catch();
            return Ok(Value::new_null(ctx.clone()));
        }
        Err(Error::FromJs { .. } | Error::Utf8(_)) if capsule => return Ok(Value::new_null(ctx.clone())),
        Err(error) => return Err(error),
    };
    let Some(hit) = scope.query(|world, adapter| {
        let hit = match axis {
            Some(axis) => adapter.capsule_cast_2d(world, ScriptCapsuleCastQuery2D { axis, sweep: query }),
            None => adapter.box_cast_2d(world, query),
        }?;
        Some((hit.entity, hit))
    }) else { return Ok(Value::new_null(ctx.clone())); };
    let object = Object::new(ctx.clone())?;
    object.set("entity", entity_object(ctx, hit.entity)?)?;
    object.set("distance", hit.distance)?;
    object.set("center", array(ctx, hit.center)?)?;
    object.set("normal", array(ctx, hit.normal)?)?;
    object.set("isSensor", hit.is_sensor)?;
    Ok(object.into_value())
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_cast<'js>(ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>, owner: Option<Entity>, capsule: bool) -> rquickjs::Result<Option<(ScriptBoxCastQuery2D, Option<ScriptCapsuleAxis2D>)>> {
    use crate::physics_3d::parse_query_filter;
    use rquickjs::{Array, FromJs, Object, Value};

    let request = Object::from_js(ctx, value)?;
    let axis = if capsule {
        match request.get::<_, String>("axis")?.as_str() {
            "horizontal" => Some(ScriptCapsuleAxis2D::Horizontal),
            "vertical" => Some(ScriptCapsuleAxis2D::Vertical),
            _ => return Ok(None),
        }
    } else { None };
    let vector = |key| -> rquickjs::Result<Option<[f32; 2]>> {
        let value: Array = request.get(key)?;
        if value.len() != 2 { return Ok(None); }
        Ok(Some([value.get::<f64>(0)? as f32, value.get::<f64>(1)? as f32]))
    };
    let (Some(origin), Some(size), Some(direction)) = (vector("origin")?, vector("size")?, vector("direction")?)
        else { return Ok(None); };
    let angle_degrees = request.get::<_, f64>("angleDegrees")? as f32;
    let distance = request.get::<_, f64>("maxDistance")?;
    let max_distance = distance as f32;
    if distance < 0.0 { return Ok(None); }
    if capsule && !origin.into_iter().chain(size).chain(direction).chain([angle_degrees, max_distance]).all(f32::is_finite) { return Ok(None); }
    let options: Value = request.get("options")?;
    if capsule && (options.is_array() || options.is_function()) { return Ok(None); }
    let (include_sensors, include_solids, layer_mask, exclude_entity) = if options.is_undefined() { (false, true, u32::MAX, None) }
        else { parse_query_filter(ctx, &Object::from_js(ctx, options)?, owner, capsule)? };
    let query = ScriptBoxCastQuery2D { origin, size, angle_degrees, direction, max_distance, layer_mask, include_sensors, include_solids, exclude_entity };
    Ok(Some((query, axis)))
}
