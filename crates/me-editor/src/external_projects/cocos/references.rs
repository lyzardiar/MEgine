use serde::Serialize;
use serde_json::Value;

use super::assets::AssetCandidate;
use super::{AssetIndex, Issue};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReferenceCandidate {
    pub id: String,
    pub path: String,
    pub importer: String,
    pub metadata_field: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reference {
    pub owner_id: String,
    pub property_path: String,
    pub raw_token: Value,
    pub expected_type: Option<String>,
    pub target_id: Option<String>,
    pub target_path: Option<String>,
    pub candidates: Vec<ReferenceCandidate>,
    pub status: &'static str,
}

pub(super) enum ResolvedAsset<'a> {
    Found(&'a AssetCandidate),
    Missing,
    Invalid,
    Unsupported,
    Ambiguous(&'a [AssetCandidate]),
}

impl Reference {
    pub(super) fn new(owner_id: &str, property_path: &str, raw_token: Value, expected_type: Option<&str>) -> Self {
        Self {
            owner_id: owner_id.into(), property_path: property_path.into(), raw_token, expected_type: expected_type.map(str::to_owned),
            target_id: None, target_path: None, candidates: Vec::new(), status: "invalid",
        }
    }

    pub(super) fn set_asset(&mut self, resolved: ResolvedAsset<'_>) {
        self.status = match resolved {
            ResolvedAsset::Found(asset) => {
                self.target_id = Some(asset.id.clone());
                self.target_path = Some(asset.path.clone());
                "resolved"
            }
            ResolvedAsset::Missing => "missing",
            ResolvedAsset::Invalid => "invalid",
            ResolvedAsset::Unsupported => "unsupported",
            ResolvedAsset::Ambiguous(assets) => {
                self.candidates = assets.iter().map(|asset| ReferenceCandidate { id: asset.id.clone(), path: asset.path.clone(), importer: asset.importer.clone(), metadata_field: asset.metadata_field.clone() }).collect();
                self.candidates.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.metadata_field.cmp(&b.metadata_field)));
                "ambiguous"
            }
        };
    }

    pub(super) fn issue(&self, path: &str) -> Option<Issue> {
        let (code, message) = match self.status {
            "missing" => ("ASSET_MISSING", "The UUID has no imported asset in this snapshot."),
            "invalid" => ("INVALID_REFERENCE", "The reference has an invalid token or target type."),
            "ambiguous" => ("AMBIGUOUS_REFERENCE", "The UUID identifies multiple imported assets."),
            "unsupported" => ("REFERENCE_TYPE_UNSUPPORTED", "The expected asset type is available for inspection only."),
            _ => return None,
        };
        let mut issue = Issue::new("warning", code, path);
        issue.object_id = Some(self.owner_id.clone());
        issue.property_path = Some(self.property_path.clone());
        issue.raw_token = Some(self.raw_token.clone());
        issue.message = Some(message.into());
        Some(issue)
    }
}

pub(super) struct ReferenceScanner<'a> {
    pub assets: &'a AssetIndex,
    pub ids: &'a [String],
    pub objects: &'a [Value],
}

impl ReferenceScanner<'_> {
    pub fn scan(&self, index: usize, references: &mut Vec<Reference>) {
        if let Some(fields) = self.objects[index].as_object() {
            for (key, value) in fields {
                self.scan_field(&self.ids[index], &property_child("", key), value, references);
            }
        }
    }

    fn scan_field(&self, owner: &str, path: &str, value: &Value, references: &mut Vec<Reference>) {
        let expected = value.get("__expectedType__").and_then(Value::as_str).or_else(|| expected_property_type(path));
        let reference = if let Some(token) = value.get("__uuid__") {
            let mut reference = Reference::new(owner, path, token.clone(), expected);
            if !value.get("__expectedType__").is_some_and(|kind| !kind.is_string()) && value.get("__id__").is_none() {
                reference.set_asset(token.as_str().map_or(ResolvedAsset::Invalid, |uuid| self.assets.resolve_typed(uuid, expected)));
            }
            Some(reference)
        } else if let Some(token) = value.get("__id__") {
            let mut reference = Reference::new(owner, path, token.clone(), expected);
            if let Some(index) = local_index(value).filter(|index| self.objects.get(*index).is_some_and(Value::is_object)) {
                reference.status = "resolved";
                reference.target_id = Some(self.ids[index].clone());
            }
            Some(reference)
        } else if value.is_null() {
            let mut reference = Reference::new(owner, path, Value::Null, expected);
            reference.status = "null";
            Some(reference)
        } else {
            None
        };
        if let Some(reference) = reference {
            references.push(reference);
        } else if let Some(fields) = value.as_object() {
            for (key, child) in fields { self.scan_field(owner, &property_child(path, key), child, references); }
        } else if let Some(values) = value.as_array() {
            for (index, child) in values.iter().enumerate() { self.scan_field(owner, &format!("{path}[{index}]"), child, references); }
        }
    }
}

pub(super) fn local_index(value: &Value) -> Option<usize> {
    value.get("__id__")?.as_u64().and_then(|index| usize::try_from(index).ok())
}

fn expected_property_type(path: &str) -> Option<&'static str> {
    match path {
        "_spriteFrame" => Some("cc.SpriteFrame"),
        "_customMaterial" => Some("cc.Material"),
        "_atlas" => Some("cc.SpriteAtlas"),
        "_parent" | "node" => Some("cc.Node"),
        "_cameraComponent" => Some("cc.Camera"),
        "scene" => Some("cc.Scene"),
        _ if path.starts_with("_children[") => Some("cc.Node"),
        _ => None,
    }
}

fn property_child(parent: &str, key: &str) -> String {
    if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return format!("{parent}[{}]", Value::String(key.into()));
    }
    if parent.is_empty() { key.into() } else { format!("{parent}.{key}") }
}
