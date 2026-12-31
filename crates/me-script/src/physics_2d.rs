use me_ecs::Entity;

mod events;
pub use events::{ScriptPhysicsEvent2D, ScriptPhysicsEventCursor2D};

#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptRayQuery2D {
    pub origin: [f32; 2],
    pub direction: [f32; 2],
    pub max_distance: f32,
    pub solid: bool,
    pub filter: ScriptQueryFilter2D,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptQueryFilter2D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptRayHit2D {
    pub entity: Entity,
    pub toi: f32,
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub is_sensor: bool,
}

fn ray_direction(direction: [f32; 2]) -> Option<[f32; 2]> {
    let [x, y] = direction.map(f64::from);
    let length = x.hypot(y);
    (length > 0.0).then(|| [(x / length) as f32, (y / length) as f32])
}

fn read_ray(scope: &crate::physics_3d::RaycastScope, query: ScriptRayQuery2D) -> Option<ScriptRayHit2D> {
    scope.query(|world, adapter| adapter.raycast_2d(world, query).map(|hit| (hit.entity, hit)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dispatch_ray<'js>(scope: &crate::physics_3d::RaycastScope, ctx: &rquickjs::Ctx<'js>, request: rquickjs::Value<'js>, owner: Option<Entity>) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::host_api::{array, entity_object, finite_vector};
    use rquickjs::{Exception, FromJs, Object, Value};
    let request = Object::from_js(ctx, request)?;
    let origin = finite_vector(ctx, request.get("origin")?, "non-finite ray origin")?;
    let direction = ray_direction(finite_vector(ctx, request.get("direction")?, "non-finite ray direction")?)
        .ok_or_else(|| Exception::throw_range(ctx, "ray direction must be nonzero"))?;
    let distance = request.get::<_, f64>("maxDistance")?;
    let max_distance = distance as f32;
    if !max_distance.is_finite() || distance < 0.0 {
        return Err(Exception::throw_range(ctx, "ray distance must be finite and nonnegative"));
    }
    let (include_sensors, include_solids, layer_mask, exclude_entity) = options(ctx, &request, owner, true)?
        .ok_or_else(|| Exception::throw_type(ctx, "expected ray options"))?;
    let raw_options: Value = request.get("options")?;
    let solid = if raw_options.is_undefined() { true } else {
        let value: Value = Object::from_js(ctx, raw_options)?.get("solid")?;
        if value.is_undefined() { true } else { value.as_bool().ok_or_else(|| Exception::throw_type(ctx, "solid must be boolean"))? }
    };
    let filter = ScriptQueryFilter2D { layer_mask, include_sensors, include_solids, exclude_entity };
    let query = ScriptRayQuery2D { origin, direction, max_distance, solid, filter };
    let Some(hit) = read_ray(scope, query) else { return Ok(Value::new_null(ctx.clone())); };
    let result = Object::new(ctx.clone())?;
    result.set("entity", entity_object(ctx, hit.entity)?)?;
    result.set("toi", hit.toi)?;
    result.set("point", array(ctx, hit.point)?)?;
    result.set("normal", array(ctx, hit.normal)?)?;
    result.set("isSensor", hit.is_sensor)?;
    Ok(result.into_value())
}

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

/// Opaque snapshot reference supplied by the active script host adapter.
pub struct ScriptColliderDistanceRef2D(Box<dyn std::any::Any>);

impl ScriptColliderDistanceRef2D {
    pub fn new(reference: impl std::any::Any) -> Self { Self(Box::new(reference)) }
    pub fn downcast_ref<T: std::any::Any>(&self) -> Option<&T> { self.0.downcast_ref() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptColliderDistance2D {
    pub is_valid: bool,
    pub is_overlapped: bool,
    pub point_a: [f32; 2],
    pub point_b: [f32; 2],
    pub normal: [f32; 2],
    pub distance: f32,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod distance {
    use super::*;
    use crate::{host_api::{array, parse_target}, physics_3d::RaycastScope};
    use rquickjs::{Class, Ctx, Error, JsLifetime, Object, Value, class::{JsClass, Readable, Trace, Tracer}, function::Constructor};

    // SAFETY: the erased reference is 'static and never contains JS values.
    unsafe impl<'js> JsLifetime<'js> for ScriptColliderDistanceRef2D {
        type Changed<'to> = Self;
    }

    impl<'js> Trace<'js> for ScriptColliderDistanceRef2D {
        fn trace<'a>(&self, _: Tracer<'a, 'js>) {}
    }

    impl<'js> JsClass<'js> for ScriptColliderDistanceRef2D {
        const NAME: &'static str = "ColliderDistanceRef2D";
        type Mutable = Readable;

        fn constructor(_: &Ctx<'js>) -> rquickjs::Result<Option<Constructor<'js>>> { Ok(None) }
    }

    pub(crate) fn reference<'js>(scope: &RaycastScope, ctx: &Ctx<'js>, value: Option<Value<'js>>) -> rquickjs::Result<Value<'js>> {
        let Some(value) = value else { return Ok(Value::new_null(ctx.clone())); };
        let target = match parse_target(ctx, value, None) {
            Ok(target) => target,
            Err(Error::Exception) => { ctx.catch(); None }
            Err(Error::FromJs { .. }) => None,
            Err(error) => return Err(error),
        };
        let reference = target.and_then(|entity| scope.read(|world, adapter| adapter.collider_distance_ref_2d(world, entity)).flatten());
        match reference {
            Some(reference) => Ok(Class::instance(ctx.clone(), reference)?.into_value()),
            None => Ok(Value::new_null(ctx.clone())),
        }
    }

    pub(crate) fn query<'js>(scope: &RaycastScope, ctx: &Ctx<'js>, a: Option<Value<'js>>, b: Option<Value<'js>>) -> rquickjs::Result<Value<'js>> {
        let reference = |value: Option<Value<'js>>| value.and_then(|value| Class::<ScriptColliderDistanceRef2D>::from_value(&value).ok());
        let hit = match (reference(a), reference(b)) {
            (Some(a), Some(b)) => scope.read(|world, adapter| adapter.collider_distance_2d(world, &a.borrow(), &b.borrow())).unwrap_or_default(),
            _ => ScriptColliderDistance2D::default(),
        };
        let object = Object::new(ctx.clone())?;
        object.set("isValid", hit.is_valid)?;
        object.set("isOverlapped", hit.is_overlapped)?;
        object.set("pointA", array(ctx, hit.point_a)?)?;
        object.set("pointB", array(ctx, hit.point_b)?)?;
        object.set("normal", array(ctx, hit.normal)?)?;
        object.set("distance", hit.distance)?;
        Ok(object.into_value())
    }
}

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
    if !origin.into_iter().chain(size).chain(direction).chain([angle_degrees, max_distance]).all(f32::is_finite) { return Ok(None); }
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
