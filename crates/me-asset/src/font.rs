//! Bounded SFNT import, summary extraction and font sidecar updates.

use crate::{AssetMeta, ImporterKind, meta::ASSET_META_SCHEMA_VERSION};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::{fs::{self, File}, io::{self, Read}, path::Path};
#[cfg(feature = "font")]
use ttf_parser::{Face, Tag, name_id};

pub const MAX_FONT_ASSET_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_FONT_COLLECTION_FACES: u32 = 256;
pub const DEFAULT_SDF_GLYPH_SIZE: u32 = 48;
pub const MIN_SDF_GLYPH_SIZE: u32 = 24;
pub const MAX_SDF_GLYPH_SIZE: u32 = 96;
pub const DEFAULT_SDF_SPREAD: u32 = 8;
pub const MIN_SDF_SPREAD: u32 = 2;
pub const MAX_SDF_SPREAD: u32 = 16;
pub(crate) const MAX_FONT_SIDECAR_BYTES: usize = 1024 * 1024;

fn default_sdf_glyph_size() -> u32 { DEFAULT_SDF_GLYPH_SIZE }
fn default_sdf_spread() -> u32 { DEFAULT_SDF_SPREAD }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct FontImportSettings {
    pub face_index: u32,
    pub sdf_enabled: bool,
    #[serde(default = "default_sdf_glyph_size")]
    pub sdf_glyph_size: u32,
    #[serde(default = "default_sdf_spread")]
    pub sdf_spread: u32,
}

impl Default for FontImportSettings {
    fn default() -> Self {
        Self {
            face_index: 0,
            sdf_enabled: false,
            sdf_glyph_size: DEFAULT_SDF_GLYPH_SIZE,
            sdf_spread: DEFAULT_SDF_SPREAD,
        }
    }
}

impl FontImportSettings {
    pub fn is_default(&self) -> bool { *self == Self::default() }

    #[cfg(test)]
    pub(crate) fn has_sdf_overrides(&self) -> bool {
        self.sdf_enabled
            || self.sdf_glyph_size != DEFAULT_SDF_GLYPH_SIZE
            || self.sdf_spread != DEFAULT_SDF_SPREAD
    }

    pub fn effective_sdf_glyph_size(&self) -> u32 {
        let size = if self.sdf_glyph_size == 0 { DEFAULT_SDF_GLYPH_SIZE } else { self.sdf_glyph_size };
        size.clamp(MIN_SDF_GLYPH_SIZE, MAX_SDF_GLYPH_SIZE)
    }

    pub fn effective_sdf_spread(&self) -> u32 {
        let spread = if self.sdf_spread == 0 { DEFAULT_SDF_SPREAD } else { self.sdf_spread };
        spread.clamp(MIN_SDF_SPREAD, MAX_SDF_SPREAD)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FontStyle { Normal, Italic, Oblique }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FontOutlineKind { TrueType, Cff, Cff2 }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FontSummary {
    pub family_name: String,
    pub postscript_name: Option<String>,
    pub weight: u16,
    pub style: FontStyle,
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub glyph_count: u16,
    pub face_index: u32,
    pub num_faces: u32,
    pub outline_kind: FontOutlineKind,
    pub fs_type: u16,
}

#[derive(Debug, thiserror::Error)]
pub enum FontImportError {
    #[error("unsupported font format")]
    UnsupportedFontFormat,
    #[error("font file exceeds 64 MiB")]
    FontFileTooLarge,
    #[error("invalid or truncated SFNT data")]
    CorruptFontData,
    #[error("face index {face_index} outside collection of {num_faces} face(s)")]
    FaceIndexOutOfBounds { face_index: u32, num_faces: u32 },
    #[error("invalid font path: {0}")]
    InvalidPath(String),
    #[error("invalid font sidecar: {0}")]
    SidecarInvalid(String),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Publish(#[from] me_project::ProjectError),
}

impl FontImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedFontFormat => "UnsupportedFontFormat",
            Self::FontFileTooLarge => "FontFileTooLarge",
            Self::CorruptFontData => "CorruptFontData",
            Self::FaceIndexOutOfBounds { .. } => "FaceIndexOutOfBounds",
            Self::InvalidPath(_) => "InvalidPath",
            Self::SidecarInvalid(_) => "SidecarInvalid",
            Self::Io(_) => "FontIoError",
            Self::Publish(_) => "FontWriteFailed",
        }
    }
}

type Result<T> = std::result::Result<T, FontImportError>;
#[cfg(feature = "font")]
use FontImportError::CorruptFontData;
use FontImportError::{FontFileTooLarge, UnsupportedFontFormat};

fn collection_extension(path: &Path) -> Result<bool> {
    match path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("ttf" | "otf") => Ok(false),
        Some("ttc" | "otc") => Ok(true),
        _ => Err(UnsupportedFontFormat),
    }
}

pub fn is_font_asset(path: &Path) -> bool { collection_extension(path).is_ok() }

impl FontSummary {
    pub fn read(path: &Path, settings: FontImportSettings) -> Result<Self> {
        Self::from_bytes(path, &read_font_bytes(path)?, settings)
    }

    pub fn from_bytes(path: &Path, bytes: &[u8], settings: FontImportSettings) -> Result<Self> {
        #[cfg(not(feature = "font"))]
        {
            let _ = (path, bytes, settings);
            return Err(UnsupportedFontFormat);
        }
        #[cfg(feature = "font")]
        {
        let collection = collection_extension(path)?;
        if bytes.len() > MAX_FONT_ASSET_BYTES { return Err(FontFileTooLarge); }
        if bytes.len() < 12 { return Err(CorruptFontData); }
        let magic = &bytes[..4];
        let single = sfnt_magic(magic);
        let ttc = magic == b"ttcf";
        if !single && !ttc && unsupported_magic(bytes) { return Err(UnsupportedFontFormat); }
        if (collection && single) || (!collection && ttc) { return Err(UnsupportedFontFormat); }
        let (num_faces, offset) = if ttc { collection_face(bytes, settings.face_index)? }
            else if single { (1, 0) } else { return Err(CorruptFontData) };
        let face_index = settings.face_index;
        if face_index >= num_faces { return Err(FontImportError::FaceIndexOutOfBounds { face_index, num_faces }); }
        validate_directory(bytes, offset)?;
        let face = Face::parse(bytes, face_index).map_err(|_| CorruptFontData)?;
        let tables = face.tables();
        let glyph_count = face.number_of_glyphs();
        let units_per_em = face.units_per_em();
        if tables.cmap.is_none() || glyph_count == 0 || !(16..=16_384).contains(&units_per_em) { return Err(CorruptFontData); }
        let raw = face.raw_face();
        let head = raw.table(Tag::from_bytes(b"head")).ok_or(CorruptFontData)?;
        if read_u32(head, 12) != Some(0x5f0f_3cf5) { return Err(CorruptFontData); }
        let outline_kind = match &bytes[offset..offset + 4] {
            b"OTTO" if tables.cff.is_some() => FontOutlineKind::Cff,
            b"OTTO" if tables.cff2.is_some() => FontOutlineKind::Cff2,
            b"OTTO" if raw.table(Tag::from_bytes(b"CFF ")).is_some() || raw.table(Tag::from_bytes(b"CFF2")).is_some() => return Err(CorruptFontData),
            b"OTTO" => return Err(UnsupportedFontFormat),
            _ if tables.glyf.is_some() => {
                validate_glyph_offsets(raw, head, glyph_count)?;
                FontOutlineKind::TrueType
            }
            _ if tables.cff2.is_some() => FontOutlineKind::Cff2,
            _ if raw.table(Tag::from_bytes(b"glyf")).is_some() || raw.table(Tag::from_bytes(b"CFF2")).is_some() => return Err(CorruptFontData),
            _ => return Err(UnsupportedFontFormat),
        };
        let family_name = best_name(&face, name_id::TYPOGRAPHIC_FAMILY).or_else(|| best_name(&face, name_id::FAMILY))
            .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        let fs_type = match raw.table(Tag::from_bytes(b"OS/2")) {
            Some(table) => read_u16(table, 8).ok_or(CorruptFontData)?,
            None => 0,
        };
        let style = match face.style() {
            ttf_parser::Style::Normal => FontStyle::Normal,
            ttf_parser::Style::Italic => FontStyle::Italic,
            ttf_parser::Style::Oblique => FontStyle::Oblique,
        };
        Ok(Self { family_name, postscript_name: best_name(&face, name_id::POST_SCRIPT_NAME), weight: face.weight().to_number().clamp(1, 1000), style,
            units_per_em, ascender: face.ascender(), descender: face.descender(), line_gap: face.line_gap(), glyph_count, face_index, num_faces, outline_kind, fs_type })
        }
    }
}

#[cfg(feature = "font")]
fn best_name(face: &Face<'_>, id: u16) -> Option<String> {
    face.names().into_iter().filter(|name| name.name_id == id).filter_map(|name| {
        let text = name.to_string()?;
        let rank = match name.language_id { 0x0409 => 0, 0 => 1, _ => 2 };
        (!text.trim().is_empty()).then_some((rank, text))
    }).min_by_key(|(rank, _)| *rank).map(|(_, text)| text)
}

#[cfg(feature = "font")]
fn sfnt_magic(magic: &[u8]) -> bool { matches!(magic, b"\0\x01\0\0" | b"true" | b"OTTO") }

#[cfg(feature = "font")]
fn unsupported_magic(bytes: &[u8]) -> bool {
    matches!(&bytes[..4], b"wOFF" | b"wOF2" | b"\x01fcp") || [b"MZ".as_slice(), b"%!", b"\x80\x01", b"STARTFONT"].iter().any(|magic| bytes.starts_with(magic))
        || bytes.get(34..36) == Some(b"LP")
}

#[cfg(feature = "font")]
fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> { Some(u16::from_be_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?)) }
#[cfg(feature = "font")]
fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> { Some(u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?)) }

#[cfg(feature = "font")]
fn collection_face(bytes: &[u8], face_index: u32) -> Result<(u32, usize)> {
    let version = read_u32(bytes, 4).ok_or(CorruptFontData)?;
    let count = read_u32(bytes, 8).ok_or(CorruptFontData)?;
    if !matches!(version, 0x0001_0000 | 0x0002_0000) || !(1..=MAX_FONT_COLLECTION_FACES).contains(&count) { return Err(CorruptFontData); }
    let end = 12 + count as usize * 4 + if version == 0x0002_0000 { 12 } else { 0 };
    if end > bytes.len() { return Err(CorruptFontData); }
    for index in 0..count as usize {
        let offset = read_u32(bytes, 12 + index * 4).ok_or(CorruptFontData)? as usize;
        if offset < end || offset > bytes.len().saturating_sub(12) { return Err(CorruptFontData); }
    }
    if face_index >= count { return Err(FontImportError::FaceIndexOutOfBounds { face_index, num_faces: count }); }
    Ok((count, read_u32(bytes, 12 + face_index as usize * 4).ok_or(CorruptFontData)? as usize))
}

#[cfg(feature = "font")]
fn validate_directory(bytes: &[u8], offset: usize) -> Result<()> {
    if !sfnt_magic(bytes.get(offset..offset + 4).ok_or(CorruptFontData)?) { return Err(CorruptFontData); }
    let count = usize::from(read_u16(bytes, offset + 4).ok_or(CorruptFontData)?);
    let tables = bytes.get(offset + 12..offset + 12 + count * 16).ok_or(CorruptFontData)?;
    for row in tables.chunks_exact(16) {
        let start = read_u32(row, 8).ok_or(CorruptFontData)? as usize;
        let len = read_u32(row, 12).ok_or(CorruptFontData)? as usize;
        if start.checked_add(len).is_none_or(|end| end > bytes.len()) { return Err(CorruptFontData); }
    }
    Ok(())
}

#[cfg(feature = "font")]
fn validate_glyph_offsets(raw: &ttf_parser::RawFace<'_>, head: &[u8], glyph_count: u16) -> Result<()> {
    let glyf = raw.table(Tag::from_bytes(b"glyf")).ok_or(CorruptFontData)?;
    let loca = raw.table(Tag::from_bytes(b"loca")).ok_or(CorruptFontData)?;
    let short = read_u16(head, 50) == Some(0);
    let mut previous = 0;
    for index in 0..=usize::from(glyph_count) {
        let offset = if short { read_u16(loca, index * 2).map(|value| u32::from(value) * 2) } else { read_u32(loca, index * 4) };
        let offset = offset.ok_or(CorruptFontData)? as usize;
        if offset < previous || offset > glyf.len() || (offset != previous && offset - previous < 10) { return Err(CorruptFontData); }
        previous = offset;
    }
    Ok(())
}

fn metadata(path: &Path) -> Result<fs::Metadata> {
    for parent in path.ancestors().skip(1).filter(|parent| !parent.as_os_str().is_empty()) {
        let meta = fs::symlink_metadata(parent)?;
        if crate::file::is_link(&meta) || !meta.is_dir() { return Err(FontImportError::InvalidPath(path.display().to_string())); }
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || crate::file::is_link(&meta) { return Err(FontImportError::InvalidPath(path.display().to_string())); }
    Ok(meta)
}

pub(crate) fn read_font_bytes(path: &Path) -> Result<Vec<u8>> {
    collection_extension(path)?;
    if metadata(path)?.len() > MAX_FONT_ASSET_BYTES as u64 { return Err(FontFileTooLarge); }
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_FONT_ASSET_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FONT_ASSET_BYTES { return Err(FontFileTooLarge); }
    Ok(bytes)
}

pub(crate) fn read_sidecar(asset: &Path, relative: &str) -> Result<AssetMeta> {
    let sidecar = AssetMeta::sidecar_path(asset);
    let invalid = || FontImportError::SidecarInvalid(sidecar.display().to_string());
    if metadata(&sidecar)?.len() > MAX_FONT_SIDECAR_BYTES as u64 { return Err(invalid()); }
    let mut bytes = Vec::new();
    File::open(&sidecar)?.take(MAX_FONT_SIDECAR_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| invalid())?;
    if bytes.len() > MAX_FONT_SIDECAR_BYTES { return Err(invalid()); }
    decode_sidecar_bytes(&bytes, relative)
}

pub(crate) fn decode_sidecar_bytes(bytes: &[u8], relative: &str) -> Result<AssetMeta> {
    let invalid = || FontImportError::SidecarInvalid(relative.to_owned());
    let meta = if bytes.starts_with(me_base::MEBIN_MAGIC) {
        AssetMeta::parse_bytes(bytes).map_err(|error| FontImportError::SidecarInvalid(format!("{relative}: {error}")))?
    } else {
        let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
        return decode_sidecar(text, relative);
    };
    if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::Font || meta.guid.is_zero() { return Err(invalid()); }
    Ok(meta)
}

pub(crate) fn decode_sidecar(text: &str, relative: &str) -> Result<AssetMeta> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let invalid = || FontImportError::SidecarInvalid(relative.to_owned());
    let meta = if text.starts_with('{') {
        let data: serde_json::Value = serde_json::from_str(text).map_err(|_| invalid())?;
        let legacy = data.get("schemaVersion").or_else(|| data.get("schema_version"));
        if legacy.is_some_and(|version| version.as_u64() != Some(1)) || data.get("importer").is_some_and(|value| !value.as_str().is_some_and(|name| name.eq_ignore_ascii_case("font"))) {
            return Err(invalid());
        }
        let guid = data.get("guid").or_else(|| data.get("uuid")).or_else(|| data.pointer("/mengine/guid"))
            .and_then(serde_json::Value::as_str).and_then(|guid| guid.parse().ok()).ok_or_else(invalid)?;
        AssetMeta { guid, ..AssetMeta::for_path(relative, ImporterKind::Font) }
    } else {
        #[cfg(feature = "ron-format")]
        {
            ron::from_str::<AssetMeta>(text).map_err(|error| FontImportError::SidecarInvalid(format!("{relative}: {error}")))?
        }
        #[cfg(not(feature = "ron-format"))]
        {
            return Err(FontImportError::SidecarInvalid(format!("{relative}: RON format support is disabled; expected MEBIN01 binary metadata")));
        }
    };
    if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::Font || meta.guid.is_zero() { return Err(invalid()); }
    Ok(meta)
}

/// Read and validate one loose font without importing it or changing its sidecar.
/// Unimported files use face zero. An invalid selection must not silently display another face.
pub fn read_font_for_preview(path: &Path) -> Result<(Vec<u8>, FontSummary)> {
    let bytes = read_font_bytes(path)?;
    let settings = match read_sidecar(path, &path.to_string_lossy()) {
        Ok(meta) => meta.font,
        Err(FontImportError::Io(error)) if error.kind() == io::ErrorKind::NotFound => FontImportSettings::default(),
        Err(error) => return Err(error),
    };
    let summary = FontSummary::from_bytes(path, &bytes, settings)?;
    Ok((bytes, summary))
}

/// Validate and publish a new sidecar or update the selected face of an existing font.
#[cfg(feature = "ron-format")]
pub fn import_font(project: &Path, relative: &str, settings: FontImportSettings) -> Result<(AssetMeta, FontSummary)> {
    let relative = crate::sprite_index::normalize_asset_path(relative).map_err(|_| FontImportError::InvalidPath(relative.into()))?;
    import_path(&project.join(&relative), &relative, Some(settings))
}

#[cfg(feature = "ron-format")]
pub(crate) fn import_path(asset: &Path, relative: &str, settings: Option<FontImportSettings>) -> Result<(AssetMeta, FontSummary)> {
    let bytes = read_font_bytes(asset)?;
    let existing = match read_sidecar(asset, relative) {
        Ok(meta) => Some(meta),
        Err(FontImportError::Io(error)) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let chosen = settings.or_else(|| existing.as_ref().map(|meta| meta.font)).unwrap_or_default();
    let summary = FontSummary::from_bytes(asset, &bytes, chosen)?;
    let replace = existing.is_some();
    let mut meta = if let Some(meta) = existing {
        if meta.font == chosen { return Ok((meta, summary)); }
        meta
    } else {
        let guid = AssetGuid::from_hash(me_project::unique_id()?.as_bytes());
        AssetMeta { guid, ..AssetMeta::for_path(relative, ImporterKind::Font) }
    };
    meta.font = chosen;
    me_project::atomic_ron(&AssetMeta::sidecar_path(asset), &meta, replace)?;
    Ok((meta, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_import_settings_defaults_and_clamping() {
        let defaults = FontImportSettings::default();
        assert!(defaults.is_default());
        assert!(!defaults.has_sdf_overrides());
        assert_eq!(
            (defaults.face_index, defaults.sdf_enabled, defaults.sdf_glyph_size, defaults.sdf_spread),
            (0, false, 48, 8)
        );
        assert_eq!(defaults.effective_sdf_glyph_size(), 48);
        assert_eq!(defaults.effective_sdf_spread(), 8);

        let zero = FontImportSettings { sdf_glyph_size: 0, sdf_spread: 0, ..defaults };
        assert_eq!(zero.effective_sdf_glyph_size(), 48);
        assert_eq!(zero.effective_sdf_spread(), 8);

        let low = FontImportSettings { sdf_glyph_size: 8, sdf_spread: 1, ..defaults };
        assert_eq!(low.effective_sdf_glyph_size(), 24);
        assert_eq!(low.effective_sdf_spread(), 2);

        let high = FontImportSettings { sdf_glyph_size: 256, sdf_spread: 64, ..defaults };
        assert_eq!(high.effective_sdf_glyph_size(), 96);
        assert_eq!(high.effective_sdf_spread(), 16);

        let face_only = FontImportSettings { face_index: 2, ..defaults };
        assert!(!face_only.is_default());
        assert!(!face_only.has_sdf_overrides());
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn font_import_settings_legacy_ron_and_custom_roundtrip() {
        let legacy: FontImportSettings = ron::from_str("(face_index: 3)").unwrap();
        assert_eq!(legacy, FontImportSettings { face_index: 3, ..Default::default() });
        assert_eq!((legacy.sdf_enabled, legacy.sdf_glyph_size, legacy.sdf_spread), (false, 48, 8));

        let empty: FontImportSettings = ron::from_str("()").unwrap();
        assert!(empty.is_default());

        let mut meta = AssetMeta::for_path("assets/Fonts/Ui.ttf", ImporterKind::Font);
        let default_ron = ron::to_string(&meta).unwrap();
        assert!(!default_ron.contains("font:"));

        meta.font = FontImportSettings {
            face_index: 1,
            sdf_enabled: true,
            sdf_glyph_size: 64,
            sdf_spread: 12,
        };
        let encoded = ron::to_string(&meta).unwrap();
        let decoded: AssetMeta = ron::from_str(&encoded).unwrap();
        assert_eq!(decoded.font, meta.font);
    }

    #[test]
    fn font_import_settings_binary_meta_roundtrips_default_face_and_sdf() {
        let mut meta = AssetMeta::for_path("assets/Fonts/Ui.ttf", ImporterKind::Font);
        let default_bin = meta.encode_bin().unwrap();
        assert!(!default_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));
        assert_eq!(AssetMeta::parse_bytes(&default_bin).unwrap().font, FontImportSettings::default());

        meta.font.face_index = 2;
        let face_bin = meta.encode_bin().unwrap();
        assert!(!face_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));
        assert_eq!(AssetMeta::parse_bytes(&face_bin).unwrap().font, meta.font);

        meta.font = FontImportSettings {
            face_index: 1,
            sdf_enabled: true,
            sdf_glyph_size: 72,
            sdf_spread: 10,
        };
        let sdf_bin = meta.encode_bin().unwrap();
        assert!(!sdf_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));
        let decoded = AssetMeta::parse_bytes(&sdf_bin).unwrap();
        assert_eq!(decoded.guid, meta.guid);
        assert_eq!(decoded.font, meta.font);

        meta.texture.anisotropy = 8;
        let combined_bin = meta.encode_bin().unwrap();
        assert!(!combined_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));
        let decoded = AssetMeta::parse_bytes(&combined_bin).unwrap();
        assert_eq!(decoded.texture, meta.texture);
        assert_eq!(decoded.font, meta.font);
    }
}
