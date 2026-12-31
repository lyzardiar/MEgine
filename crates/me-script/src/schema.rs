use crate::{ScriptEntityRef, ScriptFault, ScriptFieldEntry, ScriptFieldValue, host_api::{MAX_TEXT_BYTES, truncate_utf8}, loader::validate_project_path};
#[cfg(not(target_arch = "wasm32"))]
use crate::{CachedTsTranspileLoader, LoadedScriptModule, ScriptError, ScriptSourceLoader, vm::QuickJsVm};
#[cfg(not(target_arch = "wasm32"))]
use me_base::AssetGuid;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, Object, Value};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::{path::Path, str::FromStr, sync::Arc};

mod types;
pub use types::{ScriptComponentType, ScriptFieldType};

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptFieldSchema {
    pub name: String,
    pub field_type: ScriptFieldType,
    pub default: ScriptFieldValue,
    /// Required project data schema for a typed asset field.
    pub data_schema: Option<String>,
    /// Native component resolved from the saved entity reference.
    pub component_type: Option<ScriptComponentType>,
    pub inspector: ScriptFieldInspector,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptFieldInspector {
    pub label: Option<String>,
    pub group: Option<String>,
    pub tooltip: Option<String>,
    pub read_only: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl ScriptFieldSchema {
    pub fn inspector_label(&self) -> &str { self.inspector.label.as_deref().unwrap_or(&self.name) }
}

impl ScriptFieldInspector {
    pub fn accepts(&self, value: &ScriptFieldValue) -> bool {
        if self.min.is_none() && self.max.is_none() { return true; }
        let number = match value {
            ScriptFieldValue::I32(value) => f64::from(*value),
            ScriptFieldValue::F32(value) => f64::from(*value),
            _ => return false,
        };
        number.is_finite() && self.min.is_none_or(|min| number >= min) && self.max.is_none_or(|max| number <= max)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptSchema {
    pub module_specifier: String,
    pub content_blake3: [u8; 32],
    pub fields: Vec<ScriptFieldSchema>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptFieldStatus { Default, Override, Orphaned, TypeMismatch }

impl ScriptSchema {
    pub fn field_status(&self, name: &str, saved: Option<&ScriptFieldValue>) -> ScriptFieldStatus {
        match (self.fields.iter().find(|field| field.name == name), saved) {
            (None, _) => ScriptFieldStatus::Orphaned,
            (Some(_), None) => ScriptFieldStatus::Default,
            (Some(field), Some(value)) if field.field_type != ScriptFieldType::of(value) => ScriptFieldStatus::TypeMismatch,
            (Some(field), Some(value)) if &field.default == value => ScriptFieldStatus::Default,
            (Some(_), Some(_)) => ScriptFieldStatus::Override,
        }
    }

    pub(crate) fn validate_data_overrides(&self, saved: &[ScriptFieldEntry]) -> Result<(), ScriptFault> {
        for field in self.fields.iter().filter(|field| field.data_schema.is_some() || field.component_type.is_some() || field.field_type.element_type().is_some()) {
            let mut entries = saved.iter().filter(|entry| entry.name == field.name);
            if let Some(entry) = entries.next() && entry.value.list_len().is_some_and(|n| n > crate::MAX_SCRIPT_LIST_LEN) {
                return Err(self.invalid_saved_field(&field.name, "saved list exceeds the item limit"));
            }
            if entries.next().is_some() {
                return Err(self.invalid_saved_field(&field.name, "duplicate saved field"));
            }
        }
        Ok(())
    }

    fn invalid_saved_field(&self, name: &str, reason: &str) -> ScriptFault {
        ScriptFault::new(crate::ScriptFaultKind::ModuleEval, &self.module_specifier, format!("Field {name}: {reason}"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn merge_for_reload(&self, saved: &[ScriptFieldEntry]) -> Result<Vec<ScriptFieldEntry>, ScriptFault> {
        self.fields.iter().map(|field| {
            let mut entries = saved.iter().filter(|entry| entry.name == field.name);
            let value = if let Some(entry) = entries.next() {
                let invalid = |reason| self.invalid_saved_field(&field.name, reason);
                if entries.next().is_some() { return Err(invalid("duplicate saved field")); }
                if ScriptFieldType::of(&entry.value) != field.field_type { return Err(invalid("saved value does not match the new Schema type")); }
                if field.data_schema.is_some() { entry.value.clone() } else {
                    let (value, repaired) = sanitize(&entry.value, &field.default);
                    if repaired { return Err(invalid("saved value violates the new Schema constraints")); }
                    value
                }
            } else { field.default.clone() };
            Ok(ScriptFieldEntry { name: field.name.clone(), value })
        }).collect()
    }

    pub(crate) fn merged(&self, saved: &[ScriptFieldEntry]) -> (Vec<ScriptFieldEntry>, Vec<String>) {
        let mut messages = Vec::new();
        let saved: HashMap<_, _> = saved.iter().map(|entry| (entry.name.as_str(), &entry.value)).collect();
        let fields = self.fields.iter().map(|field| {
            let name = field.name.clone();
            let value = match saved.get(name.as_str()).copied() {
                Some(value) if field.data_schema.is_some() => value.clone(),
                Some(value) if field.field_type == ScriptFieldType::of(value) => {
                    let (value, repaired) = sanitize(value, &field.default);
                    if repaired { messages.push(format!("Field {name}: invalid saved value repaired for this instance")); }
                    value
                }
                Some(value) => {
                    let old_type = ScriptFieldType::of(value).as_str();
                    let new_type = field.field_type.as_str();
                    messages.push(format!("Field {name}: saved {old_type}, declared {new_type}, using {:?}", field.default));
                    field.default.clone()
                }
                None => field.default.clone(),
            };
            ScriptFieldEntry { name, value }
        }).collect();
        (fields, messages)
    }
}

#[cfg(not(target_arch = "wasm32"))]
type CachedSchema = ([u8; 32], Result<ScriptSchema, ScriptFault>);

/// A project-scoped inspector cache. Queries always read the current source before using the cache.
#[cfg(not(target_arch = "wasm32"))]
pub struct ScriptSchemaCache {
    loader: Arc<dyn ScriptSourceLoader>,
    entries: HashMap<String, CachedSchema>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptSchemaCache {
    pub fn new(project_root: &Path) -> Result<Self, ScriptError> {
        Ok(Self::with_loader(Arc::new(CachedTsTranspileLoader::new(project_root)?)))
    }

    pub fn with_loader(loader: Arc<dyn ScriptSourceLoader>) -> Self {
        Self { loader, entries: HashMap::new() }
    }

    pub fn query(&mut self, guid: Option<AssetGuid>, path: &str) -> Result<ScriptSchema, ScriptError> {
        let source = self.loader.load(guid, path)?;
        let key = source.module_specifier.clone();
        let hash = source.content_blake3;
        if let Some((cached_hash, previous)) = self.entries.get(&key)
            && *cached_hash == hash
        {
            return previous.clone().map_err(Into::into);
        }
        let (result, imported) = QuickJsVm::extract_schema(self.loader.clone(), source)?;
        let result = result.map_err(|mut fault| { fault.map_stack(&self.loader); fault });
        // Imports can change without changing the entry hash, so reevaluate those modules.
        if imported {
            self.entries.remove(&key);
        } else {
            self.entries.insert(key, (hash, result.clone()));
        }
        result.map_err(Into::into)
    }

    pub fn clear(&mut self) { self.entries.clear(); }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn query_script_schema(project_root: &Path, guid: Option<AssetGuid>, path: &str) -> Result<ScriptSchema, ScriptError> {
    ScriptSchemaCache::new(project_root)?.query(guid, path)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn extract<'js>(ctx: &Ctx<'js>, behavior: &Object<'js>, source: &LoadedScriptModule, phase: &mut crate::ScriptFaultKind) -> rquickjs::Result<ScriptSchema> {
    let exported: Value = behavior.get("fields")?;
    let mut fields = Vec::new();
    if !exported.is_undefined() {
        let declarations = exported.as_object().filter(|object| !object.is_array() && !object.is_function())
            .ok_or_else(|| Exception::throw_type(ctx, "behavior fields must be an object"))?;
        for field in declarations.props::<String, Object>() {
            let (name, definition) = field?;
            let data_schema: Value = definition.get("dataSchema").map_err(|error| {
                if !error.is_exception() { return error; }
                let thrown = ctx.catch();
                if definition.contains_key("dataSchema").unwrap_or(false) { *phase = crate::ScriptFaultKind::InvalidDataSchema; }
                ctx.throw(thrown)
            })?;
            if !data_schema.is_undefined() { *phase = crate::ScriptFaultKind::InvalidDataSchema; }
            if !is_valid_script_field_name(&name) { return Err(Exception::throw_type(ctx, &format!("invalid script field name {name:?}"))); }
            let field_type_name: String = definition.get("type")?;
            let value: Value = definition.get("default")?;
            let (field_type, default) = parse_default(ctx, &field_type_name, value)?;
            let data_schema = if data_schema.is_undefined() { None } else {
                Some(data_schema.as_string().ok_or_else(|| Exception::throw_type(ctx, "dataSchema must be a string"))?.to_string()?)
            };
            validate_data_schema(field_type, data_schema.as_deref(), &default).map_err(|message| Exception::throw_type(ctx, message))?;
            *phase = crate::ScriptFaultKind::ModuleEval;
            let component: Value = definition.get("componentType")?;
            let component_type = if component.is_undefined() { None } else {
                let component = component.as_string().ok_or_else(|| Exception::throw_type(ctx, "componentType must be a string"))?.to_string()?;
                Some(parse_component_type(&component, behavior.is_function(), field_type, &default)
                    .map_err(|message| Exception::throw_type(ctx, message))?)
            };
            let inspector = parse_inspector(ctx, definition.get("inspector")?, &default)?;
            fields.push(ScriptFieldSchema { name, field_type, default, data_schema, component_type, inspector });
        }
    }
    Ok(ScriptSchema { module_specifier: source.module_specifier.clone(), content_blake3: source.content_blake3, fields })
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_inspector<'js>(ctx: &Ctx<'js>, value: Value<'js>, default: &ScriptFieldValue) -> rquickjs::Result<ScriptFieldInspector> {
    if value.is_undefined() { return Ok(ScriptFieldInspector::default()); }
    let object = value.as_object().filter(|object| !object.is_array() && !object.is_function())
        .ok_or_else(|| Exception::throw_type(ctx, "inspector must be an object"))?;
    let text = |key: &str| -> rquickjs::Result<Option<String>> {
        let value: Value = object.get(key)?;
        if value.is_undefined() { return Ok(None); }
        let text = value.as_string().ok_or_else(|| Exception::throw_type(ctx, &format!("inspector.{key} must be a string")))?.to_string()?;
        Ok((!text.trim().is_empty()).then_some(text))
    };
    let number = |key: &str| -> rquickjs::Result<Option<f64>> {
        let value: Value = object.get(key)?;
        if value.is_undefined() { return Ok(None); }
        let number = value.as_number().filter(|number| number.is_finite()).ok_or_else(|| Exception::throw_type(ctx, &format!("inspector.{key} must be a finite number")))?;
        match default {
            ScriptFieldValue::I32(_) if number.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number) => Ok(Some(number)),
            ScriptFieldValue::F32(_) if (number as f32).is_finite() => Ok(Some(number)),
            _ => Err(Exception::throw_range(ctx, &format!("inspector.{key} requires a bound representable by the field's i32 or f32 type"))),
        }
    };
    let read_only: Value = object.get("readOnly")?;
    let read_only = if read_only.is_undefined() { false } else { read_only.as_bool().ok_or_else(|| Exception::throw_type(ctx, "inspector.readOnly must be a boolean"))? };
    let min = number("min")?;
    let max = number("max")?;
    if min.zip(max).is_some_and(|(min, max)| min > max) { return Err(Exception::throw_range(ctx, "inspector.min must be less than or equal to inspector.max")); }
    let normalize = |bound: f64| if matches!(default, ScriptFieldValue::F32(_)) { f64::from(bound as f32) } else { bound };
    let inspector = ScriptFieldInspector { label: text("label")?, group: text("group")?, tooltip: text("tooltip")?, read_only, min: min.map(normalize), max: max.map(normalize) };
    if !inspector.accepts(default) { return Err(Exception::throw_range(ctx, "field default must be within the inspector range")); }
    Ok(inspector)
}

pub(crate) fn validate_data_schema(field_type: ScriptFieldType, schema: Option<&str>, default: &ScriptFieldValue) -> Result<(), &'static str> {
    let Some(schema) = schema else { return Ok(()); };
    if field_type != ScriptFieldType::Asset { return Err("dataSchema requires an asset field"); }
    if !me_asset::project_data::typed::valid_name(schema) { return Err("invalid dataSchema name"); }
    if let ScriptFieldValue::AssetRef { guid, path } = default {
        if guid.map_or(!path.is_empty(), |guid| guid.is_zero()) { return Err("typed data asset default requires a nonzero GUID"); }
    }
    Ok(())
}

pub(crate) fn parse_component_type(name: &str, is_class: bool, field_type: ScriptFieldType, default: &ScriptFieldValue) -> Result<ScriptComponentType, &'static str> {
    let component = ScriptComponentType::parse(name).ok_or("unsupported componentType")?;
    if !is_class { return Err("componentType requires a Behaviour class"); }
    if field_type != ScriptFieldType::Entity { return Err("componentType requires an entity field"); }
    if !matches!(default, ScriptFieldValue::EntityRef(ScriptEntityRef::Unassigned)) { return Err("componentType requires a null default"); }
    Ok(component)
}

/// Whether a name can identify an exported script field.
pub fn is_valid_script_field_name(name: &str) -> bool {
    let mut chars = name.bytes();
    let identifier = |value: u8| value.is_ascii_alphabetic() || value == b'_' || value == b'$';
    name.len() <= 64 && chars.next().is_some_and(identifier) && chars.all(|value| identifier(value) || value.is_ascii_digit())
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_default<'js>(ctx: &Ctx<'js>, kind: &str, value: Value<'js>) -> rquickjs::Result<(ScriptFieldType, ScriptFieldValue)> {
    use ScriptFieldValue as Field;
    let absent = value.is_undefined();
    let invalid = || Exception::throw_type(ctx, &format!("invalid {kind} field default"));
    if let Some(list) = ScriptFieldType::parse(kind) && let Some(element) = list.element_type() {
        let mut result = list.empty_value();
        if !absent {
            let array = value.into_array().ok_or_else(invalid)?;
            let len = array.len();
            if len > crate::MAX_SCRIPT_LIST_LEN { return Err(Exception::throw_range(ctx, "script list exceeds the item limit")); }
            for i in 0..len {
                let item: Value = array.get(i)?;
                if item.is_undefined() || item.as_number().is_some_and(|n| !element.valid_list_number(n))
                    || (element == ScriptFieldType::Asset && (item.is_array() || item.is_function())) { return Err(invalid()); }
                let (_, item) = parse_default(ctx, element.as_str(), item)?;
                if !result.list_push(item) { return Err(invalid()); }
            }
        }
        return Ok((list, result));
    }
    let default = match kind {
        "bool" => Field::Bool(if absent { false } else { value.as_bool().ok_or_else(invalid)? }),
        "i32" => {
            let number = if absent { 0.0 } else { value.as_number().ok_or_else(invalid)? };
            Field::I32(number as i32)
        }
        "f32" => {
            Field::F32(if absent { 0.0 } else { finite_or(value.as_number().ok_or_else(invalid)? as f32, 0.0) })
        }
        "vec2" => Field::Vec2(default_vector(ctx, value, [0.0; 2])?),
        "vec3" => Field::Vec3(default_vector(ctx, value, [0.0; 3])?),
        "color" => Field::Color(default_vector(ctx, value, [1.0; 4])?.map(|value| value.clamp(0.0, 1.0))),
        "string" => Field::Str(if absent { String::new() } else { truncate_utf8(value.as_string().ok_or_else(invalid)?.to_string()?, MAX_TEXT_BYTES) }),
        "entity" => {
            let entity = if absent || value.is_null() {
                ScriptEntityRef::Unassigned
            } else {
                let id = value.as_number().filter(|number| (0.0..=9_007_199_254_740_991.0).contains(number) && number.fract() == 0.0)
                    .ok_or_else(invalid)?;
                ScriptEntityRef::Entity(id as u64)
            };
            Field::EntityRef(entity)
        }
        "asset" => {
            if absent || value.is_null() {
                Field::AssetRef { guid: None, path: String::new() }
            } else {
                let object = value.as_object().ok_or_else(invalid)?;
                let guid: Option<String> = object.get("guid")?;
                let guid = guid.map(|guid| AssetGuid::from_str(&guid)).transpose().map_err(|_| invalid())?;
                let path: Option<String> = object.get("path")?;
                let path = path.unwrap_or_default();
                let path = if path.is_empty() { path } else { validate_project_path(&path).map_err(|fault| Exception::throw_type(ctx, &fault.message))? };
                Field::AssetRef { guid, path }
            }
        }
        _ => return Err(Exception::throw_type(ctx, &format!("unknown script field type {kind:?}"))),
    };
    Ok((ScriptFieldType::of(&default), default))
}

#[cfg(not(target_arch = "wasm32"))]
fn default_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, fallback: [f32; N]) -> rquickjs::Result<[f32; N]> {
    if value.is_undefined() { return Ok(fallback); }
    let array: Array = value.into_array().ok_or_else(|| Exception::throw_type(ctx, "field default must be an array"))?;
    if array.len() != N { return Err(Exception::throw_range(ctx, "incorrect field default length")); }
    let mut output = fallback;
    for (index, slot) in output.iter_mut().enumerate() {
        let value: f64 = array.get(index)?;
        *slot = finite_or(value as f32, *slot);
    }
    Ok(output)
}

fn sanitize(value: &ScriptFieldValue, fallback: &ScriptFieldValue) -> (ScriptFieldValue, bool) {
    use ScriptFieldValue as Field;
    if value.list_len().is_some_and(|len| len > crate::MAX_SCRIPT_LIST_LEN) { return (fallback.clone(), true); }
    match (value, fallback) {
        (Field::F32List(items), Field::F32List(defaults)) => {
            let cleaned = items.iter().enumerate().map(|(i, &v)| finite_or(v, defaults.get(i).copied().unwrap_or_default())).collect();
            (Field::F32List(cleaned), items.iter().any(|v| !v.is_finite()))
        }
        (Field::Vec2List(items), Field::Vec2List(defaults)) => sanitize_vectors(items, defaults, [0.0; 2], Field::Vec2List, false),
        (Field::Vec3List(items), Field::Vec3List(defaults)) => sanitize_vectors(items, defaults, [0.0; 3], Field::Vec3List, false),
        (Field::ColorList(items), Field::ColorList(defaults)) => sanitize_vectors(items, defaults, [1.0; 4], Field::ColorList, true),
        (Field::StringList(items), _) => {
            let repaired = items.iter().any(|s| s.len() > MAX_TEXT_BYTES);
            let values = items.iter().map(|s| truncate_utf8(s.clone(), MAX_TEXT_BYTES)).collect();
            (Field::StringList(values), repaired)
        }
        (Field::AssetList(items), Field::AssetList(defaults)) => {
            let mut repaired = false;
            let values = items.iter().enumerate().map(|(i, item)| {
                if item.path.is_empty() { return item.clone(); }
                match validate_project_path(&item.path) {
                    Ok(path) => crate::ScriptAssetItem { guid: item.guid, path },
                    Err(_) => { repaired = true; defaults.get(i).cloned().unwrap_or_default() }
                }
            }).collect();
            (Field::AssetList(values), repaired)
        }
        (Field::F32(value), Field::F32(fallback)) if !value.is_finite() => (Field::F32(*fallback), true),
        (Field::Vec2(value), Field::Vec2(fallback)) => {
            let result = sanitize_vector(*value, *fallback);
            (Field::Vec2(result), &result != value)
        }
        (Field::Vec3(value), Field::Vec3(fallback)) => {
            let result = sanitize_vector(*value, *fallback);
            (Field::Vec3(result), &result != value)
        }
        (Field::Color(value), Field::Color(fallback)) => {
            let result = sanitize_vector(*value, *fallback).map(|channel| channel.clamp(0.0, 1.0));
            (Field::Color(result), &result != value)
        }
        (Field::Str(value), _) if value.len() > MAX_TEXT_BYTES => (Field::Str(truncate_utf8(value.clone(), MAX_TEXT_BYTES)), true),
        (Field::AssetRef { guid, path }, _) if !path.is_empty() => match validate_project_path(path) {
            Ok(path) => (Field::AssetRef { guid: *guid, path }, false),
            Err(_) => (fallback.clone(), true),
        },
        _ => (value.clone(), false),
    }
}

fn sanitize_vectors<const N: usize>(items: &[[f32; N]], defaults: &[[f32; N]], empty: [f32; N],
    wrap: fn(Vec<[f32; N]>) -> ScriptFieldValue, clamp: bool) -> (ScriptFieldValue, bool) {
    let mut repaired = false;
    let values = items.iter().enumerate().map(|(i, &item)| {
        let clean = sanitize_vector(item, defaults.get(i).copied().unwrap_or(empty));
        let clean = if clamp { clean.map(|v| v.clamp(0.0, 1.0)) } else { clean };
        repaired |= clean != item;
        clean
    }).collect();
    (wrap(values), repaired)
}

fn sanitize_vector<const N: usize>(value: [f32; N], fallback: [f32; N]) -> [f32; N] {
    std::array::from_fn(|index| finite_or(value[index], fallback[index]))
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}
