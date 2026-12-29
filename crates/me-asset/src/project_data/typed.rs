//! Versioned scalar data shared by script consumers. Identity stays in the Raw sidecar.
use super::{AssetError, AssetGuid, MAX_BYTES, invalid, is_data_path, read_contained, visit_index};
use serde::{Deserialize, Deserializer, Serialize, de::{Error, MapAccess, Visitor}};
use serde_json::Value;
use std::{collections::BTreeMap, fmt, marker::PhantomData, path::Path};

pub const MAX_FIELDS: usize = 32;
pub const MAX_STRING_BYTES: usize = 4096;
pub const SUFFIX: &str = ".data.json";

pub fn is_typed_path(path: &str) -> bool {
    path.as_bytes().last_chunk::<{ SUFFIX.len() }>().is_some_and(|tail| tail.eq_ignore_ascii_case(SUFFIX.as_bytes())) && is_data_path(path)
}

pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 64 && !matches!(name, "__proto__" | "prototype" | "constructor")
        && bytes.next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_') && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
pub enum DataKind { Bool, I32, F32, String }

// A JSON object like {"bool": null} is a valid Serde unit variant, but not a field type.
impl TryFrom<String> for DataKind {
    type Error = String;
    fn try_from(name: String) -> Result<Self, Self::Error> {
        match name.as_str() {
            "bool" => Ok(Self::Bool),
            "i32" => Ok(Self::I32),
            "f32" => Ok(Self::F32),
            "string" => Ok(Self::String),
            _ => Err(format!("unknown field type {name:?}")),
        }
    }
}

impl DataKind {
    fn accepts(self, value: &Value) -> bool {
        match self {
            Self::Bool => value.is_boolean(),
            Self::I32 => value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
            Self::F32 => value.as_f64().is_some_and(|n| (n as f32).is_finite() && (n == 0.0 || n as f32 != 0.0)),
            Self::String => value.as_str().is_some_and(|s| s.len() <= MAX_STRING_BYTES),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataAsset {
    pub version: u32,
    pub schema: String,
    #[serde(deserialize_with = "unique_fields")]
    pub fields: BTreeMap<String, DataKind>,
    #[serde(deserialize_with = "unique_fields")]
    pub values: BTreeMap<String, Value>,
}

// JSON readers otherwise accept duplicate keys and silently keep the last value.
fn unique_fields<'de, D: Deserializer<'de>, T: Deserialize<'de>>(input: D) -> Result<BTreeMap<String, T>, D::Error> {
    struct Fields<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Fields<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("an object with unique field names") }
        fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
            let mut fields = BTreeMap::new();
            while let Some(name) = access.next_key::<String>()? {
                if fields.len() == MAX_FIELDS { return Err(A::Error::custom("more than 32 fields")); }
                if fields.contains_key(&name) { return Err(A::Error::custom(format!("duplicate field {name:?}"))); }
                fields.insert(name, access.next_value()?);
            }
            Ok(fields)
        }
    }
    input.deserialize_map(Fields(PhantomData))
}

impl DataAsset {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES { return Err("data asset exceeds 1 MiB".into()); }
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if bytes.trim_ascii_start().first() != Some(&b'{') { return Err("data asset must be a JSON object".into()); }
        let data: Self = serde_json::from_slice(bytes).map_err(|error| format!("invalid data asset: {error}"))?;
        data.validate()?;
        Ok(data)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 { return Err(format!("unsupported data asset version {}", self.version)); }
        if !valid_name(&self.schema) { return Err("invalid data schema name".into()); }
        if !(1..=MAX_FIELDS).contains(&self.fields.len()) { return Err("expected 1 to 32 data fields".into()); }
        if self.fields.keys().ne(self.values.keys()) { return Err("data fields and values must have the same keys".into()); }
        for (name, kind) in &self.fields {
            if !valid_name(name) { return Err(format!("invalid data field {name:?}")); }
            if !kind.accepts(&self.values[name]) { return Err(format!("field {name} does not match {kind:?}")); }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}

/// One schema name has exactly one field shape for the lifetime of the catalog.
#[derive(Default)]
pub struct DataSchemas(BTreeMap<String, BTreeMap<String, DataKind>>);

impl DataSchemas {
    pub fn register(&mut self, data: &DataAsset) -> Result<(), String> {
        data.validate()?;
        self.register_shape(data)
    }

    fn register_shape(&mut self, data: &DataAsset) -> Result<(), String> {
        if let Some(first) = self.0.get(&data.schema) {
            if first != &data.fields { return Err(format!("conflicting fields for data schema {}", data.schema)); }
        } else {
            self.0.insert(data.schema.clone(), data.fields.clone());
        }
        Ok(())
    }

    pub(super) fn parse(&mut self, path: &str, bytes: &[u8]) -> Result<DataAsset, AssetError> {
        let data = DataAsset::parse(bytes).map_err(|error| invalid(path, error))?;
        self.register_shape(&data).map_err(|error| invalid(path, error))?;
        Ok(data)
    }
}

#[derive(Clone, Debug)]
pub struct RegisteredDataAsset {
    pub guid: AssetGuid,
    pub path: String,
    pub asset: DataAsset,
}

pub fn catalog(project: &Path) -> Result<Vec<RegisteredDataAsset>, AssetError> {
    let mut schemas = DataSchemas::default();
    let mut entries = Vec::new();
    visit_index(project, false, |root, path, source, _, meta| {
        if is_typed_path(path) {
            let asset = schemas.parse(path, &read_contained(root, source)?)?;
            entries.push(RegisteredDataAsset { guid: meta.guid, path: path.to_owned(), asset });
        }
        Ok(())
    })?;
    Ok(entries)
}

/// Validate the prospective project before the caller rechecks the exact file pair and publishes.
pub fn validate_edit(project: &Path, path: &str, guid: AssetGuid, updated: &DataAsset) -> Result<(), AssetError> {
    let mut schemas = DataSchemas::default();
    schemas.register(updated).map_err(|error| invalid(path, error))?;
    let mut found = false;
    visit_index(project, false, |root, relative, source, _, meta| {
        if is_typed_path(relative) {
            let bytes = read_contained(root, source)?;
            if path == relative && guid == meta.guid { found = true; }
            else { schemas.parse(relative, &bytes)?; }
        }
        Ok(())
    })?;
    if !found { return Err(invalid(path, "data asset path or GUID has changed")); }
    Ok(())
}

#[cfg(test)]
mod tests;
