//! Resolve texture settings from sidecars without writing to the project.
use super::{ASSET_META_SCHEMA_VERSION, AssetError, AssetMeta, ImporterKind, SpriteFilterMode};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum DesktopTextureFormat {
    #[default]
    Auto,
    Rgba8,
}

impl DesktopTextureFormat {
    pub(super) fn is_auto(&self) -> bool { *self == Self::Auto }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum TextureWrapMode {
    #[default]
    Repeat,
    Clamp,
    Mirror,
}

impl TextureWrapMode {
    pub fn is_repeat(&self) -> bool { *self == Self::Repeat }
}

fn is_auto_anisotropy(value: &u8) -> bool { *value == 0 }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct TextureImportSettings {
    pub srgb: bool,
    pub normal_map: bool,
    pub generate_mips: bool,
    #[serde(default = "default_texture_max_size")]
    pub max_size: u32,
    #[serde(default = "SpriteFilterMode::raw_image_default", skip_serializing_if = "SpriteFilterMode::is_raw_image_default")]
    pub raw_image_filter: SpriteFilterMode,
    #[serde(default, skip_serializing_if = "DesktopTextureFormat::is_auto")]
    pub desktop_format: DesktopTextureFormat,
    #[serde(default, skip_serializing_if = "TextureWrapMode::is_repeat")]
    pub wrap_u: TextureWrapMode,
    #[serde(default, skip_serializing_if = "TextureWrapMode::is_repeat")]
    pub wrap_v: TextureWrapMode,
    #[serde(default, skip_serializing_if = "is_auto_anisotropy")]
    pub anisotropy: u8,
}

fn default_texture_max_size() -> u32 { 4096 }

impl Default for TextureImportSettings {
    fn default() -> Self {
        Self {
            srgb: true,
            normal_map: false,
            generate_mips: true,
            max_size: default_texture_max_size(),
            raw_image_filter: SpriteFilterMode::raw_image_default(),
            desktop_format: DesktopTextureFormat::Auto,
            wrap_u: TextureWrapMode::Repeat,
            wrap_v: TextureWrapMode::Repeat,
            anisotropy: 0,
        }
    }
}

impl TextureImportSettings {
    pub(super) fn for_importer(importer: ImporterKind) -> Self {
        let normal_map = importer == ImporterKind::TextureNormal;
        Self { srgb: !normal_map, normal_map, ..Self::default() }
    }

    pub fn validate(self) -> Result<(), AssetError> {
        if self.max_size == 0 { return Err(AssetError::InvalidMeta("texture.max_size must be greater than zero".into())); }
        if !matches!(self.anisotropy, 0 | 1 | 2 | 4 | 8 | 16) {
            return Err(AssetError::InvalidMeta(format!("texture.anisotropy must be 0, 1, 2, 4, 8, or 16 (got {})", self.anisotropy)));
        }
        Ok(())
    }

    pub fn effective_anisotropy(self, default_level: u8) -> u8 {
        let level = if self.anisotropy == 0 { default_level } else { self.anisotropy };
        level.clamp(1, 16)
    }

    pub fn effective(self) -> Self { Self { srgb: self.srgb && !self.normal_map, ..self } }

    pub(crate) fn limited_dimensions(self, width: u32, height: u32) -> (u32, u32) {
        let longest = width.max(height);
        if longest <= self.max_size { return (width, height); }
        let scale = |edge| ((u64::from(edge) * u64::from(self.max_size) + u64::from(longest) / 2) / u64::from(longest)).max(1) as u32;
        (scale(width), scale(height))
    }

    pub fn native_cook_key(self, source: &[u8]) -> crate::CookKey {
        let settings = self.effective();
        let mut tag = *b"native-texture-v1\0\0\0\0\0\0\0";
        tag[17] = u8::from(settings.srgb);
        tag[18] = u8::from(settings.normal_map) | (u8::from(settings.desktop_format == DesktopTextureFormat::Rgba8) << 1);
        tag[19] = u8::from(settings.generate_mips);
        tag[20..].copy_from_slice(&settings.max_size.to_le_bytes());
        crate::CookKey::compute(source, &[], &tag)
    }
}

/// Filename inference for native textures with only legacy identity or no sidecar.
pub fn legacy_texture_is_normal(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("").to_ascii_lowercase();
    stem.ends_with("_norm") || stem.contains("normal")
}

/// Read the source sidecar without creating it.
pub fn read_texture_meta(path: &Path, relative: &str, fallback_srgb: bool) -> Result<AssetMeta, AssetError> {
    let sidecar = AssetMeta::sidecar_path(path);
    let bytes = match std::fs::read(&sidecar) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(AssetError::InvalidMeta(format!("{}: {error}", sidecar.display()))),
    };
    texture_meta_from_bytes(bytes.as_deref(), relative, fallback_srgb)
}

/// Resolve native texture settings from a consistent source-sidecar snapshot.
pub fn texture_meta_from_bytes(bytes: Option<&[u8]>, relative: &str, fallback_srgb: bool) -> Result<AssetMeta, AssetError> {
    let error_at = |error: AssetError| AssetError::InvalidMeta(format!("{relative}.meta: {error}"));
    let fallback = || {
        let normal_map = legacy_texture_is_normal(Path::new(relative));
        let importer = if normal_map { ImporterKind::TextureNormal } else { ImporterKind::TextureColor };
        let texture = TextureImportSettings { srgb: fallback_srgb && !normal_map, normal_map, generate_mips: true, max_size: u32::MAX, ..Default::default() };
        AssetMeta { texture, ..AssetMeta::for_path(relative, importer) }
    };
    let Some(bytes) = bytes else { return Ok(fallback()); };
    let meta = AssetMeta::parse_bytes(bytes).map_err(error_at)?;
    if meta.guid.is_zero() || meta.schema_version != ASSET_META_SCHEMA_VERSION {
        return Err(error_at(AssetError::InvalidMeta(format!("invalid GUID or metadata schema {}", meta.schema_version))));
    }
    if matches!(meta.importer, ImporterKind::TextureColor | ImporterKind::TextureNormal) { meta.texture.validate().map_err(error_at)?; }
    Ok(meta)
}
