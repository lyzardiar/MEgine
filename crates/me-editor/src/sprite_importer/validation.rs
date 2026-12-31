//! Sprite draft field errors and disk identity checks.

use crate::sprite_draft_feedback::{FileStamp, check_bytes, file_stamp, read_optional};
use me_asset::{AssetMeta, ImporterKind, SpriteImportSettings};
use std::path::Path;

pub(super) struct InputError {
    pub raw: String,
    pub reason: String,
}

pub(super) struct ImportSnapshot {
    pub meta: Option<AssetMeta>,
    sidecar: Option<Vec<u8>>,
    source: blake3::Hash,
}

impl ImportSnapshot {
    pub(super) fn read(path: &Path) -> Result<(Self, [u32; 2]), String> {
        let (bytes, source) = source_bytes(path)?;
        Self::from_bytes(path, &bytes, source)
    }

    pub(super) fn from_bytes(path: &Path, bytes: &[u8], source: blake3::Hash) -> Result<(Self, [u32; 2]), String> {
        let size = me_asset::source_image_dimensions(path, bytes)
            .map(|(w, h)| [w, h]).map_err(|err| format!("Read Sprite source dimensions {}: {err}", path.display()))?;
        let sidecar_path = AssetMeta::sidecar_path(path);
        let sidecar = read_optional(&sidecar_path).map_err(|err| format!("Read Sprite sidecar {}: {err}", sidecar_path.display()))?;
        let meta = sidecar.as_ref().map(|_| AssetMeta::read(path, "", ImporterKind::Sprite))
            .transpose().map_err(|err| format!("Read Sprite sidecar {}: {err}", sidecar_path.display()))?;
        check_bytes(&sidecar_path, "Sprite sidecar", &sidecar)?;
        Ok((Self { meta, sidecar, source }, size))
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        self.source == other.source && self.sidecar == other.sidecar
    }

    pub(super) fn check(&self, path: &Path) -> Result<(), String> {
        self.checked_source(path)?;
        self.check_sidecar(path)
    }

    pub(super) fn checked_source(&self, path: &Path) -> Result<Vec<u8>, String> {
        let (bytes, current) = source_bytes(path)?;
        if self.source != current {
            return Err(format!("Sprite source {} changed on disk. Restore it and retry, or Cancel to reload.", path.display()));
        }
        Ok(bytes)
    }

    fn check_sidecar(&self, path: &Path) -> Result<(), String> {
        check_bytes(&AssetMeta::sidecar_path(path), "Sprite sidecar", &self.sidecar)
    }
}

fn source_bytes(path: &Path) -> Result<(Vec<u8>, blake3::Hash), String> {
    let bytes = read_optional(path).map_err(|err| format!("Read Sprite source {}: {err}", path.display()))?
        .ok_or_else(|| format!("Sprite source {} is missing. Restore it and retry, or Cancel to reload.", path.display()))?;
    let hash = blake3::hash(&bytes);
    Ok((bytes, hash))
}

pub(super) fn disk_stamps(path: &Path) -> [FileStamp; 2] { [file_stamp(path), file_stamp(&AssetMeta::sidecar_path(path))] }

pub(super) fn same_settings(a: &SpriteImportSettings, b: &SpriteImportSettings) -> bool {
    a == b || a.pixels_per_unit.to_bits() == b.pixels_per_unit.to_bits()
        && a.pivot.map(f32::to_bits) == b.pivot.map(f32::to_bits) && a.border.map(f32::to_bits) == b.border.map(f32::to_bits)
        && a.filter_mode == b.filter_mode && a.srgb == b.srgb && a.mode == b.mode && a.next_slice_id == b.next_slice_id
        && a.normal_map_guid == b.normal_map_guid && a.normal_map_path == b.normal_map_path
        && a.slices.len() == b.slices.len() && a.slices.iter().zip(&b.slices).all(|(a, b)| a.id == b.id && a.name == b.name && a.rect_px == b.rect_px
            && a.pivot.map(|v| v.map(f32::to_bits)) == b.pivot.map(|v| v.map(f32::to_bits))
            && a.border.map(|v| v.map(f32::to_bits)) == b.border.map(|v| v.map(f32::to_bits)))
}

pub(super) fn scalar(raw: &str, label: &str, range: std::ops::RangeInclusive<f32>, units: &str) -> Result<f32, String> {
    raw.trim().parse::<f32>().ok().filter(|value| range.contains(value))
        .ok_or_else(|| format!("{label} requires a value from {} to {}{units}.", range.start(), range.end()))
}
