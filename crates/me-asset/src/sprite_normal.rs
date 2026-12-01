use super::{SpriteAssetIndex, SpriteAssetSource, SpriteKey};
use crate::cooker::decode_sprite_rgba8;
use crate::meta::ASSET_META_SCHEMA_VERSION;
use crate::{AssetError, ImporterKind, SpriteFilterMode, SpriteImportSettings, SpriteRegion};
use me_base::AssetGuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SpriteNormalScaleIssue {
    #[error("normal scale must be finite")]
    NonFinite,
    #[error("normal scale must be within 0..=2")]
    OutOfRange,
}

/// Return the effective strength and its diagnostic while retaining the authored value.
pub fn effective_sprite_normal_scale(scale: f32) -> (f32, Option<SpriteNormalScaleIssue>) {
    if !scale.is_finite() { return (0.0, Some(SpriteNormalScaleIssue::NonFinite)); }
    let clamped = scale.clamp(0.0, 2.0);
    (clamped, (clamped != scale).then_some(SpriteNormalScaleIssue::OutOfRange))
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedSpriteNormal<'a> {
    pub key: SpriteKey,
    pub source: &'a SpriteAssetSource,
    pub albedo_size_px: [u32; 2],
    pub normal_size_px: [u32; 2],
    /// The normal uses this albedo region in source pixels, including for Multiple sprites.
    pub region: SpriteRegion,
    pub normal_filter_mode: SpriteFilterMode,
}

impl ResolvedSpriteNormal<'_> {
    /// Key for a current atlas lookup. A manual normal crop with a different source
    /// rectangle must use the normal source image and the albedo crop instead.
    pub fn atlas_key(&self) -> Option<SpriteKey> {
        let slices = &self.source.meta.sprite.slices;
        (self.key.slice_id == 0 || slices.is_empty()
            || slices.iter().any(|slice| slice.id == self.key.slice_id && slice.rect_px == self.region.rect_px)).then_some(self.key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpriteNormalMissingReason {
    #[error("albedo unavailable: {0}")]
    Albedo(String),
    #[error("invalid normal identity: {0}")]
    InvalidIdentity(String),
    #[error("{0}")]
    Source(String),
    #[error("uses the {0:?} importer, expected Sprite")]
    Importer(ImporterKind),
    #[error("normal image could not be read or decoded: {0}")]
    Decode(String),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpriteNormalIssue {
    #[error("SpriteNormalMissing: {normal_path:?} ({normal_guid:?}): {reason}")]
    Missing { normal_guid: Option<AssetGuid>, normal_path: String, reason: SpriteNormalMissingReason },
    #[error("SpriteNormalColorSpaceMismatch: {normal_path:?} ({normal_guid}) has sRGB enabled")]
    ColorSpaceMismatch { normal_guid: AssetGuid, normal_path: String },
    #[error("SpriteNormalSizeMismatch: {normal_path:?} ({normal_guid}) size {normal_size_px:?} differs from albedo {albedo_size_px:?}")]
    SizeMismatch { normal_guid: AssetGuid, normal_path: String, albedo_size_px: [u32; 2], normal_size_px: [u32; 2] },
}

impl SpriteNormalIssue {
    pub fn normal_guid(&self) -> Option<AssetGuid> {
        match self {
            Self::Missing { normal_guid, .. } => *normal_guid,
            Self::ColorSpaceMismatch { normal_guid, .. } | Self::SizeMismatch { normal_guid, .. } => Some(*normal_guid),
        }
    }

    pub fn normal_path(&self) -> &str {
        match self {
            Self::Missing { normal_path, .. } | Self::ColorSpaceMismatch { normal_path, .. } | Self::SizeMismatch { normal_path, .. } => normal_path,
        }
    }
}

impl SpriteAssetIndex {
    /// Resolve and validate a Sprite's authored normal binding on the CPU.
    /// Call on asset refresh, after validating the main Sprite. Unpaired Sprites perform no image reads.
    pub fn resolve_normal_pair(&self, albedo: SpriteKey) -> Result<Option<ResolvedSpriteNormal<'_>>, SpriteNormalIssue> {
        let source = self.normal_albedo(albedo)?;
        self.resolve_normal_pair_from(source, albedo.slice_id, &source.meta.sprite)
    }

    /// Validate unsaved Sprite Importer settings against the same indexed assets.
    pub fn resolve_normal_pair_with_settings(&self, albedo: SpriteKey, settings: &SpriteImportSettings) -> Result<Option<ResolvedSpriteNormal<'_>>, SpriteNormalIssue> {
        if settings.is_normal_unpaired() { return Ok(None); }
        self.resolve_normal_pair_from(self.normal_albedo(albedo)?, albedo.slice_id, settings)
    }

    fn normal_albedo(&self, key: SpriteKey) -> Result<&SpriteAssetSource, SpriteNormalIssue> {
        self.resolve(Some(key.guid), "").map_err(|err| missing(None, "", SpriteNormalMissingReason::Albedo(err.to_string())))
    }

    fn resolve_normal_pair_from(&self, albedo: &SpriteAssetSource, slice_id: u32, settings: &SpriteImportSettings) -> Result<Option<ResolvedSpriteNormal<'_>>, SpriteNormalIssue> {
        if settings.is_normal_unpaired() { return Ok(None); }
        let albedo_error = |err: AssetError| missing(settings.normal_map_guid, &settings.normal_map_path, SpriteNormalMissingReason::Albedo(format!("{}: {err}", albedo.relative)));
        let albedo_size = albedo.dimensions().map_err(albedo_error)?;
        let region = settings.region(albedo_size, slice_id).map_err(albedo_error)?;
        let Some(normal) = self.normal_source_for(albedo, settings)? else { return Ok(None); };
        Self::validate_normal_pair(normal, slice_id, albedo_size, region, || {
            let decoded = decode_sprite_rgba8(&std::fs::read(&normal.path)?)?;
            Ok([decoded.width(), decoded.height()])
        }).map(Some)
    }

    pub(crate) fn normal_source_for(&self, albedo: &SpriteAssetSource, settings: &SpriteImportSettings) -> Result<Option<&SpriteAssetSource>, SpriteNormalIssue> {
        if settings.is_normal_unpaired() { return Ok(None); }
        let guid = settings.normal_map_guid;
        let hint = settings.normal_map_path.trim();
        let identity_error = |reason| missing(guid, hint, SpriteNormalMissingReason::InvalidIdentity(reason));
        let candidate = if let Some(guid) = guid {
            check_normal_guid(guid, albedo.meta.guid).map_err(identity_error)?;
            self.normal_path_for_guid(guid).map_err(identity_error)?
        } else {
            None
        };
        let relative = match candidate {
            Some(relative) => relative.to_owned(),
            None => self.path_hint(hint).map_err(|err| identity_error(err.to_string()))?.unwrap_or_default(),
        };
        let (actual_guid, importer) = if let Some(source) = self.sources.get(&relative) {
            (source.meta.guid, ImporterKind::Sprite)
        } else if let Some(&identity) = self.other_importers.get(&relative) {
            identity
        } else {
            let reason = self.invalid_sidecars.get(&relative).map_or_else(|| "missing Sprite source or sidecar".into(), |err| format!("invalid Sprite sidecar: {err}"));
            return Err(missing(guid, &relative, SpriteNormalMissingReason::Source(reason)));
        };
        if guid.is_some_and(|guid| guid != actual_guid) {
            return Err(identity_error(format!("identity conflict: {relative} has GUID {actual_guid}, expected {guid:?}")));
        }
        check_normal_guid(actual_guid, albedo.meta.guid).map_err(|reason| missing(Some(actual_guid), &relative, SpriteNormalMissingReason::InvalidIdentity(reason)))?;
        if guid.is_none() {
            self.normal_path_for_guid(actual_guid).map_err(|reason| missing(Some(actual_guid), &relative, SpriteNormalMissingReason::InvalidIdentity(reason)))?;
        }
        if importer != ImporterKind::Sprite {
            return Err(missing(Some(actual_guid), &relative, SpriteNormalMissingReason::Importer(importer)));
        }
        let normal = &self.sources[&relative];
        if !(1..=ASSET_META_SCHEMA_VERSION).contains(&normal.meta.schema_version) {
            return Err(missing(Some(actual_guid), &relative, SpriteNormalMissingReason::Source(format!("unsupported Sprite sidecar schema {}", normal.meta.schema_version))));
        }
        Ok(Some(normal))
    }

    fn normal_path_for_guid(&self, guid: AssetGuid) -> Result<Option<&str>, String> {
        let mut paths = self.by_guid.get(&guid).into_iter().flatten().chain(self.other_by_guid.get(&guid).into_iter().flatten()).map(String::as_str);
        let first = paths.next();
        if let (Some(first), Some(second)) = (first, paths.next()) {
            let duplicates = [first, second].into_iter().chain(paths).collect::<Vec<_>>().join(", ");
            return Err(format!("duplicate normal GUID {guid}: {duplicates}"));
        }
        Ok(first)
    }

    pub(crate) fn validate_normal_pair(normal: &SpriteAssetSource, slice_id: u32, albedo_size_px: [u32; 2], region: SpriteRegion, dimensions: impl FnOnce() -> Result<[u32; 2], AssetError>) -> Result<ResolvedSpriteNormal<'_>, SpriteNormalIssue> {
        let normal_guid = normal.meta.guid;
        if normal.meta.sprite.srgb {
            return Err(SpriteNormalIssue::ColorSpaceMismatch { normal_guid, normal_path: normal.relative.clone() });
        }
        let normal_size_px = dimensions().map_err(|err| missing(Some(normal_guid), &normal.relative, SpriteNormalMissingReason::Decode(err.to_string())))?;
        if albedo_size_px != normal_size_px {
            return Err(SpriteNormalIssue::SizeMismatch { normal_guid, normal_path: normal.relative.clone(), albedo_size_px, normal_size_px });
        }
        let key = SpriteKey { guid: normal_guid, slice_id };
        Ok(ResolvedSpriteNormal { key, source: normal, albedo_size_px, normal_size_px, region, normal_filter_mode: normal.meta.sprite.filter_mode })
    }
}

fn check_normal_guid(guid: AssetGuid, albedo: AssetGuid) -> Result<(), String> {
    if guid.is_zero() { return Err("normal GUID must be nonzero".into()); }
    if guid == albedo { return Err("normal cannot reference its own albedo".into()); }
    Ok(())
}

fn missing(normal_guid: Option<AssetGuid>, normal_path: &str, reason: SpriteNormalMissingReason) -> SpriteNormalIssue {
    SpriteNormalIssue::Missing { normal_guid, normal_path: normal_path.to_owned(), reason }
}
