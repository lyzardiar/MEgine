//! Adapt the shared asset validation and published atlas lookup to Inspector states.

use crate::{canvas_preview::asset_meta, state::EditorState, theme_ext::pk};
use me_asset::{AssetError, AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteImportSettings, SpriteKey, SpriteNormalIssue, SpriteNormalMissingReason};
use me_base::AssetGuid;
use std::{collections::HashMap, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime}};

#[derive(Clone)]
pub(crate) enum Binding {
    Unpaired,
    Color { path: PathBuf, importer: bool },
    Size { path: PathBuf, albedo: [u32; 2], normal: [u32; 2] },
    Missing,
    Scatter { path: PathBuf },
    Atlas { path: PathBuf, page: u32, page_path: Option<PathBuf> },
    SourceFallback { path: PathBuf, atlas: PathBuf, page_path: Option<PathBuf> },
}

impl Binding {
    pub(crate) fn path(&self) -> Option<&Path> {
        match self {
            Self::Color { path, .. } | Self::Size { path, .. } | Self::Scatter { path }
            | Self::Atlas { path, .. } | Self::SourceFallback { path, .. } => Some(path),
            _ => None,
        }
    }

    fn atlas_page(&self) -> Option<&Path> {
        match self {
            Self::Atlas { page_path, .. } | Self::SourceFallback { page_path, .. } => page_path.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn usable(&self) -> bool { matches!(self, Self::Scatter { .. } | Self::Atlas { .. } | Self::SourceFallback { .. }) }

    pub(crate) fn label(&self) -> (String, [f32; 4]) {
        let file = self.path().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        match self {
            Self::Unpaired => ("Unpaired (Flat 0,0,+1)".into(), pk::MUTED),
            Self::Scatter { .. } => (format!("● {file} (Scatter Linear)"), pk::IC_CANVAS),
            Self::Atlas { page, .. } => (format!("● {file} (Atlas Linear Page #{page})"), pk::OK),
            Self::SourceFallback { .. } => (format!("⚠ {file} · Source Fallback"), pk::WARN),
            Self::Color { .. } => ("⚠ Flat Fallback · sRGB / Importer Mismatch".into(), pk::WARN),
            Self::Size { .. } => ("⚠ Flat Fallback · Size Mismatch".into(), pk::WARN),
            Self::Missing => ("⚠ Flat Fallback · Missing".into(), pk::ERR),
        }
    }
}

#[derive(Default)]
pub(crate) struct Catalog {
    project: PathBuf,
    revision: u64,
    index: Option<SpriteAssetIndex>,
    atlases: Option<SpriteAtlasCatalog>,
    atlas_stamp: Option<SystemTime>,
    bindings: HashMap<(PathBuf, u32), Checked>,
}

struct Checked {
    at: Instant,
    settings: SpriteImportSettings,
    binding: Binding,
    albedo_stamp: Stamp,
    normal_stamp: Option<Stamp>,
    page_stamp: Option<SystemTime>,
}

type Stamp = (Option<SystemTime>, Option<SystemTime>);

fn modified(path: &Path) -> Option<SystemTime> { std::fs::metadata(path).and_then(|m| m.modified()).ok() }

fn stamp(path: &Path) -> Stamp { (modified(path), modified(&AssetMeta::sidecar_path(path))) }

impl Catalog {
    fn refresh(&mut self, state: &EditorState, force: bool) {
        self.refresh_project(&state.project_root, state.asset_index_revision, force);
    }

    fn refresh_project(&mut self, project: &Path, revision: u64, force: bool) {
        let atlas_stamp = modified(&SpriteAtlasCatalog::index_path(project));
        if !force && self.index.is_some() && self.project == project && self.revision == revision && self.atlas_stamp == atlas_stamp { return; }
        self.project = project.to_owned();
        self.revision = revision;
        self.atlas_stamp = atlas_stamp;
        self.index = SpriteAssetIndex::scan(&self.project).ok();
        self.atlases = self.index.as_ref().and_then(|index| SpriteAtlasCatalog::open(&self.project, index).ok());
        self.bindings.clear();
    }

    fn classify(&self, relative: &str, settings: &SpriteImportSettings, slice: u32, atlas_file: impl FnOnce(AssetGuid) -> Option<PathBuf>) -> Binding {
        let Some(index) = &self.index else { return Binding::Missing };
        let Some(source) = index.resolve(None, relative).ok() else { return Binding::Missing };
        let key = SpriteKey { guid: source.meta.guid, slice_id: slice };
        let pair = match index.resolve_normal_pair_with_settings(key, settings) {
            Ok(Some(pair)) => pair,
            Ok(None) => return Binding::Unpaired,
            Err(SpriteNormalIssue::Missing { normal_path, reason: SpriteNormalMissingReason::Importer(_), .. }) =>
                return Binding::Color { path: self.project.join(normal_path), importer: true },
            Err(SpriteNormalIssue::ColorSpaceMismatch { normal_path, .. }) =>
                return Binding::Color { path: self.project.join(normal_path), importer: false },
            Err(SpriteNormalIssue::SizeMismatch { normal_path, albedo_size_px, normal_size_px, .. }) =>
                return Binding::Size { path: self.project.join(normal_path), albedo: albedo_size_px, normal: normal_size_px },
            Err(_) => return Binding::Missing,
        };
        let path = pair.source.path.clone();
        if let Some(catalog) = &self.atlases && let Some(key) = pair.atlas_key() {
            let entry = catalog.lookup(key).map(|(m, r)| (m, r, true)).or_else(|| catalog.stale_entry(key).map(|(m, r, _)| (m, r, false)));
            if let Some((manifest, region, current)) = entry {
                let page = region.page_index;
                let page_path = catalog.page_path(manifest, page);
                let matching_region = region.content_rect_px[2..] == pair.region.rect_px[2..]
                    && catalog.derived_normal_source_rect(key).is_none_or(|rect| rect == pair.region.rect_px);
                if current && matching_region && manifest.pages.get(page as usize).is_some_and(|page| !page.srgb) && catalog.load_page(manifest, page).is_ok() {
                    return Binding::Atlas { path, page, page_path };
                }
                if let Some(atlas) = atlas_file(manifest.atlas_guid) {
                    return Binding::SourceFallback { path, atlas, page_path };
                }
            }
        }
        Binding::Scatter { path }
    }
}

pub(crate) fn configured(settings: &SpriteImportSettings) -> bool { !settings.is_normal_unpaired() }

pub(crate) fn preview_binding(state: &EditorState, albedo: &Path, settings: &SpriteImportSettings) -> Binding {
    if let Some(ready) = state.native_sprite_preview.ready(state, albedo)
        && ready.live.meta.as_ref().is_some_and(|meta| meta.sprite == *settings) {
        return ready.binding.clone();
    }
    for_importer(state, albedo, settings)
}

pub(crate) fn for_importer(state: &EditorState, albedo: &Path, settings: &SpriteImportSettings) -> Binding {
    for_slice(state, albedo, settings, settings.slices.first().map_or(0, |slice| slice.id))
}

pub(crate) fn for_slice(state: &EditorState, albedo: &Path, settings: &SpriteImportSettings, slice: u32) -> Binding {
    if !configured(settings) { return Binding::Unpaired; }
    state.sprite_normal_status.borrow_mut().check(&state.project_root, state.asset_index_revision, albedo,
        &state.rel_path(albedo), settings, slice, |guid| state.asset_index.iter()
            .find(|entry| SpriteAtlas::is_asset_path(&entry.path) && asset_meta(&entry.path).is_some_and(|meta| meta.guid == guid))
            .map(|entry| entry.path.clone()))
}

impl Catalog {
    pub(crate) fn check(&mut self, project: &Path, revision: u64, albedo: &Path, relative: &str,
        settings: &SpriteImportSettings, slice: u32, atlas_file: impl FnOnce(AssetGuid) -> Option<PathBuf>) -> Binding {
        if !configured(settings) { return Binding::Unpaired; }
        self.refresh_project(project, revision, false);
        let key = (albedo.to_owned(), slice);
        let now = Instant::now();
        if let Some(checked) = self.bindings.get(&key) {
            if checked.settings == *settings && now - checked.at < Duration::from_millis(250) { return checked.binding.clone(); }
            let changed = checked.albedo_stamp != stamp(albedo) || checked.normal_stamp != checked.binding.path().map(stamp);
            if changed || matches!(checked.binding, Binding::Missing) { self.refresh_project(project, revision, true); }
            else if checked.settings == *settings && checked.page_stamp == checked.binding.atlas_page().and_then(modified) {
                let checked = self.bindings.get_mut(&key).unwrap();
                checked.at = now;
                return checked.binding.clone();
            }
        }
        let binding = self.classify(relative, settings, slice, atlas_file);
        if self.bindings.len() >= 64 { self.bindings.clear(); }
        self.bindings.insert(key, Checked { at: now, settings: settings.clone(), albedo_stamp: stamp(albedo), normal_stamp: binding.path().map(stamp), page_stamp: binding.atlas_page().and_then(modified), binding: binding.clone() });
        binding
    }
}

pub(super) fn resolve(state: &EditorState, albedo: &Path, settings: &SpriteImportSettings) -> Option<PathBuf> {
    for_importer(state, albedo, settings).path().map(Path::to_owned)
}

pub(super) fn safe_image(state: &EditorState, path: &Path) -> bool {
    path.canonicalize().ok().zip(state.assets_root.canonicalize().ok()).is_some_and(|(p, root)| p.is_file() && p.starts_with(root))
}

pub(crate) fn linear_atlas_page(state: &EditorState, guid: AssetGuid, page: u32) -> Option<PathBuf> {
    let mut cached = state.sprite_normal_status.borrow_mut();
    cached.refresh(state, false);
    let catalog = cached.atlases.as_ref()?;
    let manifest = catalog.manifest(guid)?;
    if manifest.pages.get(page as usize)?.srgb { return None; }
    catalog.page_path(manifest, page)
}

pub(crate) fn renderer_label(state: &EditorState, albedo: Option<&Path>, sprite: &me_render::SpriteRenderer) -> (String, [f32; 4]) {
    let slice_id = sprite.sprite_slice_id;
    let meta = albedo.and_then(asset_meta);
    let guid = meta.as_ref().map(|meta| meta.guid).or(sprite.sprite_guid);
    if let Some(status) = guid.and_then(|guid| state.sprite_normal_runtime.get(&SpriteKey { guid, slice_id })) {
        return runtime_label(status);
    }
    match (albedo, meta) {
        (Some(path), Some(meta)) => for_slice(state, path, &meta.sprite, slice_id).label(),
        _ if guid.is_some() || !sprite.sprite_path.is_empty() => Binding::Missing.label(),
        _ => Binding::Unpaired.label(),
    }
}

fn runtime_label(status: &me_render::sprite_normal_assets::SpriteNormalStatus) -> (String, [f32; 4]) {
    use me_render::sprite_normal_assets::{SpriteNormalDiagnosticCode as Code, SpriteNormalState as State};
    let file = Path::new(&status.normal_path).file_name().unwrap_or_default().to_string_lossy();
    match status.state {
        State::Unpaired => Binding::Unpaired.label(),
        State::ScatterLinear => (format!("● {file} (Scatter Linear)"), pk::IC_CANVAS),
        State::AtlasLinearPage => (format!("● {file} (Atlas Linear Page #{})", status.atlas.as_ref().map_or(0, |page| page.page)), pk::OK),
        State::SourceFallback => (format!("⚠ {file} · Source Fallback"), pk::WARN),
        State::FlatFallback => match status.diagnostic.as_ref() {
            Some(issue) if issue.code == Code::ColorSpaceMismatch ||
                matches!(&issue.asset_issue, Some(SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Importer(_), .. })) =>
                ("⚠ Flat Fallback · sRGB / Importer Mismatch".into(), pk::WARN),
            Some(issue) if issue.code == Code::SizeMismatch => ("⚠ Flat Fallback · Size Mismatch".into(), pk::WARN),
            _ => Binding::Missing.label(),
        },
    }
}

pub(crate) fn referenced(state: &EditorState, path: &Path, meta: Option<&AssetMeta>) -> bool {
    let Some(meta) = meta else { return false };
    if meta.guid.is_zero() { return false; }
    if state.native_sprite_preview.enabled { return state.selected_normal_referenced(path, meta.guid); }
    let mut catalog = state.sprite_normal_status.borrow_mut();
    catalog.refresh(state, false);
    let relative = state.rel_path(path);
    catalog.index.as_ref().is_some_and(|index| index.iter().any(|source| source.path != path &&
        source.meta.sprite.normal_map_guid.map_or(source.meta.sprite.normal_map_path == relative, |guid| guid == meta.guid)))
}

pub(super) fn fix_linear(state: &mut EditorState, path: &Path, expected: Option<AssetGuid>) -> Result<(), AssetError> {
    let mut meta = AssetMeta::read(path, &state.rel_path(path), ImporterKind::Sprite)?;
    if !safe_image(state, path) || meta.guid.is_zero() || expected.is_some_and(|guid| guid != meta.guid) {
        return Err(AssetError::InvalidSprite("The normal asset identity changed before the repair. Rebind the normal.".into()));
    }
    meta.importer = ImporterKind::Sprite;
    meta.sprite.srgb = false;
    meta.texture.srgb = false;
    meta.texture.normal_map = false;
    meta.write(path)?;
    state.refresh_assets();
    state.log("INFO", format!("Set Sprite · Linear: {}", state.rel_path(path)));
    Ok(())
}
