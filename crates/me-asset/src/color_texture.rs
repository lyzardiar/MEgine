//! Read-only project identity and the lossless base-level color texture payload.
use crate::{AssetMeta, CookCache, CookKey, CookedTexture, ImporterKind, SpriteFilterMode, cook_texture_rgba8};
use crate::sprite_index::{normalize_asset_path, project_asset_files, regular_file};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashSet}, path::{Path, PathBuf}};

pub const PACKAGED_DIRECTORY: &str = "Library/RawImage";
pub const PACKAGE_INDEX: &str = "Library/RawImage/index.ron";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PackagedColorTexture {
    pub guid: AssetGuid,
    pub relative: String,
    pub payload: String,
    #[serde(default = "SpriteFilterMode::raw_image_default", skip_serializing_if = "SpriteFilterMode::is_raw_image_default")]
    pub raw_image_filter: SpriteFilterMode,
}

pub struct ColorTextureSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
    pub is_image: bool,
}

pub struct ColorTextureIndex {
    flat: bool,
    by_path: BTreeMap<String, Result<ColorTextureSource, String>>,
}

impl ColorTextureIndex {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let (flat, files) = project_asset_files(project).map_err(|e| e.to_string())?;
        Self::from_files(flat, &files)
    }

    /// Build a color texture index from a reusable [`crate::ProjectFileSnapshot`] without re-walking disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Result<Self, String> {
        Self::from_files(snapshot.is_flat(), snapshot.files())
    }

    fn from_files(flat: bool, files: &[(String, PathBuf)]) -> Result<Self, String> {
        let sidecars: HashSet<&str> = files.iter().filter_map(|(rel, _)| rel.strip_suffix(".meta")).collect();
        let mut by_path = BTreeMap::new();
        for (relative, path) in files {
            if relative.ends_with(".meta") || !sidecars.contains(relative.as_str()) { continue; }
            let sidecar = AssetMeta::sidecar_path(path);
            if !regular_file(&sidecar) { continue; }
            let is_image = is_color_texture_image(path);
            let source = std::fs::read(sidecar).map_err(|e| e.to_string())
                .and_then(|bytes| AssetMeta::parse_bytes(&bytes).map_err(|e| e.to_string()))
                .map(|meta| ColorTextureSource { path: path.clone(), relative: relative.clone(), meta, is_image });
            by_path.insert(relative.clone(), source);
        }
        Ok(Self { flat, by_path })
    }

    pub fn iter(&self) -> impl Iterator<Item = &ColorTextureSource> {
        self.by_path.values().filter_map(|source| source.as_ref().ok()).filter(|source| source.is_supported())
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, path: &str) -> Result<&ColorTextureSource, String> {
        let relative = (!path.is_empty()).then(|| normalized_reference(self.flat, path)).transpose()?;
        let source = if let Some(guid) = guid {
            if guid.is_zero() { return Err("Missing Texture: zero GUID".into()); }
            let mut matches = self.by_path.values().filter_map(|row| row.as_ref().ok()).filter(|source| source.meta.guid == guid);
            let source = matches.next().ok_or_else(|| format!("Missing Texture: GUID {guid} ({path})"))?;
            if matches.next().is_some() { return Err(format!("Unsupported Texture: duplicate GUID {guid}")); }
            source
        } else {
            let source = self.by_path.get(relative.as_deref().unwrap_or_default()).ok_or_else(|| format!("Missing Texture or sidecar: {path}"))?;
            source.as_ref().map_err(|error| format!("Unsupported Texture: {path} sidecar: {error}"))?
        };
        if !source.is_supported() { return Err(format!("Unsupported Texture: {} requires a TextureColor 2D image", source.relative)); }
        if self.by_path.values().filter_map(|row| row.as_ref().ok()).filter(|row| row.meta.guid == source.meta.guid).nth(1).is_some() {
            return Err(format!("Unsupported Texture: duplicate GUID {}", source.meta.guid));
        }
        Ok(source)
    }
}

pub fn normalized_reference(flat: bool, path: &str) -> Result<String, String> {
    if !flat { return normalize_asset_path(path).map_err(|e| e.to_string()); }
    let path = path.replace('\\', "/");
    me_project::relative_path(Path::new(&path)).map(|path| path.to_string_lossy().replace('\\', "/")).map_err(|e| e.to_string())
}

fn is_color_texture_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga" | "bmp"))
}

impl ColorTextureSource {
    fn is_supported(&self) -> bool {
        self.is_image && !self.meta.guid.is_zero() && self.meta.importer == ImporterKind::TextureColor && !self.meta.texture.normal_map
    }

    pub fn cook(&self, cache: &CookCache) -> Result<(PathBuf, CookedTexture), String> {
        let bytes = std::fs::read(&self.path).map_err(|e| e.to_string())?;
        let unsupported = |e: image::ImageError| format!("Unsupported Texture: {}: {e}", self.relative);
        let input = crate::source_image::reader(&self.path, &bytes).map_err(unsupported)?;
        let key = CookKey::compute(&bytes, &[], b"rgba8-srgb-base-level-v1");
        let payload = cache.path_for(key);
        let cooked = if payload.is_file() {
            crate::load_cooked_texture(&payload)
        } else {
            let pixels = input.decode().map_err(unsupported)?.into_rgba8();
            cook_texture_rgba8(cache, key, pixels.width(), pixels.height(), pixels.as_raw(), true, false)
        }.map_err(|e| e.to_string())?;
        Ok((payload, cooked))
    }

    pub fn validate_decode(&self) -> Result<(), String> {
        let bytes = std::fs::read(&self.path).map_err(|e| format!("Unsupported Texture: {}: {e}", self.relative))?;
        crate::decode_source_image(&self.path, &bytes).map(|_| ()).map_err(|e| format!("Unsupported Texture: {}: {e}", self.relative))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_raw_image_package_index_defaults_to_point_and_bilinear_round_trips() {
        let guid = AssetGuid::from_hash(b"raw-image-filter");
        let guid_ron = ron::to_string(&guid).unwrap();
        let old = format!(r#"[(guid: {guid_ron}, relative: "assets/panel.png", payload: "Library/RawImage/panel.mcook")]"#);
        let mut rows: Vec<PackagedColorTexture> = ron::from_str(&old).unwrap();
        assert_eq!(rows[0].raw_image_filter, SpriteFilterMode::Nearest);
        assert!(!ron::to_string(&rows).unwrap().contains("raw_image_filter"));
        rows[0].raw_image_filter = SpriteFilterMode::Linear;
        let encoded = ron::to_string(&rows).unwrap();
        let decoded: Vec<PackagedColorTexture> = ron::from_str(&encoded).unwrap();
        assert_eq!(decoded[0].guid, guid);
        assert_eq!(decoded[0].raw_image_filter, SpriteFilterMode::Linear);
    }
}
