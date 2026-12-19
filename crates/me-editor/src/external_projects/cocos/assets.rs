use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use super::references::{Reference, ResolvedAsset};
use super::{Issue, Source};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Asset {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub directory: bool,
    pub uuid: Option<String>,
}

#[derive(Debug)]
pub(crate) struct AssetCandidate {
    pub id: String,
    pub path: String,
    pub importer: String,
    pub metadata_field: String,
    pub meta: Value,
}

#[derive(Debug, Default)]
pub(crate) struct AssetIndex {
    entries: Vec<Asset>,
    by_uuid: BTreeMap<String, Vec<AssetCandidate>>,
    unpaired_meta: BTreeMap<String, Vec<String>>,
    references: BTreeMap<String, Vec<Reference>>,
}

impl AssetIndex {
    pub fn entries(&self) -> &[Asset] { &self.entries }

    pub fn references(&self, owner_id: &str) -> &[Reference] { self.references.get(owner_id).map(Vec::as_slice).unwrap_or_default() }

    pub(in crate::external_projects) fn unpaired_meta(&self, uuid: &str) -> &[String] {
        self.unpaired_meta.get(uuid).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn resolve(&self, raw: &str) -> Option<&AssetCandidate> {
        match self.resolve_typed(raw, None) { ResolvedAsset::Found(candidate) => Some(candidate), _ => None }
    }

    pub(super) fn resolve_typed(&self, raw: &str, expected: Option<&str>) -> ResolvedAsset<'_> {
        let Some(uuid) = canonical_uuid(raw) else { return ResolvedAsset::Invalid; };
        let candidates = self.by_uuid.get(&uuid).map(Vec::as_slice);
        if let Some(ambiguous) = candidates.filter(|candidates| candidates.len() > 1) { return ResolvedAsset::Ambiguous(ambiguous); }
        if expected.is_some_and(|expected| import_type_matches(expected, "").is_none()) { return ResolvedAsset::Unsupported; }
        match candidates {
            Some([asset]) if expected.is_some_and(|expected| import_type_matches(expected, &asset.importer) == Some(false)) => ResolvedAsset::Invalid,
            Some([asset]) => ResolvedAsset::Found(asset),
            _ => ResolvedAsset::Missing,
        }
    }

    pub(super) fn build(source: &Source, issues: &mut Vec<Issue>) -> Result<Self, Issue> {
        let mut index = Self::default();
        for entry in source.entries().iter().filter(|entry| entry.directory || !entry.path.ends_with(".meta")) {
            source.check_cancelled().map_err(|error| error.issue(&entry.path))?;
            if entry.path != "assets" && !entry.path.starts_with("assets/") { continue; }
            let mut asset = Asset { id: entry.path.clone(), path: entry.path.clone(), kind: fallback_kind(&entry.path, entry.directory).into(), directory: entry.directory, uuid: None };
            let meta_path = format!("{}.meta", entry.path);
            match source.file(&meta_path) {
                Ok(Some(bytes)) => match serde_json::from_slice::<Value>(&bytes) {
                    Ok(meta) if meta.is_object() => {
                        asset.uuid = meta["uuid"].as_str().and_then(canonical_uuid);
                        if !asset.directory && asset.kind != "scene" {
                            if let Some(importer) = meta["importer"].as_str() { asset.kind = importer.into(); }
                        }
                        index.collect(&entry.path, &meta_path, "", &meta, issues);
                    }
                    _ => issues.push(Issue::new("warning", "INVALID_METADATA", &meta_path)),
                },
                Ok(None) => {},
                Err(error) => issues.push(error.issue(&meta_path)),
            }
            index.entries.push(asset);
        }
        // A sidecar without an indexed source is a diagnostic hint only. Never
        // let its ID resolve a reference or shadow an actual project asset.
        let indexed: BTreeSet<_> = index.entries.iter().map(|a| a.path.as_str()).collect();
        for entry in source.entries().iter().filter(|entry| !entry.directory) {
            let Some(path) = entry.path.strip_suffix(".meta") else { continue; };
            if indexed.contains(path) { continue; }
            source.check_cancelled().map_err(|error| error.issue(&entry.path))?;
            if let Ok(Some(bytes)) = source.file(&entry.path)
                && let Ok(meta) = serde_json::from_slice::<Value>(&bytes)
                && let Some(uuid) = meta["uuid"].as_str().and_then(canonical_uuid)
            {
                index.unpaired_meta.entry(uuid).or_default().push(entry.path.clone());
            }
        }
        // Built-ins participate in reference resolution, but aren't project assets.
        // Only report problems from this optional catalog when a project actually
        // refers to a missing, incompatible or ambiguous entry.
        for entry in source.builtin_entries().iter().filter(|entry| !entry.directory && !entry.path.ends_with(".meta")) {
            source.check_cancelled().map_err(|error| error.issue(&entry.path))?;
            let meta_path = format!("{}.meta", entry.path);
            if let Ok(Some(bytes)) = source.file(&meta_path) {
                if let Ok(meta) = serde_json::from_slice::<Value>(&bytes) {
                    index.collect(&entry.path, &meta_path, "", &meta, &mut Vec::new());
                }
            }
        }
        for asset in &mut index.entries {
            if !asset.directory {
                if let Some(uuid) = &asset.uuid {
                    if index.by_uuid.get(uuid).is_some_and(|records| records.len() == 1) { asset.id.clone_from(uuid); }
                }
            }
        }
        index.entries.sort_by(|a, b| b.directory.cmp(&a.directory).then_with(|| a.path.cmp(&b.path)));
        index.build_metadata_references(issues);
        Ok(index)
    }

    fn collect(&mut self, path: &str, meta_path: &str, property: &str, meta: &Value, issues: &mut Vec<Issue>) {
        if let Some(raw) = meta.get("uuid") {
            if let Some(id) = raw.as_str().and_then(canonical_uuid) {
                let importer = meta["importer"].as_str().unwrap_or_default().into();
                let metadata = Value::Object(meta.as_object().into_iter().flatten().filter(|(key, _)| *key != "subMetas").map(|(key, value)| (key.clone(), value.clone())).collect());
                self.by_uuid.entry(id.clone()).or_default().push(AssetCandidate { id, path: path.into(), importer, metadata_field: format!("{property}uuid"), meta: metadata });
            } else {
                let mut issue = Issue::new("warning", "INVALID_ASSET_UUID", meta_path);
                issue.property_path = Some(format!("{property}uuid"));
                issue.raw_token = Some(raw.clone());
                issues.push(issue);
            }
        }
        if let Some(children) = meta["subMetas"].as_object() {
            for (name, child) in children { self.collect(path, meta_path, &format!("{property}subMetas.{name}."), child, issues); }
        }
    }

    fn build_metadata_references(&mut self, issues: &mut Vec<Issue>) {
        let owners: BTreeMap<_, _> = self.entries.iter().map(|entry| (entry.path.as_str(), entry.id.as_str())).collect();
        let mut grouped: BTreeMap<String, Vec<Reference>> = BTreeMap::new();
        for records in self.by_uuid.values() {
            for record in records {
                let Some(owner) = owners.get(record.path.as_str()) else { continue; };
                if records.len() > 1 {
                    let mut issue = Issue::new("warning", "DUPLICATE_ASSET_UUID", format!("{}.meta", record.path));
                    issue.object_id = Some((*owner).into());
                    issue.property_path = Some(record.metadata_field.clone());
                    issue.raw_token = Some(Value::String(record.id.clone()));
                    issues.push(issue);
                }
                for property in ["imageUuidOrDatabaseUri", "redirect", "atlasUuid"] {
                    let Some(raw) = record.meta.pointer(&format!("/userData/{property}")) else { continue; };
                    if raw.as_str() == Some("") { continue; }
                    let property_path = format!("{}.userData.{property}", record.id);
                    let mut reference = Reference::new(owner, &property_path, raw.clone(), None);
                    if raw.is_null() {
                        reference.status = "null";
                    } else {
                        reference.set_asset(raw.as_str().map_or(ResolvedAsset::Invalid, |uuid| self.resolve_typed(uuid, None)));
                    }
                    if let Some(issue) = reference.issue(&format!("{}.meta", record.path)) { issues.push(issue); }
                    grouped.entry((*owner).into()).or_default().push(reference);
                }
            }
        }
        self.references = grouped;
    }
}

fn fallback_kind(path: &str, directory: bool) -> &'static str {
    if directory { return "directory"; }
    match path.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).as_deref() {
        Some("scene") => "scene",
        Some("prefab") => "prefab",
        Some("js" | "ts") => "script",
        Some("png" | "jpg" | "jpeg" | "webp") => "image",
        _ => "file",
    }
}

pub(super) fn is_script_importer(importer: &str) -> bool { matches!(importer, "typescript" | "javascript" | "script") }

fn import_type_matches(expected: &str, importer: &str) -> Option<bool> {
    Some(match expected {
        "cc.Asset" => true,
        "cc.SpriteFrame" => importer == "sprite-frame",
        "cc.Texture2D" => importer == "texture",
        "cc.TextureCube" => matches!(importer, "texture-cube" | "erp-texture-cube"),
        "cc.ImageAsset" => importer == "image",
        "cc.SceneAsset" => importer == "scene",
        // Creator embeds generated prefab, material and mesh assets in
        // model subMetas. The container itself is not one of these assets.
        "cc.Prefab" => matches!(importer, "prefab" | "gltf-scene"),
        "cc.Material" => matches!(importer, "material" | "gltf-material"),
        "cc.Mesh" => importer == "gltf-mesh",
        "cc.ParticleAsset" => importer == "particle",
        "cc.TTFFont" => importer == "ttf-font",
        "cc.BitmapFont" => importer == "bitmap-font",
        "cc.EffectAsset" => importer == "effect",
        "cc.AnimationClip" => importer == "animation-clip",
        "cc.AudioClip" => importer == "audio-clip",
        "cc.SpriteAtlas" => matches!(importer, "sprite-atlas" | "auto-atlas"),
        "cc.JsonAsset" => importer == "json",
        "cc.TextAsset" => importer == "text",
        "sp.SkeletonData" => importer == "spine-data",
        "cc.Script" => is_script_importer(importer),
        _ => return None,
    })
}

#[cfg(test)]
#[test]
fn creator_importers_distinguish_fonts_and_particles_from_their_textures() {
    for (expected, importer) in [("cc.ParticleAsset", "particle"), ("cc.BitmapFont", "bitmap-font"), ("cc.TTFFont", "ttf-font")] {
        assert_eq!(import_type_matches(expected, importer), Some(true));
        assert_eq!(import_type_matches(expected, "texture"), Some(false));
    }
    assert_eq!(import_type_matches("cc.UnknownAsset", "gltf-scene"), None);
}

pub(in crate::external_projects) fn canonical_uuid(raw: &str) -> Option<String> {
    let (id, sub) = raw.split_once('@').map_or((raw, None), |(id, sub)| (id, Some(sub)));
    let mut hex = [0; 32];
    let digits = b"0123456789abcdef";
    let id = id.as_bytes();
    match id.len() {
        36 => {
            if [8, 13, 18, 23].iter().any(|i| id[*i] != b'-') { return None; }
            for (slot, digit) in hex.iter_mut().zip(id.iter().enumerate().filter(|(i, _)| !matches!(i, 8 | 13 | 18 | 23)).map(|(_, byte)| *byte)) {
                if !digit.is_ascii_hexdigit() { return None; }
                *slot = digit.to_ascii_lowercase();
            }
        }
        length @ (22 | 23) => {
            let prefix = if length == 22 { 2 } else { 5 };
            for (slot, digit) in hex[..prefix].iter_mut().zip(&id[..prefix]) {
                if !digit.is_ascii_hexdigit() { return None; }
                *slot = digit.to_ascii_lowercase();
            }
            for (out, pair) in hex[prefix..].chunks_exact_mut(3).zip(id[prefix..].chunks_exact(2)) {
                let first = decode_base64(pair[0])?;
                let second = decode_base64(pair[1])?;
                out.copy_from_slice(&[digits[first >> 2], digits[(first & 3) << 2 | second >> 4], digits[second & 15]]);
            }
        }
        _ => return None,
    }
    let mut normal = String::with_capacity(raw.len().max(36));
    for (i, digit) in hex.into_iter().enumerate() {
        if matches!(i, 8 | 12 | 16 | 20) { normal.push('-'); }
        normal.push(char::from(digit));
    }
    if let Some(sub) = sub {
        if sub.is_empty() || !sub.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) { return None; }
        normal.push('@');
        normal.push_str(sub);
    }
    Some(normal)
}

fn decode_base64(byte: u8) -> Option<usize> {
    Some(usize::from(match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}
