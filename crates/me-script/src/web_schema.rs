use crate::{LoadedScriptModule, ScriptEntityRef, ScriptFieldSchema, ScriptFieldType, ScriptFieldValue, ScriptSchema};
use crate::host_api::{MAX_TEXT_BYTES, truncate_utf8};
use crate::schema::{is_valid_script_field_name as valid_field_name, parse_component_type, validate_data_schema};
use crate::web_value::*;
use js_sys::{Array, Object};
use wasm_bindgen::{JsCast, JsValue};

pub(crate) fn extract(template: &JsValue, source: LoadedScriptModule) -> JsResult<ScriptSchema> {
    let declarations = get(template, "fields")?;
    let mut fields = Vec::new();
    if !declarations.is_undefined() {
        if !declarations.is_object() || Array::is_array(&declarations) || declarations.is_function() {
            return Err(type_error("behavior fields must be an object"));
        }
        for name in Object::keys(declarations.unchecked_ref::<Object>()).iter() {
            let name = string(&name)?;
            if !valid_field_name(&name) { return Err(type_error(&format!("invalid script field name {name:?}"))); }
            let definition = get(&declarations, &name)?;
            let kind = string(&get(&definition, "type")?)?;
            let default = parse_default(&kind, &get(&definition, "default")?)?;
            let field_type = ScriptFieldType::of(&default);
            let data_schema = get(&definition, "dataSchema")?;
            let data_schema = if data_schema.is_undefined() { None } else {
                Some(data_schema.as_string().ok_or_else(|| type_error("dataSchema must be a string"))?)
            };
            validate_data_schema(field_type, data_schema.as_deref(), &default).map_err(type_error)?;
            let component = get(&definition, "componentType")?;
            let component_type = if component.is_undefined() { None } else {
                let component = component.as_string().ok_or_else(|| type_error("componentType must be a string"))?;
                Some(parse_component_type(&component, template.is_function(), field_type, &default).map_err(type_error)?)
            };
            fields.push(ScriptFieldSchema { name, field_type, default, data_schema, component_type, inspector: Default::default() });
        }
    }
    Ok(ScriptSchema { module_specifier: source.module_specifier, content_blake3: source.content_blake3, fields })
}

fn parse_default(kind: &str, value: &JsValue) -> JsResult<ScriptFieldValue> {
    use ScriptFieldValue as Field;
    let absent = value.is_undefined();
    if let Some(list) = ScriptFieldType::parse(kind) && let Some(element) = list.element_type() {
        let mut result = list.empty_value();
        if !absent {
            if !Array::is_array(value) { return Err(type_error("expected a list field default")); }
            let array = value.unchecked_ref::<Array>();
            let len = array.length();
            if len as usize > crate::MAX_SCRIPT_LIST_LEN { return Err(range_error("script list exceeds the item limit")); }
            for i in 0..len {
                let item = array.get(i);
                if item.is_undefined() || item.as_f64().is_some_and(|n| !element.valid_list_number(n))
                    || (element == ScriptFieldType::Asset && (Array::is_array(&item) || item.is_function())) {
                    return Err(type_error("invalid list element"));
                }
                if !result.list_push(parse_default(element.as_str(), &item)?) { return Err(type_error("invalid list element")); }
            }
        }
        return Ok(result);
    }
    Ok(match kind {
        "bool" => Field::Bool(!absent && boolean(value)?),
        "i32" => Field::I32(if absent { 0 } else { value.as_f64().ok_or_else(|| type_error("invalid i32 default"))? as i32 }),
        "f32" => Field::F32(if absent { 0.0 } else { finite_or(value.as_f64().ok_or_else(|| type_error("invalid f32 default"))? as f32, 0.0) }),
        "vec2" => Field::Vec2(default_vector(value, [0.0; 2])?),
        "vec3" => Field::Vec3(default_vector(value, [0.0; 3])?),
        "color" => Field::Color(default_vector(value, [1.0; 4])?.map(|value| value.clamp(0.0, 1.0))),
        "string" => Field::Str(if absent { String::new() } else { truncate_utf8(string(value)?, MAX_TEXT_BYTES) }),
        "entity" => Field::EntityRef(if absent || value.is_null() { ScriptEntityRef::Unassigned } else {
            let id = number(value)?;
            if id.fract() != 0.0 || !(0.0..=9_007_199_254_740_991.0).contains(&id) { return Err(range_error("invalid stable entity ID")); }
            ScriptEntityRef::Entity(id as u64)
        }),
        "asset" if absent || value.is_null() => Field::AssetRef { guid: None, path: String::new() },
        "asset" => {
            let guid = get(value, "guid")?;
            let guid = if guid.is_null() || guid.is_undefined() { None } else {
                Some(string(&guid)?.parse().map_err(|_| type_error("invalid asset GUID"))?)
            };
            let path = get(value, "path")?;
            let path = if path.is_null() || path.is_undefined() { String::new() } else { string(&path)? };
            let path = if path.is_empty() { path } else {
                crate::loader::validate_project_path(&path).map_err(|fault| type_error(&fault.message))?
            };
            Field::AssetRef { guid, path }
        }
        _ => return Err(type_error(&format!("unknown script field type {kind:?}"))),
    })
}

fn default_vector<const N: usize>(value: &JsValue, mut fallback: [f32; N]) -> JsResult<[f32; N]> {
    if value.is_undefined() { return Ok(fallback); }
    if !Array::is_array(value) { return Err(type_error("expected an array field default")); }
    let values = Array::from(value);
    if values.length() as usize != N { return Err(range_error("incorrect vector default length")); }
    for (i, part) in fallback.iter_mut().enumerate() {
        let value = values.get(i as u32).as_f64().ok_or_else(|| type_error("invalid vector field default"))? as f32;
        *part = finite_or(value, *part);
    }
    Ok(fallback)
}

fn finite_or(value: f32, fallback: f32) -> f32 { if value.is_finite() { value } else { fallback } }
