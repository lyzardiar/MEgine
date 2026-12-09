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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptCapsuleOverlapQuery2D {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub axis: ScriptCapsuleAxis2D,
    pub angle_degrees: f32,
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptColliderSlot2D { Single, Chunk([i32; 2]) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptCapsuleOverlapHit2D {
    pub entity: Entity,
    pub slot: ScriptColliderSlot2D,
    pub is_sensor: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dispatch_capsule_overlap<'js>(scope: &crate::physics_3d::RaycastScope, ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>, owner: Option<Entity>) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::host_api::entity_object;
    use rquickjs::{Array, Error, Object};

    let output = Array::new(ctx.clone())?;
    let query = match parse_overlap(ctx, value, owner) {
        Ok(Some(query)) => query,
        Ok(None) | Err(Error::FromJs { .. } | Error::Utf8(_)) => return Ok(output.into_value()),
        Err(Error::Exception) => {
            ctx.catch();
            return Ok(output.into_value());
        }
        Err(error) => return Err(error),
    };
    let hits = scope.read(|world, adapter| {
        let mut hits = adapter.overlap_capsule_2d(world, query);
        hits.retain(|hit| world.get_entity(hit.entity).is_ok());
        hits
    }).unwrap_or_default();
    for (index, hit) in hits.into_iter().enumerate() {
        let object = Object::new(ctx.clone())?;
        object.set("entity", entity_object(ctx, hit.entity)?)?;
        let slot = Object::new(ctx.clone())?;
        match hit.slot {
            ScriptColliderSlot2D::Single => slot.set("kind", "single")?,
            ScriptColliderSlot2D::Chunk([x, y]) => {
                slot.set("kind", "chunk")?;
                slot.set("x", x)?;
                slot.set("y", y)?;
            }
        }
        object.set("slot", slot)?;
        object.set("isSensor", hit.is_sensor)?;
        output.set(index, object)?;
    }
    Ok(output.into_value())
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_overlap<'js>(ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>, owner: Option<Entity>) -> rquickjs::Result<Option<ScriptCapsuleOverlapQuery2D>> {
    use rquickjs::{FromJs, Object};
    let request = Object::from_js(ctx, value)?;
    let (Some(axis), Some(center), Some(size)) = (parse_axis(&request)?, vector(&request, "center")?, vector(&request, "size")?)
        else { return Ok(None); };
    let angle_degrees = request.get::<_, f64>("angleDegrees")? as f32;
    if !center.into_iter().chain(size).chain([angle_degrees]).all(f32::is_finite) { return Ok(None); }
    let Some((include_sensors, include_solids, layer_mask, exclude_entity)) = options(ctx, &request, owner, true)? else { return Ok(None); };
    Ok(Some(ScriptCapsuleOverlapQuery2D { center, size, axis, angle_degrees, layer_mask, include_sensors, include_solids, exclude_entity }))
}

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
    use rquickjs::{FromJs, Object};

    let request = Object::from_js(ctx, value)?;
    let axis = if capsule {
        let Some(axis) = parse_axis(&request)? else { return Ok(None); };
        Some(axis)
    } else { None };
    let (Some(origin), Some(size), Some(direction)) = (vector(&request, "origin")?, vector(&request, "size")?, vector(&request, "direction")?)
        else { return Ok(None); };
    let angle_degrees = request.get::<_, f64>("angleDegrees")? as f32;
    let distance = request.get::<_, f64>("maxDistance")?;
    let max_distance = distance as f32;
    if distance < 0.0 { return Ok(None); }
    if capsule && !origin.into_iter().chain(size).chain(direction).chain([angle_degrees, max_distance]).all(f32::is_finite) { return Ok(None); }
    let Some((include_sensors, include_solids, layer_mask, exclude_entity)) = options(ctx, &request, owner, capsule)? else { return Ok(None); };
    let query = ScriptBoxCastQuery2D { origin, size, angle_degrees, direction, max_distance, layer_mask, include_sensors, include_solids, exclude_entity };
    Ok(Some((query, axis)))
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_axis(request: &rquickjs::Object<'_>) -> rquickjs::Result<Option<ScriptCapsuleAxis2D>> {
    Ok(match request.get::<_, String>("axis")?.as_str() {
        "horizontal" => Some(ScriptCapsuleAxis2D::Horizontal),
        "vertical" => Some(ScriptCapsuleAxis2D::Vertical),
        _ => None,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn vector(request: &rquickjs::Object<'_>, key: &str) -> rquickjs::Result<Option<[f32; 2]>> {
    let value: rquickjs::Array = request.get(key)?;
    if value.len() != 2 { return Ok(None); }
    Ok(Some([value.get::<f64>(0)? as f32, value.get::<f64>(1)? as f32]))
}

#[cfg(not(target_arch = "wasm32"))]
fn options<'js>(ctx: &rquickjs::Ctx<'js>, request: &rquickjs::Object<'js>, owner: Option<Entity>, strict: bool) -> rquickjs::Result<Option<(bool, bool, u32, Option<Entity>)>> {
    use rquickjs::{FromJs, Object, Value};
    let options: Value = request.get("options")?;
    if options.is_undefined() { return Ok(Some((false, true, u32::MAX, None))); }
    if strict && (options.is_array() || options.is_function()) { return Ok(None); }
    crate::physics_3d::parse_query_filter(ctx, &Object::from_js(ctx, options)?, owner, strict).map(Some)
}
