use super::BundleError;
use me_platform::vfs::normalize_virtual_path;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) const MAX_JS_INTEGER: u64 = (1 << 53) - 1;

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
    pub(super) fn parse(json: &str) -> Result<Self, BundleError> {
        let manifest: Self = serde_json::from_str(json).map_err(|error| BundleError::manifest(None, error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn file(&self, path: &str) -> Option<&WebFileEntry> {
        self.files.binary_search_by(|file| file.path.as_str().cmp(path)).ok().map(|index| &self.files[index])
    }

    fn validate(&self) -> Result<(), BundleError> {
        if self.schema_version != 1 || self.target != "web-wasm" || self.graphics_api != "webgpu" {
            return Err(BundleError::manifest(None, "expected schema 1, target web-wasm and graphics_api webgpu"));
        }
        self.validate_files()?;
        self.require_startup_file(&self.startup_scene)?;
        if let Some(script) = &self.script_entry { self.require_startup_file(script)?; }
        self.validate_scenes()
    }

    fn validate_files(&self) -> Result<(), BundleError> {
        let mut previous = None;
        let mut total = 0u64;
        let mut required = 0u64;
        for file in &self.files {
            let path = file.path.as_str();
            let invalid = |message| BundleError::manifest(Some(path), message);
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
            return Err(BundleError::manifest(None, "manifest byte totals must match the file list and fit a JavaScript safe integer"));
        }
        Ok(())
    }

    fn require_startup_file(&self, path: &str) -> Result<(), BundleError> {
        if !canonical_path(path) { return Err(BundleError::manifest(Some(path), "startup path is not canonical")); }
        if !self.file(path).is_some_and(|file| file.required && file.vfs) {
            return Err(BundleError::manifest(Some(path), "startup file must be a required VFS entry"));
        }
        Ok(())
    }

    fn validate_scenes(&self) -> Result<(), BundleError> {
        let mut guids = HashSet::new();
        let mut paths = HashSet::new();
        for (index, scene) in self.scenes.iter().enumerate() {
            if !canonical_path(&scene.source_path) { return Err(BundleError::manifest(Some(&scene.source_path), "scene source path is not canonical")); }
            let invalid = |message| BundleError::manifest(Some(&scene.bundle_path), message);
            if !canonical_path(&scene.bundle_path) { return Err(invalid("scene bundle path is not canonical")); }
            if scene.build_index as usize != index || !valid_guid(&scene.guid) || !guids.insert(&scene.guid) || !paths.insert(&scene.bundle_path) {
                return Err(invalid("scene indices must be contiguous and scene GUIDs and bundle paths unique"));
            }
            if !self.file(&scene.bundle_path).is_some_and(|file| file.vfs && file.bytes == scene.bytes && file.blake3 == scene.blake3) {
                return Err(invalid("scene bytes and hash must agree with its VFS entry"));
            }
        }
        let actual = self.scenes.iter().find(|scene| scene.bundle_path == self.startup_scene).map(|scene| scene.build_index);
        if actual != self.startup_build_index {
            return Err(BundleError::manifest(Some(&self.startup_scene), "startup_build_index does not match the scene catalog"));
        }
        Ok(())
    }
}

pub(super) fn canonical_path(path: &str) -> bool {
    !path.contains(':') && !path.chars().any(char::is_control)
        && normalize_virtual_path(path).is_ok_and(|normalized| normalized == path)
}

pub(super) fn valid_hash(hash: &str) -> bool { hash.len() == 64 && hash.bytes().all(hex_lower) }

fn valid_guid(guid: &str) -> bool {
    guid.len() == 36 && guid.bytes().enumerate().all(|(index, byte)| {
        if matches!(index, 8 | 13 | 18 | 23) { byte == b'-' } else { hex_lower(byte) }
    })
}

fn hex_lower(byte: u8) -> bool { byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) }
