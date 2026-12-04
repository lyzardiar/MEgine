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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dispatch<'js>(scope: &crate::physics_3d::RaycastScope, ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>, owner: Option<Entity>) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::{host_api::{array, entity_object}, physics_3d::parse_query_filter};
    use rquickjs::{Array, FromJs, Object, Value};

    let request = Object::from_js(ctx, value)?;
    let vector = |key| -> rquickjs::Result<Option<[f32; 2]>> {
        let value: Array = request.get(key)?;
        if value.len() != 2 { return Ok(None); }
        Ok(Some([value.get::<f64>(0)? as f32, value.get::<f64>(1)? as f32]))
    };
    let (Some(origin), Some(size), Some(direction)) = (vector("origin")?, vector("size")?, vector("direction")?)
        else { return Ok(Value::new_null(ctx.clone())); };
    let angle_degrees = request.get::<_, f64>("angleDegrees")? as f32;
    let distance = request.get::<_, f64>("maxDistance")?;
    let max_distance = distance as f32;
    if distance < 0.0 { return Ok(Value::new_null(ctx.clone())); }
    let options: Value = request.get("options")?;
    let (include_sensors, include_solids, layer_mask, exclude_entity) = if options.is_undefined() { (false, true, u32::MAX, None) }
        else { parse_query_filter(ctx, &Object::from_js(ctx, options)?, owner)? };
    let query = ScriptBoxCastQuery2D { origin, size, angle_degrees, direction, max_distance, layer_mask, include_sensors, include_solids, exclude_entity };
    let Some(hit) = scope.query(|world, adapter| adapter.box_cast_2d(world, query).map(|hit| (hit.entity, hit)))
        else { return Ok(Value::new_null(ctx.clone())); };
    let object = Object::new(ctx.clone())?;
    object.set("entity", entity_object(ctx, hit.entity)?)?;
    object.set("distance", hit.distance)?;
    object.set("center", array(ctx, hit.center)?)?;
    object.set("normal", array(ctx, hit.normal)?)?;
    object.set("isSensor", hit.is_sensor)?;
    Ok(object.into_value())
}
