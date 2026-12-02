//! Runtime normal-map residency and read-only diagnostics shared by Editor and Player.

use super::{AtlasSample, FileStamp, ResidentTextures, SpriteAssets, SpriteSampling, describe, file_stamp, load_page, page_fallback_warning};
use crate::{SceneRenderer, SpriteTexture};
use me_asset::{AssetMeta, ResolvedSpriteNormal, SpriteAssetSource, SpriteAtlasCatalog, SpriteKey, SpriteNormalIssue, SpriteNormalMissingReason, SpriteRegion};
use me_base::AssetGuid;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
#[path = "sprite_normal_assets/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteNormalState {
    Unpaired,
    AtlasLinearPage,
    ScatterLinear,
    SourceFallback,
    FlatFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteNormalTone { Muted, Ok, Warn, Error }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpriteNormalDiagnosticCode { Missing, ColorSpaceMismatch, SizeMismatch }

impl SpriteNormalDiagnosticCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "SpriteNormalMissing",
            Self::ColorSpaceMismatch => "SpriteNormalColorSpaceMismatch",
            Self::SizeMismatch => "SpriteNormalSizeMismatch",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteNormalDiagnostic {
    pub code: SpriteNormalDiagnosticCode,
    pub detail: String,
    pub asset_issue: Option<SpriteNormalIssue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteNormalStatus {
    pub state: SpriteNormalState,
    pub albedo: SpriteKey,
    /// Project-relative path for Open Importer.
    pub importer_path: String,
    pub normal_guid: Option<AssetGuid>,
    /// Resolved project-relative source path, or the last authored hint if unresolved.
    pub normal_path: String,
    pub albedo_size_px: Option<[u32; 2]>,
    pub normal_size_px: Option<[u32; 2]>,
    /// Actual sampling route. Flat and unpaired states have no texture sample.
    pub sampling: Option<SpriteSampling>,
    /// Atlas Inspector target, including the published page even after scatter fallback.
    pub atlas: Option<AtlasSample>,
    /// Physical atlas page path for fixtures and diagnostics.
    pub atlas_page_path: Option<PathBuf>,
    pub fallback_reason: Option<String>,
    pub diagnostic: Option<SpriteNormalDiagnostic>,
}

impl SpriteNormalStatus {
    pub fn tone(&self) -> SpriteNormalTone {
        match self.state {
            SpriteNormalState::Unpaired => SpriteNormalTone::Muted,
            SpriteNormalState::AtlasLinearPage | SpriteNormalState::ScatterLinear => SpriteNormalTone::Ok,
            SpriteNormalState::SourceFallback => SpriteNormalTone::Warn,
            SpriteNormalState::FlatFallback if self.diagnostic.as_ref().is_some_and(|issue| {
                issue.code == SpriteNormalDiagnosticCode::ColorSpaceMismatch
                    || matches!(issue.asset_issue, Some(SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Importer(_), .. }))
            }) => SpriteNormalTone::Warn,
            SpriteNormalState::FlatFallback => SpriteNormalTone::Error,
        }
    }

    fn new(albedo: SpriteKey, source: &SpriteAssetSource) -> Self {
        Self { state: SpriteNormalState::Unpaired, albedo, importer_path: source.relative.clone(),
            normal_guid: source.meta.sprite.normal_map_guid, normal_path: source.meta.sprite.normal_map_path.trim().to_owned(),
            albedo_size_px: None, normal_size_px: None, sampling: None, atlas: None, atlas_page_path: None, fallback_reason: None, diagnostic: None }
    }

    fn flat(&mut self, diagnostic: SpriteNormalDiagnostic) {
        self.state = SpriteNormalState::FlatFallback;
        if self.fallback_reason.is_none() { self.fallback_reason = Some(diagnostic.detail.clone()); }
        self.diagnostic = Some(diagnostic);
    }
}

struct ResolvedNormal {
    status: SpriteNormalStatus,
    texture: Option<SpriteTexture>,
}

type DiagnosticKey = (SpriteNormalDiagnosticCode, AssetGuid, Option<AssetGuid>, String);

#[derive(Default)]
pub(super) struct NormalCache {
    ready_albedos: HashSet<SpriteKey>,
    results: HashMap<SpriteKey, ResolvedNormal>,
    files: HashMap<PathBuf, Option<FileStamp>>,
    source_guids: HashSet<AssetGuid>,
    reported: HashSet<DiagnosticKey>,
    reported_pages: HashSet<String>,
    warnings: Vec<String>,
}

impl NormalCache {
    pub(super) fn record_albedo(&mut self, key: SpriteKey, ready: bool) {
        if ready { self.ready_albedos.insert(key); }
        else {
            self.ready_albedos.remove(&key);
            self.results.remove(&key);
        }
    }

    pub(super) fn refresh(&mut self, resident: &mut ResidentTextures) {
        // Keep the GPU slot IDs. Explicit reimport also invalidates an equal-stamp source.
        for guid in self.source_guids.drain() { resident.sources.remove(&guid); }
        self.ready_albedos.clear();
        self.results.clear();
        self.files.clear();
        self.reported.clear();
        self.reported_pages.clear();
        self.warnings.clear();
    }

    pub(super) fn drain_warnings(&mut self, warnings: &mut Vec<String>) {
        warnings.append(&mut self.warnings);
    }

    fn watch(&mut self, path: &Path) {
        for path in [path.to_owned(), AssetMeta::sidecar_path(path)] {
            self.files.entry(path.clone()).or_insert_with(|| file_stamp(&path));
        }
    }

    fn warn_diagnostic(&mut self, status: &SpriteNormalStatus) {
        let Some(issue) = &status.diagnostic else { return };
        let identity = (issue.code, status.albedo.guid, status.normal_guid, status.normal_path.clone());
        if self.reported.insert(identity) {
            let code = issue.code.as_str();
            let message = format!("[{code}] Sprite {} normal {:?} at {:?}: {}", status.albedo.guid, status.normal_guid, status.normal_path, issue.detail);
            tracing::warn!(code, albedo_guid = %status.albedo.guid, normal_guid = ?status.normal_guid, normal_path = %status.normal_path, "{message}");
            self.warnings.push(message);
        }
    }

    fn warn_page(&mut self, atlas: &AtlasSample, reason: &str) {
        let warning = page_fallback_warning(atlas, reason);
        if self.reported_pages.insert(warning.clone()) {
            tracing::warn!("{warning}");
            self.warnings.push(warning);
        }
    }
}

impl SpriteAssets {
    /// Inspect the most recent actual sample, including the selected source and recovery targets.
    /// A paired key has a status after resolve_normal, and refresh invalidates the previous status.
    pub fn normal_status(&self, albedo: SpriteKey) -> Option<SpriteNormalStatus> {
        if let Some(result) = self.normals.results.get(&albedo) { return Some(result.status.clone()); }
        let source = self.index.resolve(Some(albedo.guid), "").ok()?;
        if !source.meta.sprite.is_normal_unpaired() { return None; }
        Some(SpriteNormalStatus::new(albedo, source))
    }

    /// Source and sidecar polling for hosts that watch files outside their existing asset index.
    /// Call refresh when this, atlas_pages_changed, or the atlas catalog publication changes.
    pub fn normal_files_changed(&self) -> bool {
        self.normals.files.iter().any(|(path, stamp)| file_stamp(path) != *stamp)
    }

    /// Publish the normal used by world Sprite drawing, including removal on Flat fallback.
    pub fn bind_world_normal(&mut self, renderer: &mut SceneRenderer, albedo: SpriteKey) -> Option<SpriteSampling> {
        let resolved = self.resolve_normal(renderer, albedo);
        renderer.bind_sprite_normal(albedo, resolved.as_ref().map(|(texture, _)| *texture));
        resolved.map(|(_, sampling)| sampling)
    }

    /// Resolve the normal for an albedo previously returned by this SpriteAssets instance.
    /// The region is relative to the albedo slice, with its own page UVs and integer texel base.
    pub fn resolve_normal(&mut self, renderer: &mut SceneRenderer, albedo: SpriteKey) -> Option<(SpriteTexture, SpriteSampling)> {
        if !self.normals.ready_albedos.contains(&albedo) { return None; }
        if let Some(result) = self.normals.results.get(&albedo) {
            return result.texture.zip(result.status.sampling.clone());
        }

        let source = self.index.resolve(Some(albedo.guid), "").ok()?;
        let mut status = SpriteNormalStatus::new(albedo, source);
        self.normals.watch(&source.path);
        let texture = match self.index.resolve_normal_pair(albedo) {
            Ok(Some(pair)) => {
                status.normal_guid = Some(pair.key.guid);
                status.normal_path.clone_from(&pair.source.relative);
                status.albedo_size_px = Some(pair.albedo_size_px);
                status.normal_size_px = Some(pair.normal_size_px);
                self.normals.watch(&pair.source.path);
                let region = SpriteRegion { filter_mode: pair.normal_filter_mode, ..pair.region };
                match load_normal_atlas(renderer, &self.atlas, &mut self.resident, pair, &mut status) {
                    Ok(Some(texture)) => Some(texture),
                    atlas_result => {
                        if let Err(reason) = atlas_result {
                            if let Some(atlas) = status.atlas.as_ref().filter(|atlas| self.atlas.is_current(atlas.guid)) { self.normals.warn_page(atlas, &reason); }
                            status.fallback_reason = Some(reason);
                        }
                        self.normals.source_guids.insert(pair.key.guid);
                        match self.resident.load_source(&self.project, &mut self.cache, pair.source, renderer, Some(pair.normal_size_px)) {
                            Ok(image) => {
                                let path = status.normal_path.clone();
                                if let (Some(atlas), Some(reason)) = (&status.atlas, &status.fallback_reason) {
                                    status.state = SpriteNormalState::SourceFallback;
                                    status.sampling = Some(SpriteSampling::SourceFallback { path, atlas: atlas.clone(), reason: reason.clone() });
                                } else {
                                    status.state = SpriteNormalState::ScatterLinear;
                                    status.sampling = Some(SpriteSampling::Source { path });
                                }
                                Some(describe(image, region, region.rect_px))
                            }
                            Err(error) => {
                                status.flat(SpriteNormalDiagnostic { code: SpriteNormalDiagnosticCode::Missing, detail: error, asset_issue: None });
                                None
                            }
                        }
                    }
                }
            }
            Ok(None) => return None,
            Err(SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Albedo(_), .. }) => return None,
            Err(issue) => {
                status.normal_guid = issue.normal_guid();
                status.normal_path = issue.normal_path().to_owned();
                if let Some(path) = relative_hint(&status.normal_path) { self.normals.watch(&self.project.join(path)); }
                if let SpriteNormalIssue::SizeMismatch { albedo_size_px, normal_size_px, .. } = &issue {
                    status.albedo_size_px = Some(*albedo_size_px);
                    status.normal_size_px = Some(*normal_size_px);
                }
                status.flat(asset_diagnostic(issue));
                None
            }
        };
        self.normals.warn_diagnostic(&status);
        let sampling = status.sampling.clone();
        self.normals.results.insert(albedo, ResolvedNormal { status, texture });
        texture.zip(sampling)
    }

}

impl SceneRenderer {
    /// Bind a resident linear normal sample for a world Sprite or an isolated editor preview.
    pub fn bind_sprite_normal(&mut self, key: SpriteKey, texture: Option<SpriteTexture>) {
        let key = (key.guid, key.slice_id);
        let previous = match texture {
            Some(texture) => self.frame_2d.sprite_normals.insert(key, texture),
            None => self.frame_2d.sprite_normals.remove(&key),
        };
        if previous != texture { self.invalidate_frame_debug_resources(); }
    }
}

fn load_normal_atlas(renderer: &mut SceneRenderer, atlas: &SpriteAtlasCatalog, resident: &mut ResidentTextures, pair: ResolvedSpriteNormal<'_>, status: &mut SpriteNormalStatus) -> Result<Option<SpriteTexture>, String> {
    let Some((manifest, entry)) = atlas.lookup(pair.key) else {
        if let Some((manifest, entry, reason)) = atlas.stale_entry(pair.key) {
            status.atlas = Some(AtlasSample::from_manifest(atlas, manifest, entry.page_index));
            status.atlas_page_path = atlas.page_path(manifest, entry.page_index);
            return Err(reason.to_owned());
        }
        return Ok(None);
    };
    let page = entry.page_index;
    let sample = AtlasSample::from_manifest(atlas, manifest, page);
    status.atlas_page_path = atlas.page_path(manifest, page);
    status.atlas = Some(sample.clone());
    if manifest.pages[page as usize].srgb { return Err("normal map requires a linear atlas page".into()); }
    let region = SpriteRegion { filter_mode: pair.normal_filter_mode, ..pair.region };
    let rect = entry.content_rect_px;
    // A manual crop or a crop derived from another albedo can share the size but not the origin.
    if pair.atlas_key().is_none() || rect[2..] != region.rect_px[2..]
        || atlas.derived_normal_source_rect(pair.key).is_some_and(|source| source != region.rect_px) {
        return Err("normal atlas slice differs from the albedo source region; repack the atlas".into());
    }
    let image = load_page(atlas, manifest, page, resident, renderer)?;
    status.state = SpriteNormalState::AtlasLinearPage;
    status.sampling = Some(SpriteSampling::Atlas(sample));
    Ok(Some(describe(image, region, rect)))
}

fn asset_diagnostic(issue: SpriteNormalIssue) -> SpriteNormalDiagnostic {
    let (code, detail) = match &issue {
        SpriteNormalIssue::Missing { reason, .. } => (SpriteNormalDiagnosticCode::Missing, reason.to_string()),
        SpriteNormalIssue::ColorSpaceMismatch { .. } => (SpriteNormalDiagnosticCode::ColorSpaceMismatch, "normal map has sRGB enabled".into()),
        SpriteNormalIssue::SizeMismatch { albedo_size_px: [aw, ah], normal_size_px: [nw, nh], .. } =>
            (SpriteNormalDiagnosticCode::SizeMismatch, format!("normal size {nw}×{nh} px differs from albedo {aw}×{ah} px")),
    };
    SpriteNormalDiagnostic { code, detail, asset_issue: Some(issue) }
}

fn relative_hint(hint: &str) -> Option<PathBuf> {
    let path = PathBuf::from(hint.replace('\\', "/"));
    (!hint.is_empty() && path.components().all(|part| matches!(part, Component::Normal(_)))).then_some(path)
}
