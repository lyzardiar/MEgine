//! One manifest contract for Web export, Editor publication and browser startup.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug)]
pub struct ManifestError {
    pub path: Option<String>,
    pub message: String,
}

impl ManifestError {
    fn new(path: Option<&str>, message: impl Into<String>) -> Self { Self { path: path.map(str::to_owned), message: message.into() } }
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(path) = &self.path { write!(f, "{path}: ")?; }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ManifestError {}

pub const MAX_JS_INTEGER: u64 = (1 << 53) - 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebManifest {
    pub schema_version: u32,
    pub project_name: String,
    pub engine_version: String,
    pub build_id: String,
    pub target: String,
    pub graphics_api: String,
    pub startup_scene: String,
    pub startup_build_index: Option<u32>,
    pub script_entry: Option<String>,
    pub total_bytes: u64,
    pub required_bytes: u64,
    pub scenes: Vec<WebSceneEntry>,
    pub files: Vec<WebFileEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub font_payload: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sprite_payload: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebSceneEntry {
    pub build_index: u32,
    pub guid: String,
    pub short_name: String,
    pub source_path: String,
    pub bundle_path: String,
    pub bytes: u64,
    pub blake3: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preload: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebFileEntry {
    pub path: String,
    pub bytes: u64,
    pub blake3: String,
    pub required: bool,
    pub vfs: bool,
}

impl WebManifest {
    pub fn checked(parsed: Result<Self, impl std::fmt::Display>) -> Result<Self, ManifestError> {
        let manifest = parsed.map_err(|error| ManifestError::new(None, error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn file(&self, path: &str) -> Option<&WebFileEntry> {
        self.files.binary_search_by(|file| file.path.as_str().cmp(path)).ok().map(|index| &self.files[index])
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if self.schema_version != 1 || self.target != "web-wasm" || self.graphics_api != "webgpu" {
            return Err(ManifestError::new(None, "expected schema 1, target web-wasm and graphics_api webgpu"));
        }
        self.validate_files()?;
        self.require_startup_file(&self.startup_scene)?;
        if let Some(script) = &self.script_entry { self.require_startup_file(script)?; }
        for (path, hash) in &self.font_payload {
            if !self.file(path).is_some_and(|file| file.required && file.vfs && &file.blake3 == hash) {
                return Err(ManifestError::new(Some(path), "required font is missing or has a different hash"));
            }
        }
        for (source, payload) in &self.sprite_payload {
            self.require_startup_file(source)?;
            self.require_startup_file(&format!("{source}.meta"))?;
            self.require_startup_file(payload)?;
            if !payload.starts_with("Library/Cache/") || !(payload.ends_with(".mcook") || payload.ends_with(".ktx2")) {
                return Err(ManifestError::new(Some(payload), "expected a cooked Sprite cache file"));
            }
        }
        self.validate_scenes()
    }

    fn validate_files(&self) -> Result<(), ManifestError> {
        let mut previous = None;
        let mut total = 0u64;
        let mut required = 0u64;
        for file in &self.files {
            let path = file.path.as_str();
            let invalid = |message| ManifestError::new(Some(path), message);
            if !canonical_path(path) { return Err(invalid("file path is not canonical")); }
            if !valid_hash(&file.blake3) { return Err(invalid("expected 64 lowercase hexadecimal BLAKE3 digits")); }
            if previous.is_some_and(|old| old >= path) { return Err(invalid("file paths must be unique and in UTF-8 order")); }
            if file.vfs == path.starts_with("pkg/") {
                return Err(invalid("file VFS flag conflicts with the pkg/ host module boundary"));
            }
            previous = Some(path);
            total = total.checked_add(file.bytes).ok_or_else(|| invalid("file byte total overflow"))?;
            if file.required { required = required.checked_add(file.bytes).ok_or_else(|| invalid("required byte total overflow"))?; }
        }
        if total > MAX_JS_INTEGER || (total, required) != (self.total_bytes, self.required_bytes) {
            return Err(ManifestError::new(None, "manifest byte totals must match the file list and fit a JavaScript safe integer"));
        }
        Ok(())
    }

    fn require_startup_file(&self, path: &str) -> Result<(), ManifestError> {
        if !canonical_path(path) { return Err(ManifestError::new(Some(path), "startup path is not canonical")); }
        if !self.file(path).is_some_and(|file| file.required && file.vfs) {
            return Err(ManifestError::new(Some(path), "startup file must be a required VFS entry"));
        }
        Ok(())
    }

    fn validate_scenes(&self) -> Result<(), ManifestError> {
        let mut guids = HashSet::new();
        let mut paths = HashSet::new();
        for (index, scene) in self.scenes.iter().enumerate() {
            if !canonical_path(&scene.source_path) { return Err(ManifestError::new(Some(&scene.source_path), "scene source path is not canonical")); }
            let invalid = |message| ManifestError::new(Some(&scene.bundle_path), message);
            if !canonical_path(&scene.bundle_path) { return Err(invalid("scene bundle path is not canonical")); }
            if scene.build_index as usize != index || !valid_guid(&scene.guid) || !guids.insert(&scene.guid) || !paths.insert(&scene.bundle_path) {
                return Err(invalid("scene indices must be contiguous and scene GUIDs and bundle paths unique"));
            }
            if !self.file(&scene.bundle_path).is_some_and(|file| file.vfs && file.bytes == scene.bytes && file.blake3 == scene.blake3) {
                return Err(invalid("scene bytes and hash must agree with its VFS entry"));
            }
            if scene.bundle_path == self.startup_scene && !scene.preload.is_empty() {
                return Err(invalid("startup scene must not declare optional preload entries"));
            }
            if scene.preload.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(invalid("scene preload paths must be unique and in UTF-8 order"));
            }
            for path in &scene.preload {
                if !preload_path(path) || !self.file(path).is_some_and(|file| file.vfs && !file.required) {
                    return Err(ManifestError::new(Some(path), "scene preload path must name an optional VFS cache file"));
                }
            }
        }
        let actual = self.scenes.iter().find(|scene| scene.bundle_path == self.startup_scene).map(|scene| scene.build_index);
        if actual != self.startup_build_index {
            return Err(ManifestError::new(Some(&self.startup_scene), "startup_build_index does not match the scene catalog"));
        }
        Ok(())
    }
}

fn preload_path(path: &str) -> bool {
    if let Some(suffix) = path.strip_prefix(super::PROJECT_ENVIRONMENT_KEY) {
        return matches!(suffix, ".environment.json" | ".environment.rgba16f");
    }
    path.strip_prefix(super::STATIC_MESH_DIR).and_then(|suffix| suffix.strip_prefix('/'))
        .and_then(|name| name.strip_suffix(".mcook").or_else(|| name.strip_suffix(".albedo")))
        .is_some_and(canonical_path)
}

pub fn canonical_path(path: &str) -> bool {
    !path.contains([':', '\\']) && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

pub fn valid_hash(hash: &str) -> bool { hash.len() == 64 && hash.bytes().all(hex_lower) }

fn valid_guid(guid: &str) -> bool {
    guid.len() == 36 && guid.bytes().enumerate().all(|(index, byte)| {
        if matches!(index, 8 | 13 | 18 | 23) { byte == b'-' } else { hex_lower(byte) }
    })
}

fn hex_lower(byte: u8) -> bool { byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) }
