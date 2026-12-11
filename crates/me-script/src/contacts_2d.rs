use crate::{ScriptColliderSlot2D, physics_3d::RaycastScope};
use me_ecs::Entity;

#[derive(Clone, Copy, Debug)]
pub struct ScriptContactQuery2D {
    pub self_slot: Option<ScriptColliderSlot2D>,
    pub other_entity: Option<Entity>,
    pub layer_mask: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct ScriptContactPoint2D {
    pub self_entity: Entity,
    pub self_slot: ScriptColliderSlot2D,
    pub other_entity: Entity,
    pub other_slot: ScriptColliderSlot2D,
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub separation: f32,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn quickjs<'js>(scope: &RaycastScope, ctx: &rquickjs::Ctx<'js>, target: Option<rquickjs::Value<'js>>,
    other: Option<rquickjs::Value<'js>>, settings: Option<rquickjs::Value<'js>>) -> rquickjs::Result<rquickjs::Value<'js>>
{
    use crate::host_api::{entity_object, parse_target};
    use rquickjs::{Array, Object, Value};

    let output = Array::new(ctx.clone())?;
    // host_api.js passes validated plain values. An omitted settings array represents invalid input.
    let Some(settings) = settings.and_then(Value::into_array) else { return Ok(output.into_value()); };
    let Some(target) = target else { return Ok(output.into_value()); };
    let Some(entity) = parse_target(ctx, target, None)? else { return Ok(output.into_value()); };
    let mut other_entity = None;
    if let Some(other) = other.filter(|value| !value.is_undefined()) {
        other_entity = parse_target(ctx, other, None)?;
        if other_entity.is_none() { return Ok(output.into_value()); }
    }
    let self_slot = match settings.len() {
        2 => Some(ScriptColliderSlot2D::Single),
        3 => Some(ScriptColliderSlot2D::Chunk([settings.get(1)?, settings.get(2)?])),
        _ => None,
    };
    let query = ScriptContactQuery2D { self_slot, other_entity, layer_mask: settings.get(0)? };
    let slot = |slot| -> rquickjs::Result<Object<'js>> {
        let value = Object::new(ctx.clone())?;
        match slot {
            ScriptColliderSlot2D::Single => value.set("kind", "single")?,
            ScriptColliderSlot2D::Chunk([x, y]) => { value.set("kind", "chunk")?; value.set("x", x)?; value.set("y", y)?; }
        }
        Ok(value)
    };
    for (index, hit) in scope.read(|world, adapter| adapter.get_contacts_2d(world, entity, query)).unwrap_or_default().into_iter().enumerate() {
        let value = Object::new(ctx.clone())?;
        value.set("selfEntity", entity_object(ctx, hit.self_entity)?)?;
        value.set("selfSlot", slot(hit.self_slot)?)?;
        value.set("otherEntity", entity_object(ctx, hit.other_entity)?)?;
        value.set("otherSlot", slot(hit.other_slot)?)?;
        value.set("point", hit.point.to_vec())?;
        value.set("normal", hit.normal.to_vec())?;
        value.set("separation", hit.separation)?;
        output.set(index, value)?;
    }
    Ok(output.into_value())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web(scope: &RaycastScope, target: &wasm_bindgen::JsValue, other: &wasm_bindgen::JsValue,
    settings: &wasm_bindgen::JsValue) -> crate::web_value::JsResult<wasm_bindgen::JsValue>
{
    use crate::web_value::{array, entity, object, parse_entity};
    use js_sys::Array;
    use wasm_bindgen::JsValue;

    let output = Array::new();
    if !Array::is_array(settings) { return Ok(output.into()); }
    let Some(target) = parse_entity(target, None)? else { return Ok(output.into()); };
    let other_entity = parse_entity(other, None)?;
    if !other.is_undefined() && other_entity.is_none() { return Ok(output.into()); }
    let settings = Array::from(settings);
    let number = |index| settings.get(index).as_f64().expect("validated contact query setting");
    let self_slot = match settings.length() {
        2 => Some(ScriptColliderSlot2D::Single),
        3 => Some(ScriptColliderSlot2D::Chunk([number(1) as i32, number(2) as i32])),
        _ => None,
    };
    let query = ScriptContactQuery2D { self_slot, other_entity, layer_mask: number(0) as u32 };
    let slot = |slot| match slot {
        ScriptColliderSlot2D::Single => object([("kind", JsValue::from_str("single"))]),
        ScriptColliderSlot2D::Chunk([x, y]) => object([("kind", JsValue::from_str("chunk")), ("x", x.into()), ("y", y.into())]),
    };
    for hit in scope.read(|world, adapter| adapter.get_contacts_2d(world, target, query)).unwrap_or_default() {
        output.push(&object([("selfEntity", entity(hit.self_entity)), ("selfSlot", slot(hit.self_slot)?),
            ("otherEntity", entity(hit.other_entity)), ("otherSlot", slot(hit.other_slot)?),
            ("point", array(hit.point)), ("normal", array(hit.normal)), ("separation", hit.separation.into())])?);
    }
    Ok(output.into())
}
