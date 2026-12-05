use super::*;
use crate::host_api::{array, entity_object, parse_target};
use rquickjs::{Array, Ctx, Exception, FromJs, Function, IntoJs, Object, Value, function::This, object::{Filter, Property}};
use std::collections::HashSet;

pub(crate) fn is_write(op: &str) -> bool {
    !matches!(op, "getVirtualListCount" | "getVirtualRowIdentity" | "findRowChild")
}

pub(crate) fn decode<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>, extra: Value<'js>) -> rquickjs::Result<VirtualListCommand> {
    use VirtualListCommand::*;
    Ok(match op {
        "setVirtualListItems" => {
            let input = value.into_array().ok_or_else(|| Exception::throw_type(ctx, "items must be an array"))?;
            let len = array_len(ctx, &input)?;
            if len > MAX_SCRIPT_VIRTUAL_LIST_ITEMS { return Err(Exception::throw_range(ctx, "virtual list capacity exceeded")); }
            let mut items = Vec::with_capacity(len);
            let mut keys = HashSet::with_capacity(len);
            for index in 0..len {
                let item = record(ctx, input.get(index)?)?;
                if !keys.insert(item.key.clone()) { return Err(Exception::throw_range(ctx, "duplicate virtual row key")); }
                items.push(item);
            }
            Set(items)
        }
        "insertVirtualListItem" => Insert(index(ctx, &value)?, record(ctx, extra)?),
        "updateVirtualListItem" => Update(record(ctx, value)?),
        "removeVirtualListItem" => Remove(key(ctx, value)?),
        "moveVirtualListItem" => Move(key(ctx, value)?, index(ctx, &extra)?),
        "clearVirtualListItems" => Clear,
        "scrollVirtualListToOffset" => Scroll(VirtualListScrollTarget::Offset(f32_number(ctx, &value)?)),
        "scrollVirtualListToIndex" => Scroll(VirtualListScrollTarget::Index(index(ctx, &value)?, align(ctx, extra)?)),
        "scrollVirtualListToKey" => Scroll(VirtualListScrollTarget::Key(key(ctx, value)?, align(ctx, extra)?)),
        _ => return Err(Exception::throw_type(ctx, "unknown virtual list API")),
    })
}

/// Simulate membership across a callback's ordered writes without copying row payloads.
pub(crate) fn stage_keys(keys: &mut HashSet<String>, command: &VirtualListCommand) -> Result<(), &'static str> {
    match command {
        VirtualListCommand::Set(items) => *keys = items.iter().map(|item| item.key.clone()).collect(),
        VirtualListCommand::Insert(_, item) => {
            if keys.contains(&item.key) { return Err("duplicate virtual row key"); }
            if keys.len() >= MAX_SCRIPT_VIRTUAL_LIST_ITEMS { return Err("virtual list capacity exceeded"); }
            keys.insert(item.key.clone());
        }
        VirtualListCommand::Remove(key) => { keys.remove(key); }
        VirtualListCommand::Clear => keys.clear(),
        _ => {}
    }
    Ok(())
}

fn record<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<ScriptVirtualRowRecord> {
    if value.is_string() { return Ok(ScriptVirtualRowRecord { key: key(ctx, value)?, interactable: true, fields: BTreeMap::new() }); }
    let obj = value.into_object().ok_or_else(|| Exception::throw_type(ctx, "expected a virtual row record or string key"))?;
    let key = key(ctx, obj.get("key")?)?;
    let interactable: Value = obj.get("interactable")?;
    let interactable = interactable.is_undefined() || interactable.as_bool().ok_or_else(|| Exception::throw_type(ctx, "interactable must be boolean"))?;
    let input: Value = obj.get("fields")?;
    let mut fields = BTreeMap::new();
    if !input.is_undefined() {
        let input = input.into_object().filter(|value| !value.is_array()).ok_or_else(|| Exception::throw_type(ctx, "fields must be an object"))?;
        for property in input.own_props::<String, Value>(Filter::new().string().enum_only()) {
            let (name, value) = property?;
            fields.insert(name, field(ctx, value)?);
        }
    }
    Ok(ScriptVirtualRowRecord { key, interactable, fields })
}

fn field<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<ScriptVirtualRowValue> {
    use ScriptVirtualRowValue::*;
    if let Some(value) = value.as_bool() { return Ok(Bool(value)); }
    if value.is_string() { return Ok(Text(String::from_js(ctx, value)?)); }
    if let Some(number) = value.as_number() {
        if number.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number) { return Ok(I32(number as i32)); }
        return Ok(F32(f32_number(ctx, &value)?));
    }
    if let Some(array) = value.as_array() {
        if array_len(ctx, array)? != 4 { return Err(Exception::throw_type(ctx, "row color requires four numbers")); }
        let mut color = [0.; 4];
        for (index, channel) in color.iter_mut().enumerate() { *channel = f32_number(ctx, &array.get(index)?)?; }
        return Ok(Color(color));
    }
    let sprite = value.as_object().ok_or_else(|| Exception::throw_type(ctx, "unsupported virtual row field"))?;
    let guid: Value = sprite.get("guid")?;
    let guid = if guid.is_undefined() || guid.is_null() { None } else {
        Some(String::from_js(ctx, guid)?.parse().map_err(|_| Exception::throw_type(ctx, "invalid sprite GUID"))?)
    };
    let path = String::from_js(ctx, sprite.get("path")?)?;
    let slice_id: Value = sprite.get("sliceId")?;
    let slice_id = slice_id.as_number().filter(|n| n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(n))
        .ok_or_else(|| Exception::throw_range(ctx, "sprite sliceId must be a u32"))? as u32;
    Ok(Sprite { guid, path, slice_id })
}

fn key<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<String> {
    if !value.is_string() { return Err(Exception::throw_range(ctx, "virtual row key must be a string")); }
    let key = String::from_js(ctx, value).map_err(|_| Exception::throw_range(ctx, "virtual row key must be valid UTF-8"))?;
    if key.is_empty() || key.len() > 256 || key.contains('\0') {
        return Err(Exception::throw_range(ctx, "virtual row key must have 1–256 UTF-8 bytes without NUL"));
    }
    Ok(key)
}

fn array_len<'js>(ctx: &Ctx<'js>, array: &Array<'js>) -> rquickjs::Result<usize> {
    let length: Value = array.as_object().get("length")?;
    length.as_number().filter(|len| len.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(len))
        .map(|len| len as usize).ok_or_else(|| Exception::throw_range(ctx, "invalid array length"))
}

fn index<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<usize> { Ok(number(ctx, value)?.trunc() as usize) }

fn align<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<VirtualListScrollAlign> {
    use VirtualListScrollAlign::*;
    if value.is_undefined() { return Ok(Nearest); }
    match String::from_js(ctx, value)?.as_str() {
        "nearest" => Ok(Nearest), "start" => Ok(Start), "center" => Ok(Center), "end" => Ok(End),
        _ => Err(Exception::throw_range(ctx, "invalid virtual list scroll alignment")),
    }
}

fn number<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<f64> {
    let number = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))?;
    if number.is_finite() { Ok(number) } else { Err(Exception::throw_range(ctx, "number must be finite")) }
}

fn f32_number<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<f32> {
    let value = number(ctx, value)? as f32;
    if value.is_finite() { Ok(value) } else { Err(Exception::throw_range(ctx, "number exceeds f32 range")) }
}

pub(crate) fn read<'js>(ctx: &Ctx<'js>, scope: &crate::physics_3d::RaycastScope, op: &str, default: Option<Entity>, target: Value<'js>, extra: Value<'js>) -> rquickjs::Result<Value<'js>> {
    let Some(target) = parse_target(ctx, target, default)? else { return Ok(Value::new_null(ctx.clone())); };
    let result = match op {
        "getVirtualListCount" => scope.read(|world, adapter| adapter.virtual_list_count(world, target)).flatten().map(|n| (n as u32).into_js(ctx)).transpose()?,
        "getVirtualRowIdentity" => scope.read(|world, adapter| adapter.virtual_row_identity(world, target)).flatten().map(|identity| identity_object(ctx, &identity, true).map(Object::into_value)).transpose()?,
        "findRowChild" => {
            let name = String::from_js(ctx, extra)?;
            scope.read(|world, adapter| adapter.find_virtual_row_child(world, target, &name)).flatten().map(|entity| entity_object(ctx, entity).map(Object::into_value)).transpose()?
        }
        _ => unreachable!(),
    };
    Ok(result.unwrap_or_else(|| Value::new_null(ctx.clone())))
}

fn identity_object<'js>(ctx: &Ctx<'js>, identity: &ScriptVirtualRowIdentity, include_list: bool) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    if include_list { obj.set("listEntity", entity_object(ctx, identity.list_entity)?)?; }
    obj.set("rowEntity", entity_object(ctx, identity.row_entity)?)?;
    obj.set("key", identity.key.as_str())?;
    obj.set("index", identity.index as f64)?;
    obj.set("generation", identity.generation as f64)?;
    Ok(obj)
}

pub(crate) fn call<'js>(ctx: &Ctx<'js>, bridge: &Object<'js>, function: &Function<'js>, receiver: Object<'js>, arg: Object<'js>, identity: &ScriptVirtualRowIdentity, event: VirtualListRowEvent<'_>) -> rquickjs::Result<Value<'js>> {
    let freeze: Function = bridge.get("freeze")?;
    if matches!(event, VirtualListRowEvent::Recycle) {
        let row: Object = freeze.call((entity_object(ctx, identity.row_entity)?,))?;
        return function.call((This(receiver), arg, row, identity.key.as_str(), identity.generation as f64));
    }
    let obj = identity_object(ctx, identity, false)?;
    freeze.call::<_, Object>((obj.get::<_, Object>("rowEntity")?,))?;
    match event {
        VirtualListRowEvent::Bind { interactable, fields } => {
            obj.set("interactable", interactable)?;
            let payload = Object::new(ctx.clone())?;
            for (name, field) in fields {
                let value: Value = match field {
                    ScriptVirtualRowValue::Bool(value) => value.into_js(ctx)?,
                    ScriptVirtualRowValue::I32(value) => value.into_js(ctx)?,
                    ScriptVirtualRowValue::F32(value) => value.into_js(ctx)?,
                    ScriptVirtualRowValue::Text(value) => value.as_str().into_js(ctx)?,
                    ScriptVirtualRowValue::Color(value) => freeze.call::<_, Array>((array(ctx, *value)?,))?.into_value(),
                    ScriptVirtualRowValue::Sprite { guid, path, slice_id } => {
                        let sprite = Object::new(ctx.clone())?;
                        sprite.set("guid", guid.map(|guid| guid.to_string()))?;
                        sprite.set("path", path.as_str())?;
                        sprite.set("sliceId", *slice_id)?;
                        freeze.call::<_, Object>((sprite,))?.into_value()
                    }
                };
                payload.prop(name.as_str(), Property::from(value).enumerable())?;
            }
            obj.set("fields", freeze.call::<_, Object>((payload,))?)?;
        }
        VirtualListRowEvent::Click { control, control_name, click_count } => {
            control_properties(ctx, &obj, &freeze, control, control_name)?;
            obj.set("clickCount", click_count)?;
        }
        VirtualListRowEvent::ValueChanged { control, control_name, value } => {
            control_properties(ctx, &obj, &freeze, control, control_name)?;
            match value {
                VirtualListControlValue::Toggle(on) => obj.set("value", on)?,
                VirtualListControlValue::Slider(value) => obj.set("value", value)?,
                VirtualListControlValue::Dropdown { index, option_text } => {
                    obj.set("value", index)?;
                    obj.set("optionText", option_text)?;
                }
                VirtualListControlValue::InputText(text) => obj.set("value", text)?,
            }
        }
        VirtualListRowEvent::Recycle => unreachable!(),
    }
    function.call((This(receiver), arg, freeze.call::<_, Object>((obj,))?))
}

fn control_properties<'js>(ctx: &Ctx<'js>, obj: &Object<'js>, freeze: &Function<'js>, control: Entity, name: &str) -> rquickjs::Result<()> {
    obj.set("controlEntity", freeze.call::<_, Object>((entity_object(ctx, control)?,))?)?;
    obj.set("controlName", name)
}
