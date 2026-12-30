//! Shared Editor and Player Sprite asset resolution and GPU residency.

#[path = "sprite_normal_assets.rs"]
pub mod sprite_normal_assets;
mod inline;
pub mod vfs;
pub use inline::{InlineSpriteSample, InlineSpriteState};
pub use vfs::VfsSpriteAssets;
mod world_mask;
pub use world_mask::{SpriteMaskAssets, SpriteMaskSample};

#[cfg(test)]
mod tests;

use crate::SceneRenderer;
use sprite_normal_assets::NormalCache;
use crate::sprite_pass::SpriteTexture;
pub use crate::sprite_pass::sprite_filter;
use me_asset::{CookCache, CookedTexture, CookedTextureFormat, SpriteAssetIndex, SpriteAssetSource, SpriteAtlasCatalog, SpriteAtlasManifest, SpriteImportSettings, SpriteKey, SpriteRegion, CookKey};
use me_base::AssetGuid;
use me_gpu::BindlessTextureTable;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// Sprite texture payload described by the resident GPU texture handles.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SpriteMemoryStats {
    pub resident_slots: usize,
    pub known_payload_bytes: u64,
    pub unknown_payload_slots: usize,
}
use std::time::SystemTime;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SpriteReference {
    pub guid: Option<AssetGuid>,
    pub path: String,
    pub slice_id: u32,
}

impl SpriteReference {
    pub fn is_empty(&self) -> bool { self.guid.is_none() && self.path.is_empty() && self.slice_id == 0 }
}

#[derive(Clone, Copy)]
pub struct AtlasPageTexture {
    pub texture: u16,
    pub size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadedSprite {
    pub key: SpriteKey,
    pub texture: SpriteTexture,
}

/// The resolved draw binding and its immutable base-level Alpha, stored row-major at 1 B/px.
/// Size, slice and filter come from `sprite.texture` for either an atlas page or a source image.
pub struct LoadedSpriteAlpha {
    pub sprite: LoadedSprite,
    pub sampling: SpriteSampling,
    pub alpha: Arc<[u8]>,
}

/// Source import metadata paired with the Alpha backing image chosen for the same slice.
pub struct LoadedSpriteSourceAlpha {
    pub source: SpriteRegion,
    pub binding: LoadedSpriteAlpha,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SpriteSourceAlphaError {
    MissingSource(String),
    InvalidSlice(String),
    UnreadableAlpha(String),
}

impl std::fmt::Display for SpriteSourceAlphaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingSource(reason) | Self::InvalidSlice(reason) | Self::UnreadableAlpha(reason) => f.write_str(reason),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasSwapAssetIssue { MissingSprite, MissingSlice, AtlasUnavailable, NotReady }

struct SpriteResolveError {
    issue: CanvasSwapAssetIssue,
    reason: String,
}

impl From<SpriteSourceAlphaError> for SpriteResolveError {
    fn from(error: SpriteSourceAlphaError) -> Self {
        let issue = match error {
            SpriteSourceAlphaError::MissingSource(_) => CanvasSwapAssetIssue::MissingSprite,
            SpriteSourceAlphaError::InvalidSlice(_) => CanvasSwapAssetIssue::MissingSlice,
            SpriteSourceAlphaError::UnreadableAlpha(_) => CanvasSwapAssetIssue::NotReady,
        };
        Self { issue, reason: error.to_string() }
    }
}

#[derive(Clone, Debug)]
pub struct SpriteAtlasBinding {
    pub guid: AssetGuid,
    pub generation: String,
    pub page: u32,
}

pub mod scene_warmup;

type TextureStamp = (Option<FileStamp>, Option<FileStamp>);

#[derive(Clone, Default)]
struct ResidentTextures {
    staged_stamps: Option<HashMap<PathBuf, TextureStamp>>,
    source_slots: HashMap<AssetGuid, u16>,
    page_slots: HashMap<(AssetGuid, u32), u16>,
    source_sizes: HashMap<AssetGuid, (Option<FileStamp>, [u32; 2])>,
    sources: HashMap<AssetGuid, ResidentSource>,
    pages: HashMap<(AssetGuid, u32), ResidentPage>,
}

#[derive(Clone)]
struct ResidentSource {
    path: PathBuf,
    key: CookKey,
    stamp: (Option<FileStamp>, Option<FileStamp>),
    srgb: bool,
    image: ResidentImage,
}

#[derive(Clone)]
struct ResidentImage {
    gpu: AtlasPageTexture,
    alpha: Arc<[u8]>,
}

impl ResidentImage {
    fn upload(renderer: &mut SceneRenderer, previous: Option<u16>, cooked: &CookedTexture) -> Result<Self, String> {
        let gpu = renderer.upload_sprite_page(previous, cooked)?;
        // The upload validates all RGBA8 mip ranges. Read only the base level used by the mask.
        let base = &cooked.data[..cooked.mips[0].byte_len as usize];
        let alpha = base.chunks_exact(4).map(|pixel| pixel[3]).collect();
        Ok(Self { gpu, alpha })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct FileStamp(SystemTime, u64);

#[derive(Clone)]
struct ResidentPage {
    path: Option<PathBuf>,
    modified: Option<FileStamp>,
    image: Result<ResidentImage, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AtlasSample {
    pub guid: AssetGuid,
    pub generation: String,
    pub content_key: String,
    pub page: u32,
}

impl AtlasSample {
    fn from_manifest(catalog: &SpriteAtlasCatalog, manifest: &SpriteAtlasManifest, page: u32) -> Self {
        Self { guid: manifest.atlas_guid, generation: catalog.generation(manifest.atlas_guid).unwrap_or_default().to_owned(),
            content_key: manifest.content_key.clone(), page }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SpriteSampling {
    Source { path: String },
    Atlas(AtlasSample),
    SourceFallback { path: String, atlas: AtlasSample, reason: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SamplingUse { Scene, Flipbook, Inline, SourceAlpha, CanvasSwap }

/// Refreshes the asset index and validated atlas catalog together, then resolves scene references.
/// Mask callers can retain an immutable Alpha snapshot alongside the draw descriptor.
pub struct SpriteAssets {
    project: PathBuf,
    index: SpriteAssetIndex,
    atlas: SpriteAtlasCatalog,
    resident: ResidentTextures,
    cache: Option<CookCache>,
    reported: HashSet<String>,
    warnings: Vec<String>,
    normals: NormalCache,
    watched_sources: HashMap<PathBuf, (Option<FileStamp>, Option<FileStamp>)>,
    catalog_stamp: Option<FileStamp>,
    refresh_generation: u64,
    inline: inline::InlineSpriteCache,
    atlas_draw_filter: Option<(SpriteKey, me_asset::SpriteFilterMode)>,
}

impl SpriteAssets {
    pub fn open(project: &Path) -> Result<Self, String> {
        let index = SpriteAssetIndex::scan(project).map_err(|err| err.to_string())?;
        let (atlas, warnings) = open_catalog(project, &index);
        let catalog_stamp = file_stamp(&SpriteAtlasCatalog::index_path(project));
        let mut assets = Self { project: project.to_owned(), index, atlas, resident: ResidentTextures::default(), cache: None, reported: HashSet::new(), warnings: Vec::new(),
            normals: NormalCache::default(), watched_sources: HashMap::new(), catalog_stamp, refresh_generation: 0, inline: Default::default(), atlas_draw_filter: None };
        for warning in warnings { assets.warn_once(warning); }
        Ok(assets)
    }

    pub fn refresh(&mut self) -> Result<(), String> {
        let index = SpriteAssetIndex::scan(&self.project).map_err(|err| err.to_string())?;
        let (atlas, warnings) = open_catalog(&self.project, &index);
        self.index = index;
        self.atlas = atlas;
        self.catalog_stamp = file_stamp(&SpriteAtlasCatalog::index_path(&self.project));
        self.refresh_generation = self.refresh_generation.wrapping_add(1);
        self.resident.source_sizes.clear();
        self.normals.refresh(&mut self.resident);
        // Keep the last known path of a GUID-only reference while its source or sidecar is missing.
        for (path, stamp) in &mut self.watched_sources { *stamp = sprite_source_stamp(path); }
        self.resident.pages.retain(|&(guid, page), cached| {
            self.atlas.is_current(guid) && self.atlas.manifest(guid).and_then(|manifest| self.atlas.page_path(manifest, page)) == cached.path
                && cached.path.as_deref().and_then(file_stamp) == cached.modified && cached.image.is_ok()
        });
        for warning in warnings { self.warn_once(warning); }
        Ok(())
    }

    pub fn refresh_generation(&self) -> u64 { self.refresh_generation }

    /// Override one atlas draw binding without changing its source-import sampling metadata.
    pub fn set_atlas_draw_filter(&mut self, reference: &SpriteReference, filter: me_asset::SpriteFilterMode) -> Result<(), String> {
        let key = self.validate_source(reference)?;
        if self.atlas.lookup(key).is_none() { return Err("draw-filter override needs a live atlas entry".into()); }
        self.atlas_draw_filter = Some((key, filter));
        Ok(())
    }

    pub fn take_warnings(&mut self) -> Vec<String> {
        let mut warnings = std::mem::take(&mut self.warnings);
        self.normals.drain_warnings(&mut warnings);
        warnings
    }

    // TileAssets emits the location-aware version of this Console warning.
    pub(crate) fn take_tile_fallback(&mut self, sampling: &SpriteSampling) {
        let SpriteSampling::SourceFallback { atlas, reason, .. } = sampling else { return };
        let page_warning = page_fallback_warning(atlas, reason);
        let stale_warning = format!("Sprite Atlas {}: {reason}; using source Sprites", atlas.guid);
        self.warnings.retain(|warning| warning != &page_warning && warning != &stale_warning);
    }

    pub fn atlas_pages_changed(&self) -> bool {
        self.resident.pages.values().any(|page| page.path.as_deref().and_then(file_stamp) != page.modified)
    }

    pub fn flipbook_sources_changed(&self) -> bool {
        self.watched_sources.iter().any(|(path, stamp)| sprite_source_stamp(path) != *stamp)
    }

    fn warn_once(&mut self, message: String) {
        if self.reported.insert(message.clone()) {
            tracing::warn!("{message}");
            self.warnings.push(message);
        }
    }

    pub fn source_path(&self, reference: &SpriteReference) -> Option<&Path> {
        self.index.resolve(reference.guid, &reference.path).ok().map(|source| source.path.as_path())
    }

    /// Poll publication files and check whether the current index can resolve the Alpha inputs.
    pub fn source_alpha_inputs_changed<'a>(&self, references: impl IntoIterator<Item = &'a SpriteReference>) -> bool {
        self.inline_sprite_sources_changed() || references.into_iter().any(|reference| {
            if reference.guid.is_some_and(|guid| guid.is_zero()) { return false; }
            if let Some(path) = self.source_path(reference) { return !self.watched_sources.contains_key(path); }
            // An unresolved GUID can reappear at a path that has never been watched.
            reference.guid.is_some() || self.watchable_hint(reference).is_some_and(|path| !self.watched_sources.contains_key(&path))
        })
    }

    fn watchable_hint(&self, reference: &SpriteReference) -> Option<PathBuf> {
        let path = Path::new(&reference.path);
        (!reference.path.is_empty() && path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)))
            .then(|| self.project.join(path))
    }

    pub(crate) fn index(&self) -> &SpriteAssetIndex { &self.index }

    /// Check the authored identity and source slice without uploading any textures.
    pub fn validate_source(&mut self, reference: &SpriteReference) -> Result<SpriteKey, String> {
        self.source_region(reference, SamplingUse::Scene).map(|(key, _, _)| key).map_err(|error| error.to_string())
    }

    fn source_region(&mut self, reference: &SpriteReference, usage: SamplingUse) -> Result<(SpriteKey, SpriteRegion, &SpriteAssetSource), SpriteSourceAlphaError> {
        if usage != SamplingUse::Scene && let Some(path) = self.watchable_hint(reference) {
            self.watched_sources.entry(path).or_insert_with_key(|path| sprite_source_stamp(path));
        }
        let source = if usage == SamplingUse::Flipbook { self.index.resolve_unambiguous(reference.guid, &reference.path) }
            else { self.index.resolve(reference.guid, &reference.path) }.map_err(|err| SpriteSourceAlphaError::MissingSource(err.to_string()))?;
        if usage == SamplingUse::SourceAlpha && source.meta.guid.is_zero() {
            return Err(SpriteSourceAlphaError::MissingSource(format!("Sprite {} has a zero GUID", source.relative)));
        }
        if usage != SamplingUse::Scene {
            self.watched_sources.entry(source.path.clone()).or_insert_with_key(|path| sprite_source_stamp(path));
        }
        let key = SpriteKey { guid: source.meta.guid, slice_id: reference.slice_id };
        let stamp = self.resident.dimension_stamp(&source.path);
        let size = if let Some(&(_, size)) = self.resident.source_sizes.get(&key.guid).filter(|&&(cached, _)| cached == stamp) { size } else {
            let size = source.dimensions().map_err(|err| SpriteSourceAlphaError::UnreadableAlpha(format!("Sprite {}: {err}", source.relative)))?;
            self.resident.source_sizes.insert(key.guid, (stamp, size));
            size
        };
        let region = if usage == SamplingUse::Scene { source.meta.sprite.region_for_geometry(size, key.slice_id) }
            else { source.meta.sprite.region(size, key.slice_id) }.map_err(|err| SpriteSourceAlphaError::InvalidSlice(format!("Sprite {}: {err}", source.relative)))?;
        Ok((key, region, source))
    }

    /// Validate the source identity and slice first. A usable atlas page can then replace its sample.
    pub fn resolve(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<LoadedSprite, String> {
        self.resolve_with_binding(renderer, reference).map(|(sprite, _)| sprite)
    }

    /// Return the atlas generation only when the resolved sample actually uses its GPU page.
    pub fn resolve_with_binding(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, Option<SpriteAtlasBinding>), String> {
        self.resolve_with_sampling(renderer, reference).map(|(sprite, sampling)| {
            let binding = match sampling {
                SpriteSampling::Atlas(atlas) => Some(SpriteAtlasBinding { guid: atlas.guid, generation: atlas.content_key, page: atlas.page }),
                _ => None,
            };
            (sprite, binding)
        })
    }

    /// Resolve a Sprite and report the actual source or atlas sampling path.
    pub fn resolve_with_sampling(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, SpriteSampling), String> {
        self.resolve_tile_sample(renderer, reference).map(|(sprite, sampling, _)| (sprite, sampling))
    }

    pub(crate) fn resolve_tile_sample(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, SpriteSampling, [u32; 2]), String> {
        self.resolve_sample(renderer, reference, SamplingUse::Scene).map_err(|error| error.reason)
    }

    /// Resolve an optional Canvas state Sprite through the current source and atlas publication.
    pub fn resolve_canvas_swap(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<LoadedSprite, CanvasSwapAssetIssue> {
        self.resolve_canvas_swap_with_binding(renderer, reference).map(|(sprite, _)| sprite)
    }

    pub fn resolve_canvas_swap_with_binding(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, Option<SpriteAtlasBinding>), CanvasSwapAssetIssue> {
        self.resolve_sample(renderer, reference, SamplingUse::CanvasSwap).map(|(sprite, sampling, _)| {
            let binding = match sampling {
                SpriteSampling::Atlas(atlas) => Some(SpriteAtlasBinding { guid: atlas.guid, generation: atlas.content_key, page: atlas.page }),
                _ => None,
            };
            (sprite, binding)
        }).map_err(|error| error.issue)
    }

    /// Resolve through the draw path and share the exact pixels uploaded for that binding.
    pub fn resolve_with_alpha(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<LoadedSpriteAlpha, String> {
        let (sprite, sampling) = self.resolve_with_sampling(renderer, reference)?;
        self.resident_alpha(sprite, sampling)
    }

    /// Resolve Canvas Image input from the source import, using a lossless atlas crop when available.
    pub fn resolve_with_source_alpha(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<LoadedSpriteSourceAlpha, SpriteSourceAlphaError> {
        if reference.guid.is_some_and(|guid| guid.is_zero()) {
            return Err(SpriteSourceAlphaError::MissingSource("Sprite reference has a zero GUID".into()));
        }
        let (key, source, _) = self.source_region(reference, SamplingUse::SourceAlpha)?;
        let (sprite, sampling) = self.resolve_color_sample(renderer, reference, key, source, SamplingUse::SourceAlpha).map_err(|error| SpriteSourceAlphaError::UnreadableAlpha(error.reason))?;
        let binding = self.resident_alpha(sprite, sampling).map_err(SpriteSourceAlphaError::UnreadableAlpha)?;
        Ok(LoadedSpriteSourceAlpha { source, binding })
    }

    fn resident_alpha(&self, sprite: LoadedSprite, sampling: SpriteSampling) -> Result<LoadedSpriteAlpha, String> {
        let image = match &sampling {
            SpriteSampling::Atlas(atlas) => self.resident.pages.get(&(atlas.guid, atlas.page)).and_then(|page| page.image.as_ref().ok()),
            _ => self.resident.sources.get(&sprite.key.guid).map(|source| &source.image),
        }.ok_or_else(|| format!("missing resident Alpha for Sprite {:?}", sprite.key))?;
        Ok(LoadedSpriteAlpha { sprite, sampling, alpha: Arc::clone(&image.alpha) })
    }

    /// Refresh the world's mask binding, including removing its last sample when resolution fails.
    pub fn resolve_mask(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<u64, String> {
        refresh_mask_binding(renderer, reference, |renderer| self.resolve_with_alpha(renderer, reference))
    }

    /// Resolve an authored frame using the same strict identity and refresh rules as particle drawing.
    pub fn resolve_flipbook_sample(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, SpriteSampling), String> {
        self.resolve_sample(renderer, reference, SamplingUse::Flipbook).map(|(sprite, sampling, _)| (sprite, sampling)).map_err(|error| error.reason)
    }

    fn resolve_sample(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference, usage: SamplingUse) -> Result<(LoadedSprite, SpriteSampling, [u32; 2]), SpriteResolveError> {
        let (key, region, source) = match self.source_region(reference, usage) {
            Ok(resolved) => resolved,
            Err(error) => {
                if usage == SamplingUse::Scene && let Some(guid) = reference.guid.or_else(|| self.index.resolve(None, &reference.path).ok().map(|source| source.meta.guid)) {
                    self.normals.record_albedo(SpriteKey { guid, slice_id: reference.slice_id }, false);
                }
                return Err(error.into());
            }
        };
        let paired = usage == SamplingUse::Scene && !source.meta.sprite.is_normal_unpaired();
        let relative = &source.relative;
        if !reference.path.is_empty() && *relative != reference.path.replace('\\', "/") {
            let message = format!("Sprite {key:?} moved from {} to {relative}", reference.path);
            self.warn_once(message);
        }
        let result = self.resolve_color_sample(renderer, reference, key, region, usage);
        if paired { self.normals.record_albedo(key, result.is_ok()); }
        result.map(|(sprite, sampling)| (sprite, sampling, [region.rect_px[2], region.rect_px[3]]))
    }

    fn resolve_color_sample(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference, key: SpriteKey, region: SpriteRegion, usage: SamplingUse) -> Result<(LoadedSprite, SpriteSampling), SpriteResolveError> {
        let fallback = if let Some((manifest, entry)) = self.atlas.lookup(key) {
            let rect = entry.content_rect_px;
            let atlas = AtlasSample::from_manifest(&self.atlas, manifest, entry.page_index);
            // Current atlas pages store unrotated RGBA8 copies. A differently sized entry cannot replace the source slice.
            let page = if matches!(usage, SamplingUse::SourceAlpha | SamplingUse::CanvasSwap) && (entry.source_size_px != region.rect_px[2..] || rect[2..] != region.rect_px[2..]) {
                Err("atlas region does not preserve the source slice dimensions".into())
            } else { load_page(&self.atlas, manifest, entry.page_index, &mut self.resident, renderer) };
            match page {
                Ok(page) => {
                    let mut texture = describe(page, region, rect);
                    if let Some((target, filter)) = self.atlas_draw_filter && key == target { texture.filter = sprite_filter(filter); }
                    tracing::debug!(source_guid = %key.guid, slice = key.slice_id, atlas = %atlas.guid, page = atlas.page, slot = page.texture, rect = ?rect, uv = ?texture.uv_rect(), "Sprite atlas binding");
                    return Ok((LoadedSprite { key, texture }, SpriteSampling::Atlas(atlas)));
                }
                Err(error) => {
                    self.warn_once(page_fallback_warning(&atlas, &error));
                    Some((atlas, error))
                }
            }
        } else {
            self.atlas.stale_entry(key).map(|(manifest, entry, error)| (AtlasSample::from_manifest(&self.atlas, manifest, entry.page_index), error.to_owned()))
        };

        if usage == SamplingUse::CanvasSwap && let Some((atlas, reason)) = &fallback {
            return Err(SpriteResolveError { issue: CanvasSwapAssetIssue::AtlasUnavailable, reason: format!("atlas {} page {}: {reason}", atlas.guid, atlas.page) });
        }
        let source = self.index.resolve(reference.guid, &reference.path).map_err(|error| SpriteResolveError {
            issue: CanvasSwapAssetIssue::MissingSprite, reason: error.to_string(),
        })?;
        let image = self.resident.load_source(&self.project, &mut self.cache, source, renderer, None).map_err(|error| {
            let reason = if usage == SamplingUse::SourceAlpha && let Some((atlas, reason)) = &fallback {
                format!("atlas {} page {}: {reason}; source: {error}", atlas.guid, atlas.page)
            } else { error };
            SpriteResolveError { issue: CanvasSwapAssetIssue::NotReady, reason }
        })?;
        let rect = region.rect_px;
        let [x, y, w, h] = rect;
        let [width, height] = image.size;
        if x.checked_add(w).is_none_or(|end| end > width) || y.checked_add(h).is_none_or(|end| end > height) {
            return Err(SpriteResolveError { issue: CanvasSwapAssetIssue::NotReady, reason: format!("Sprite {} changed dimensions while loading slice {}", source.relative, key.slice_id) });
        }
        let texture = describe(image, region, rect);
        tracing::debug!(source_guid = %key.guid, slice = key.slice_id, source = %source.relative, slot = image.texture, rect = ?rect, uv = ?texture.uv_rect(), "Sprite source binding");
        let path = source.relative.clone();
        let sampling = match fallback {
            Some((atlas, reason)) => SpriteSampling::SourceFallback { path, atlas, reason },
            None => SpriteSampling::Source { path },
        };
        Ok((LoadedSprite { key, texture }, sampling))
    }

    pub fn preview_publication(&self, atlas_guid: AssetGuid) -> Option<(&SpriteAtlasManifest, Option<&str>)> {
        Some((self.atlas.manifest(atlas_guid)?, self.atlas.stale_reason(atlas_guid)))
    }

    pub fn preview_page(&mut self, renderer: &mut SceneRenderer, atlas_guid: AssetGuid, page_index: u32) -> Result<AtlasPageTexture, String> {
        let manifest = self.atlas.manifest(atlas_guid).ok_or_else(|| format!("Sprite atlas {atlas_guid} has no current bake"))?;
        load_page(&self.atlas, manifest, page_index, &mut self.resident, renderer)
    }
}

fn refresh_mask_binding(renderer: &mut SceneRenderer, reference: &SpriteReference,
    resolve: impl FnOnce(&mut SceneRenderer) -> Result<LoadedSpriteAlpha, String>,
) -> Result<u64, String> {
    match resolve(renderer) {
        Ok(loaded) => renderer.bind_sprite_mask_sample(reference, Some(loaded)).ok_or_else(|| format!("invalid Sprite Mask sample {reference:?}")),
        Err(error) => {
            renderer.bind_sprite_mask_sample(reference, None);
            Err(error)
        }
    }
}

impl ResidentTextures {
    // Validation/upload can resolve thousands of slices on a few textures.
    // Use one source/sidecar observation per path only while staging a scene.
    fn texture_stamp(&mut self, path: &Path) -> TextureStamp {
        let Some(stamps) = self.staged_stamps.as_mut() else { return sprite_source_stamp(path); };
        if let Some(stamp) = stamps.get(path) { return *stamp; }
        let stamp = sprite_source_stamp(path);
        stamps.insert(path.to_owned(), stamp);
        stamp
    }

    fn dimension_stamp(&mut self, path: &Path) -> Option<FileStamp> {
        if self.staged_stamps.is_some() { self.texture_stamp(path).0 } else { file_stamp(path) }
    }

    fn load_source(&mut self, project: &Path, cache: &mut Option<CookCache>, source: &SpriteAssetSource, renderer: &mut SceneRenderer, linear_size: Option<[u32; 2]>) -> Result<AtlasPageTexture, String> {
        let guid = source.meta.guid;
        let stamp = self.texture_stamp(&source.path);
        let srgb = source.meta.sprite.srgb;
        if let Some(resident) = self.sources.get(&guid)
            && resident.path == source.path && resident.stamp == stamp && resident.srgb == srgb
            && linear_size.is_none_or(|size| !srgb && resident.image.gpu.size == size)
        {
            renderer.mark_scene_sprite_used(resident.image.gpu.texture);
            return Ok(resident.image.gpu);
        }
        let (key, cooked) = cook_source_with_key(project, cache, &source.path, &source.meta.sprite)?;
        if let Some(size) = linear_size
            && (cooked.format != CookedTextureFormat::Rgba8Unorm || [cooked.width, cooked.height] != size)
        {
            return Err(format!("Sprite {} changed format or dimensions while loading the normal map", source.relative));
        }
        // Region edits invalidate the sidecar stamp, but the cooked pixels can
        // still be identical. The current Sprite region is resolved per sample.
        if let Some(resident) = self.sources.get_mut(&guid)
            && resident.path == source.path && resident.key == key
        {
            resident.stamp = stamp;
            renderer.mark_scene_sprite_used(resident.image.gpu.texture);
            return Ok(resident.image.gpu);
        }
        let image = ResidentImage::upload(renderer, self.source_slots.get(&guid).copied(), &cooked)?;
        let gpu = image.gpu;
        self.source_slots.insert(guid, gpu.texture);
        self.sources.insert(guid, ResidentSource { path: source.path.clone(), key, stamp, srgb, image });
        Ok(gpu)
    }
}

fn sprite_source_stamp(path: &Path) -> TextureStamp {
    (file_stamp(path), file_stamp(&me_asset::AssetMeta::sidecar_path(path)))
}

fn page_fallback_warning(atlas: &AtlasSample, reason: &str) -> String {
    format!("Sprite atlas {} generation {} page {}: {reason}. Using source Sprite", atlas.guid, atlas.generation, atlas.page)
}

fn open_catalog(project: &Path, index: &SpriteAssetIndex) -> (SpriteAtlasCatalog, Vec<String>) {
    match SpriteAtlasCatalog::open(project, index) {
        Ok(atlas) => {
            let warnings = atlas.warnings().to_vec();
            (atlas, warnings)
        }
        Err(error) => (SpriteAtlasCatalog::default(), vec![format!("Sprite atlas catalog: {error}. Using source Sprites")]),
    }
}

fn load_page(atlas: &SpriteAtlasCatalog, manifest: &SpriteAtlasManifest, page_index: u32, resident: &mut ResidentTextures, renderer: &mut SceneRenderer) -> Result<AtlasPageTexture, String> {
    let page_key = (manifest.atlas_guid, page_index);
    if let Some(page) = resident.pages.get(&page_key) {
        return page.image.as_ref().map(|image| {
            renderer.mark_scene_sprite_used(image.gpu.texture);
            image.gpu
        }).map_err(Clone::clone);
    }
    let path = atlas.page_path(manifest, page_index);
    let modified = path.as_deref().and_then(file_stamp);
    let image = atlas.load_page(manifest, page_index).map_err(|err| err.to_string())
        .and_then(|cooked| ResidentImage::upload(renderer, resident.page_slots.get(&page_key).copied(), &cooked));
    let gpu = image.as_ref().map(|image| image.gpu).map_err(Clone::clone);
    if let Ok(gpu) = gpu { resident.page_slots.insert(page_key, gpu.texture); }
    resident.pages.insert(page_key, ResidentPage { path, modified, image });
    gpu
}

pub(crate) fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = std::fs::metadata(path).ok()?;
    Some(FileStamp(metadata.modified().ok()?, metadata.len()))
}

fn describe(image: AtlasPageTexture, region: SpriteRegion, rect_px: [u32; 4]) -> SpriteTexture {
    SpriteTexture { texture: image.texture, texture_size: image.size, rect_px, pixels_per_unit: region.pixels_per_unit, pivot: region.pivot, border: region.border, filter: sprite_filter(region.filter_mode) }
}

pub fn cook_source(project: &Path, cache: &mut Option<CookCache>, path: &Path, settings: &SpriteImportSettings) -> Result<CookedTexture, String> {
    cook_source_with_key(project, cache, path, settings).map(|(_, cooked)| cooked)
}

fn cook_source_with_key(project: &Path, cache: &mut Option<CookCache>, path: &Path, settings: &SpriteImportSettings) -> Result<(CookKey, CookedTexture), String> {
    if cache.is_none() {
        *cache = Some(CookCache::new(project.join("Library/Cache/sprites"), 1 << 30).map_err(|err| format!("open Sprite cache: {err}"))?);
    }
    let bytes = std::fs::read(path).map_err(|err| format!("read Sprite {}: {err}", path.display()))?;
    me_asset::cooker::cook_sprite_with_key_at(path, cache.as_ref().expect("Sprite cache initialized"), &bytes, settings).map_err(|err| format!("import Sprite {}: {err}", path.display()))
}

impl SceneRenderer {
    pub fn reset_sprite_assets(&mut self) {
        self.invalidate_frame_debug_resources();
        let generation = self.frame_2d.sprite_binding_generation;
        self.frame_2d = Default::default();
        self.frame_2d.sprite_binding_generation = generation;
    }

    pub fn upload_sprite_page(&mut self, previous: Option<u16>, cooked: &CookedTexture) -> Result<AtlasPageTexture, String> {
        let result = self.upload_sprite_page_inner(previous, cooked);
        if let Some(warmup) = &mut self.frame_2d.scene_sprite_warmup {
            match &result {
                Ok(page) => { warmup.used.insert(page.texture); }
                Err(error) => { warmup.upload_error.get_or_insert_with(|| error.clone()); }
            }
        }
        result
    }

    fn upload_sprite_page_inner(&mut self, previous: Option<u16>, cooked: &CookedTexture) -> Result<AtlasPageTexture, String> {
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        if cooked.width == 0 || cooked.height == 0 || cooked.width.max(cooked.height) > limit {
            return Err(format!("Sprite texture {}x{} exceeds device bounds 1..={limit}", cooked.width, cooked.height));
        }
        if !vfs::valid_page(cooked, self.gpu.device.features()) {
            return Err(format!("invalid or unsupported Sprite {:?} mip payload for {}x{}", cooked.format, cooked.width, cooked.height));
        }
        let reusable = self.reusable_sprite_slot(previous);
        let table = self.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&self.gpu, 128));
        let slot = reusable.filter(|&slot| table.replace_cooked(&self.gpu, slot, cooked))
            .unwrap_or_else(|| table.upload_cooked(&self.gpu, cooked));
        if slot == 0 { return Err("no GPU texture slot available".into()); }
        if previous.is_some() || reusable == Some(slot) { self.sprite_bindings_changed(); }
        self.record_sprite_slot(slot, previous);
        Ok(AtlasPageTexture { texture: slot, size: [cooked.width, cooked.height] })
    }

    pub fn bind_sprite_asset(&mut self, sprite: LoadedSprite) {
        if self.frame_2d.sprites.insert((sprite.key.guid, sprite.key.slice_id), sprite.texture) != Some(sprite.texture) {
            self.sprite_bindings_changed();
        }
    }

    pub(crate) fn reusable_sprite_slot(&mut self, previous: Option<u16>) -> Option<u16> {
        if Arc::strong_count(&self.frame_2d.sprite_debug_lease) > 1 { return None; }
        previous.or_else(|| self.frame_2d.retired_sprite_slots.pop())
    }

    pub(crate) fn record_sprite_slot(&mut self, slot: u16, previous: Option<u16>) {
        if let Some(previous) = previous.filter(|&previous| previous != slot) {
            self.frame_2d.retired_sprite_slots.push(previous);
        }
        self.frame_2d.sprite_binding_generation += 1;
        self.frame_2d.sprite_slot_generations.insert(slot, self.frame_2d.sprite_binding_generation);
    }

    pub(crate) fn sprite_bindings_changed(&mut self) { self.frame_2d.sprite_debug_revision = self.frame_2d.sprite_debug_revision.wrapping_add(1); }
}
