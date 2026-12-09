use me_ecs::Entity;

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
