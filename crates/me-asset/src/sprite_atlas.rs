//! Sprite atlas authoring, dependency validation and atomic cache publication.

use crate::sprite_index::{asset_files, checked_folder, regular_file};
use crate::{AssetError, AssetMeta, CookedTexture, CookedTextureFormat, ImporterKind, SpriteAssetIndex, SpriteFilterMode, SpriteKey, SpriteMode, SpriteRegion};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod catalog_index;
mod normal_slices;
mod packing;
mod draft_validation;
use catalog_index::load_published;
pub use draft_validation::validate_atlas_draft;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod normal_tests;

const CACHE_PATH: &str = "Library/Cache/sprite-atlas";
const VERSION: u32 = 1;
const INDEX_MAGIC: &str = "ME-SPRITE-ATLAS-CATALOG";
const MANIFEST_MAGIC: &str = "ME-SPRITE-ATLAS";
const MAX_PAGES: usize = 64;
const LINEAR_PAGE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpriteAtlas {
    pub schema_version: u32,
    pub max_page_size: u32,
    pub padding_px: u32,
    pub entries: Vec<SpriteAtlasEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SpriteAtlasEntry {
    Folder { path: String },
    Sprite { guid: AssetGuid, path: String, #[serde(default)] slice_id: u32 },
}

impl SpriteAtlasEntry {
    /// Resolve one author entry using the same source and slice rules as atlas packing.
    pub fn resolve_keys(&self, project: &Path, index: &SpriteAssetIndex) -> Result<Vec<SpriteKey>, AssetError> {
        match self {
            Self::Sprite { guid, path, slice_id } => {
                if guid.is_zero() { return Err(invalid(format!("{path}: Sprite GUID must be nonzero"))); }
                let source = index.resolve(Some(*guid), path).map_err(|err| invalid(format!("Sprite member {path} / GUID {guid} slice #{slice_id}: {err}")))?;
                if *slice_id != 0 && !source.meta.sprite.slices.iter().any(|slice| slice.id == *slice_id) {
                    return Err(invalid(format!("{}: missing slice ID {slice_id}", source.relative)));
                }
                Ok(vec![SpriteKey { guid: *guid, slice_id: *slice_id }])
            }
            Self::Folder { path } => {
                let prefix = format!("{}/", checked_folder(project, path)?);
                let mut keys = Vec::new();
                for source in index.iter().filter(|source| source.relative.starts_with(&prefix)) {
                    let guid = source.meta.guid;
                    if guid.is_zero() { return Err(invalid(format!("{}: Sprite GUID must be nonzero", source.relative))); }
                    index.resolve(Some(guid), &source.relative)?;
                    let settings = &source.meta.sprite;
                    if settings.mode == SpriteMode::Multiple {
                        if settings.slices.is_empty() { return Err(invalid(format!("{}: Multiple requires at least one slice", source.relative))); }
                        keys.extend(settings.slices.iter().map(|slice| SpriteKey { guid, slice_id: slice.id }));
                    } else {
                        keys.push(SpriteKey { guid, slice_id: 0 });
                    }
                }
                Ok(keys)
            }
        }
    }
}

impl Default for SpriteAtlas {
    fn default() -> Self { Self { schema_version: VERSION, max_page_size: 2048, padding_px: 2, entries: Vec::new() } }
}

impl SpriteAtlas {
    pub fn load(path: &Path) -> Result<Self, AssetError> {
        let atlas: Self = read_ron(path)?;
        atlas.validate_parameters()?;
        Ok(atlas)
    }

    pub fn write(&self, path: &Path) -> Result<(), AssetError> {
        self.validate_parameters()?;
        write_ron(path, self)
    }

    pub fn is_asset_path(path: &Path) -> bool {
        path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(".spriteatlas.ron"))
    }

    /// Zero disables extrusion. Existing padded atlases use 2 through 8 pixels.
    pub fn is_valid_padding(padding: u32) -> bool { matches!(padding, 0 | 2..=8) }

    fn validate_parameters(&self) -> Result<(), AssetError> {
        if self.schema_version != VERSION { return Err(invalid(format!("Unsupported Atlas schema {}; expected {VERSION}", self.schema_version))); }
        if !matches!(self.max_page_size, 2048 | 4096) { return Err(invalid(format!("Max Page Size is {} px; choose 2048 or 4096 px", self.max_page_size))); }
        if !Self::is_valid_padding(self.padding_px) { return Err(invalid(format!("Padding is {} px; enter 0 or an integer in 2..=8 px", self.padding_px))); }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteAtlasManifest {
    pub magic: String,
    pub schema_version: u32,
    pub atlas_guid: AssetGuid,
    pub content_key: String,
    pub pages: Vec<SpriteAtlasPage>,
    pub entries: Vec<SpriteAtlasRegion>,
    #[serde(default, skip_serializing_if = "SpriteAtlasNormalSummary::is_empty")]
    pub normal_summary: SpriteAtlasNormalSummary,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub linear_page_version: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SpriteAtlasNormalSummary {
    pub paired_normal_textures: usize,
    pub derived_slices: usize,
}

impl SpriteAtlasNormalSummary {
    fn is_empty(&self) -> bool { *self == Self::default() }
}

fn is_zero(value: &u32) -> bool { *value == 0 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteAtlasPage {
    pub page_index: u32,
    pub width: u32,
    pub height: u32,
    pub srgb: bool,
    pub payload_hash: String,
    pub occupied_pixels: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteAtlasRegion {
    pub key: SpriteKey,
    pub page_index: u32,
    pub content_rect_px: [u32; 4],
    pub source_size_px: [u32; 2],
    pub pixels_per_unit: f32,
    pub pivot: [f32; 2],
    pub border: [f32; 4],
    pub filter_mode: SpriteFilterMode,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct PublishedAtlas {
    guid: AssetGuid,
    content_key: String,
    generation: String,
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
struct PublishedCatalog {
    magic: String,
    schema_version: u32,
    atlases: Vec<PublishedAtlas>,
}

impl Default for PublishedCatalog {
    fn default() -> Self { Self { magic: INDEX_MAGIC.into(), schema_version: VERSION, atlases: Vec::new() } }
}

#[derive(Default)]
pub struct SpriteAtlasCatalog {
    root: PathBuf,
    manifests: BTreeMap<AssetGuid, (PublishedAtlas, SpriteAtlasManifest)>,
    lookup: BTreeMap<SpriteKey, (AssetGuid, usize)>,
    derived_normal_rects: BTreeMap<SpriteKey, [u32; 4]>,
    current: BTreeSet<AssetGuid>,
    stale: BTreeMap<AssetGuid, String>,
    warnings: Vec<String>,
    source_hashes: std::collections::HashMap<PathBuf, ((u64, u128), blake3::Hash)>,
}

type SourceHashCache = std::collections::HashMap<PathBuf, ((u64, u128), blake3::Hash)>;

impl SpriteAtlasCatalog {
    pub fn index_path(project: &Path) -> PathBuf { project.join(CACHE_PATH).join("catalog.ron") }

    /// Check published metadata against current authoring inputs. Pages are loaded lazily by callers.
    pub fn open(project: &Path, index: &SpriteAssetIndex) -> Result<Self, AssetError> {
        Self::open_in(project, index, &project.join(CACHE_PATH))
    }

    /// Check a catalog stored in a separate target cache using the same project sources.
    pub fn open_in(project: &Path, index: &SpriteAssetIndex, cache: &Path) -> Result<Self, AssetError> {
        let mut catalog = Self { root: cache.to_owned(), ..Self::default() };
        let published = load_published(&cache.join("catalog.ron"))?;
        if published.atlases.is_empty() { return Ok(catalog); }
        let (authors, warnings) = read_authors(project)?;
        catalog.warnings = warnings;
        for record in published.atlases {
            let dir = generation_dir(&catalog.root, &record);
            let manifest = match read_manifest(&dir, record.guid, &record.content_key) {
                Ok(manifest) => manifest,
                Err(err) => {
                    catalog.warnings.push(format!("Sprite Atlas {}: {err}; using source Sprites", record.guid));
                    continue;
                }
            };
            let result = (|| {
                let (author, _) = authors.get(&record.guid).ok_or_else(|| invalid("atlas author asset or sidecar is missing"))?;
                let prepared = prepare(project, index, record.guid, author, &mut catalog.source_hashes)?;
                if manifest.pages.iter().any(|page| !page.srgb) && manifest.linear_page_version != LINEAR_PAGE_VERSION {
                    return Err(invalid("published linear page background is stale; repack the atlas"));
                }
                if record.content_key != prepared.content_key { return Err(invalid("published inputs are stale; repack the atlas")); }
                validate_manifest_inputs(&manifest, &prepared)?;
                if let Some(entry) = manifest.entries.iter().find(|entry| catalog.lookup.contains_key(&entry.key)) {
                    return Err(invalid(format!("published catalogs conflict on {:?}", entry.key)));
                }
                Ok(prepared.derived_normal_rects)
            })();
            match result {
                Ok(derived_normal_rects) => {
                    for (index, entry) in manifest.entries.iter().enumerate() { catalog.lookup.insert(entry.key, (record.guid, index)); }
                    catalog.derived_normal_rects.extend(derived_normal_rects);
                    catalog.current.insert(record.guid);
                }
                Err(err) => {
                    catalog.warnings.push(format!("Sprite Atlas {}: {err}; using source Sprites", record.guid));
                    catalog.stale.insert(record.guid, err.to_string());
                }
            }
            catalog.manifests.insert(record.guid, (record, manifest));
        }
        Ok(catalog)
    }

    pub fn warnings(&self) -> &[String] { &self.warnings }

    pub fn is_current(&self, atlas_guid: AssetGuid) -> bool { self.current.contains(&atlas_guid) }

    pub fn stale_reason(&self, atlas_guid: AssetGuid) -> Option<&str> { self.stale.get(&atlas_guid).map(String::as_str) }

    pub fn manifest(&self, atlas_guid: AssetGuid) -> Option<&SpriteAtlasManifest> {
        self.manifests.get(&atlas_guid).map(|(_, manifest)| manifest)
    }

    pub fn lookup(&self, key: SpriteKey) -> Option<(&SpriteAtlasManifest, &SpriteAtlasRegion)> {
        let (guid, index) = *self.lookup.get(&key)?;
        let manifest = self.manifest(guid)?;
        Some((manifest, &manifest.entries[index]))
    }

    /// Source crop used to bake a current, automatically derived normal slice.
    pub fn derived_normal_source_rect(&self, key: SpriteKey) -> Option<[u32; 4]> {
        self.derived_normal_rects.get(&key).copied()
    }

    /// The published generation directory, which can change even on a clean rebake of identical content.
    pub fn generation(&self, atlas_guid: AssetGuid) -> Option<&str> {
        self.manifests.get(&atlas_guid).map(|(record, _)| record.generation.as_str())
    }

    /// Identify a rejected published entry for an exact source key, for fallback diagnostics.
    pub fn stale_entry(&self, key: SpriteKey) -> Option<(&SpriteAtlasManifest, &SpriteAtlasRegion, &str)> {
        self.stale.iter().find_map(|(guid, error)| {
            let manifest = self.manifest(*guid)?;
            let index = manifest.entries.binary_search_by_key(&key, |entry| entry.key).ok()?;
            Some((manifest, &manifest.entries[index], error.as_str()))
        })
    }

    pub fn page_path(&self, manifest: &SpriteAtlasManifest, page_index: u32) -> Option<PathBuf> {
        let (record, current) = self.manifests.get(&manifest.atlas_guid)?;
        if current.content_key != manifest.content_key || page_index as usize >= current.pages.len() { return None; }
        Some(page_path(&generation_dir(&self.root, record), page_index))
    }

    pub fn load_page(&self, manifest: &SpriteAtlasManifest, page_index: u32) -> Result<CookedTexture, AssetError> {
        let path = self.page_path(manifest, page_index).ok_or_else(|| invalid(format!("unknown page {page_index} of atlas {}", manifest.atlas_guid)))?;
        let page = &self.manifests[&manifest.atlas_guid].1.pages[page_index as usize];
        read_page(&path, page)
    }
}

/// Bake or reuse immutable atlas generations, then replace one shared catalog index.
pub fn bake_sprite_atlases(project: &Path, clean: bool) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    bake(project, clean, || {})
}

/// Publish the usable atlases for a Cook that identified unavailable optional normal sources.
pub fn bake_sprite_atlases_for_cook(project: &Path, clean: bool, unavailable_normals: &BTreeSet<(Option<AssetGuid>, String)>) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    bake_sprite_atlases_for_cook_with_tile_fallbacks(project, clean, unavailable_normals, &BTreeSet::new())
}

/// Leave atlases with deleted optional Tile animation slices on source sampling until repaired.
pub fn bake_sprite_atlases_for_cook_with_tile_fallbacks(project: &Path, clean: bool, unavailable_normals: &BTreeSet<(Option<AssetGuid>, String)>, missing_tile_slices: &BTreeSet<SpriteKey>) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    bake_with_inputs(&project.join(CACHE_PATH), clean, false, || snapshot_for_cook(project, unavailable_normals, missing_tile_slices), || {})
}

fn bake(project: &Path, clean: bool, before_recheck: impl FnOnce()) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    bake_with_inputs(&project.join(CACHE_PATH), clean, false, || snapshot_for_cook(project, &BTreeSet::new(), &BTreeSet::new()), before_recheck)
}

/// Publish Web atlas pages with an uncompressed texture envelope under the supplied cache.
pub fn bake_sprite_atlases_for_web(project: &Path, cache: &Path, unavailable_normals: &BTreeSet<(Option<AssetGuid>, String)>, missing_tile_slices: &BTreeSet<SpriteKey>) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    bake_with_inputs(cache, false, true, || snapshot_for_cook(project, unavailable_normals, missing_tile_slices), || {})
}

fn bake_with_inputs(root: &Path, clean: bool, raw: bool, snapshot: impl Fn() -> Result<Vec<PreparedAtlas>, AssetError>, before_recheck: impl FnOnce()) -> Result<Vec<SpriteAtlasManifest>, AssetError> {
    let index_path = root.join("catalog.ron");
    std::fs::create_dir_all(root).map_err(|err| invalid(format!("Open atlas cache {}: {err}", root.display())))?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(root.join("publish.lock"))
        .map_err(|err| invalid(format!("Open atlas publication lock: {err}")))?;
    lock.try_lock().map_err(|err| invalid(format!("Atlas publication is busy or unavailable: {err}. Retry Pack.")))?;
    let prepared = snapshot().map_err(|err| invalid(format!("Validate pack inputs: {err}")))?;
    if prepared.is_empty() && !index_path.exists() { return Ok(Vec::new()); }
    let previous = load_published(&index_path).unwrap_or_default();
    let mut next = PublishedCatalog::default();
    let mut manifests = Vec::new();
    let mut pending = Vec::new();
    for atlas in &prepared {
        let existing = previous.atlases.iter().find(|record| record.guid == atlas.guid && record.content_key == atlas.content_key)
            .and_then(|record| complete_manifest(&generation_dir(root, record), atlas).ok().map(|manifest| (record, manifest)));
        if !clean && let Some((record, manifest)) = &existing {
            next.atlases.push((*record).clone());
            manifests.push(manifest.clone());
            continue;
        }
        let id = crate::file::unique_name();
        let stage = TempGeneration(root.join("generations").join(format!(".stage-{id}")));
        std::fs::create_dir_all(&stage.0).map_err(|err| invalid(format!("Stage atlas {}: {err}", atlas.guid)))?;
        let manifest = packing::pack(atlas, &stage.0, raw).map_err(|err| invalid(format!("Pack atlas {}: {err}", atlas.guid)))?;
        write_ron(&stage.0.join("manifest.ron"), &manifest).map_err(|err| invalid(format!("Write atlas {} manifest: {err}", atlas.guid)))?;
        let manifest = complete_manifest(&stage.0, atlas).map_err(|err| invalid(format!("Verify staged atlas {}: {err}", atlas.guid)))?;
        if let Some((record, old)) = existing && old == manifest {
            next.atlases.push(record.clone());
        } else {
            let generation = format!("{}-{}-{id}", atlas.guid, atlas.content_key);
            let record = PublishedAtlas { guid: atlas.guid, content_key: atlas.content_key.clone(), generation };
            pending.push((stage, generation_dir(root, &record)));
            next.atlases.push(record);
        }
        manifests.push(manifest);
    }
    before_recheck();
    let current = snapshot().map_err(|err| invalid(format!("Out of date: recheck pack inputs: {err}. Previous catalog retained; retry Repack.")))?;
    if !current.iter().map(|atlas| (atlas.guid, &atlas.content_key)).eq(prepared.iter().map(|atlas| (atlas.guid, &atlas.content_key))) {
        return Err(invalid("Out of date: inputs changed during packing. Previous catalog retained; retry Repack."));
    }
    let mut unpublished = Vec::new();
    for (stage, target) in pending {
        std::fs::rename(&stage.0, &target).map_err(|err| invalid(format!("Finalize atlas generation {}: {err}", target.display())))?;
        unpublished.push(TempGeneration(target));
    }
    if next != previous || !index_path.is_file() {
        write_ron(&index_path, &next).map_err(|err| invalid(format!("Publish atlas index {}: {err}", index_path.display())))?;
    }
    for generation in &mut unpublished { generation.0.clear(); }
    Ok(manifests)
}

struct TempGeneration(PathBuf);

impl Drop for TempGeneration {
    fn drop(&mut self) { if !self.0.as_os_str().is_empty() { let _ = std::fs::remove_dir_all(&self.0); } }
}

#[derive(Debug)]
struct PreparedAtlas {
    guid: AssetGuid,
    max_page_size: u32,
    padding_px: u32,
    content_key: String,
    sources: BTreeMap<AssetGuid, SourceContent>,
    entries: BTreeMap<SpriteKey, SpriteRegion>,
    derived_normal_rects: BTreeMap<SpriteKey, [u32; 4]>,
    normal_summary: SpriteAtlasNormalSummary,
    linear_page_version: u32,
}

#[derive(Debug)]
struct SourceContent {
    path: PathBuf,
    bytes: Vec<u8>,
    hash: blake3::Hash,
    size: [u32; 2],
    srgb: bool,
}

type AtlasAuthors = BTreeMap<AssetGuid, (SpriteAtlas, String)>;

fn read_authors(project: &Path) -> Result<(AtlasAuthors, Vec<String>), AssetError> {
    let mut authors = BTreeMap::new();
    let mut duplicate = BTreeSet::new();
    let mut errors = Vec::new();
    for (relative, path) in asset_files(project)? {
        if !SpriteAtlas::is_asset_path(&path) { continue; }
        let loaded = (|| {
            if !regular_file(&AssetMeta::sidecar_path(&path)) { return Err(invalid("missing atlas sidecar")); }
            let meta = AssetMeta::read(&path, &relative, ImporterKind::SpriteAtlas)?;
            if meta.importer != ImporterKind::SpriteAtlas || meta.guid.is_zero() { return Err(invalid("sidecar requires a nonzero GUID and SpriteAtlas importer")); }
            Ok((meta.guid, SpriteAtlas::load(&path)?))
        })();
        match loaded {
            Ok((guid, atlas)) => {
                if let Some((_, previous)) = authors.insert(guid, (atlas, relative.clone())) {
                    duplicate.insert(guid);
                    errors.push(format!("duplicate Atlas GUID {guid}: {previous} and {relative}"));
                }
            }
            Err(error) => errors.push(format!("{relative}: {error}")),
        }
    }
    for guid in duplicate { authors.remove(&guid); }
    Ok((authors, errors))
}

fn snapshot_for_cook(project: &Path, unavailable_normals: &BTreeSet<(Option<AssetGuid>, String)>, missing_tile_slices: &BTreeSet<SpriteKey>) -> Result<Vec<PreparedAtlas>, AssetError> {
    let (authors, errors) = read_authors(project)?;
    if !errors.is_empty() { return Err(invalid(errors.join("; "))); }
    if authors.is_empty() { return Ok(Vec::new()); }
    let index = SpriteAssetIndex::scan(project)?;
    let unavailable_guids: BTreeSet<_> = unavailable_normals.iter().filter_map(|(guid, _)| *guid).collect();
    let mut ownership = BTreeMap::new();
    let mut prepared = Vec::with_capacity(authors.len());
    let mut hash_cache = SourceHashCache::new();
    for (guid, (mut atlas, path)) in authors {
        if !unavailable_normals.is_empty() && atlas.entries.iter().any(|entry| match entry {
            SpriteAtlasEntry::Sprite { guid, path, .. } => unavailable_guids.contains(guid)
                || (index.resolve(Some(*guid), path).is_err() && index.path_hint(path).ok().flatten().is_some_and(|path| unavailable_normals.contains(&(None, path)))),
            SpriteAtlasEntry::Folder { path } => entry.resolve_keys(project, &index).is_ok_and(|keys| {
                if keys.is_empty() && let Ok(folder) = checked_folder(project, path) {
                    let prefix = format!("{folder}/");
                    return unavailable_normals.iter().any(|(_, path)| path.starts_with(&prefix));
                }
                keys.iter().any(|key| unavailable_guids.contains(&key.guid))
            }),
        }) { continue; }
        let authored_entry_count = atlas.entries.len();
        atlas.entries.retain(|entry| {
            let SpriteAtlasEntry::Sprite { guid, path, slice_id } = entry else { return true; };
            !missing_tile_slices.contains(&SpriteKey { guid: *guid, slice_id: *slice_id }) ||
                !index.resolve(Some(*guid), path).is_ok_and(|source| !source.meta.sprite.slices.iter().any(|slice| slice.id == *slice_id))
        });
        let use_source = atlas.entries.len() != authored_entry_count;
        if use_source && atlas.entries.is_empty() { continue; }
        let atlas = prepare(project, &index, guid, &atlas, &mut hash_cache).map_err(|error| invalid(format!("{path} ({guid}): {error}")))?;
        if use_source { continue; }
        for &key in atlas.entries.keys() {
            if let Some(previous) = ownership.insert(key, guid) {
                return Err(invalid(format!("Sprite GUID {} slice {} belongs to atlases {previous} and {guid}", key.guid, key.slice_id)));
            }
        }
        prepared.push(atlas);
    }
    Ok(prepared)
}

fn prepare(
    project: &Path,
    index: &SpriteAssetIndex,
    guid: AssetGuid,
    atlas: &SpriteAtlas,
    hash_cache: &mut SourceHashCache,
) -> Result<PreparedAtlas, AssetError> {
    let mut keys = BTreeSet::new();
    for entry in &atlas.entries { keys.extend(entry.resolve_keys(project, index)?); }
    if keys.is_empty() { return Err(invalid("atlas has no Sprite entries")); }

    let mut sources = BTreeMap::new();
    for &key in &keys {
        if let std::collections::btree_map::Entry::Vacant(entry) = sources.entry(key.guid) {
            let source = index.resolve(Some(key.guid), "")?;
            let bytes = std::fs::read(&source.path).map_err(|err| invalid(format!("Read source {}: {err}", source.relative)))?;
            let stamp = std::fs::metadata(&source.path).ok().map(|m| {
                let modified_ns = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
                (m.len(), modified_ns)
            });
            let hash = if let Some(stamp) = stamp
                && let Some(&(cached_stamp, cached_hash)) = hash_cache.get(&source.path)
                && cached_stamp == stamp
            {
                cached_hash
            } else {
                let computed = blake3::hash(&bytes);
                if let Some(stamp) = stamp {
                    hash_cache.insert(source.path.clone(), (stamp, computed));
                }
                computed
            };
            let (w, h) = crate::source_image_dimensions(&source.path, &bytes)
                .map_err(|err| invalid(format!("Read source dimensions {}: {err}", source.relative)))?;
            source.meta.sprite.validate_slices([w, h]).map_err(|error| invalid(format!("{}: {error}", source.relative)))?;
            entry.insert(SourceContent { path: source.path.clone(), hash, bytes, size: [w, h], srgb: source.meta.sprite.srgb });
        }
    }
    let derived = normal_slices::derive(index, &sources)?;
    keys.extend(derived.entries.keys().copied());

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"ME-SpriteAtlas-1/etagere-0.3.0");
    hasher.update(guid.as_bytes());
    hasher.update(&atlas.max_page_size.to_le_bytes());
    hasher.update(&atlas.padding_px.to_le_bytes());
    let mut entries = BTreeMap::new();
    for key in keys {
        let source = index.resolve(Some(key.guid), "")?;
        let source_content = &sources[&key.guid];
        let region = if let Some(&region) = derived.entries.get(&key) {
            region
        } else {
            source.meta.sprite.region(source_content.size, key.slice_id).map_err(|error| invalid(format!("{}: {error}", source.relative)))?
        };
        let [_, _, w, h] = region.rect_px;
        let padding = atlas.padding_px * 2;
        if w.checked_add(padding).is_none_or(|w| w > atlas.max_page_size) || h.checked_add(padding).is_none_or(|h| h > atlas.max_page_size) {
            return Err(invalid(format!("Sprite {} / GUID {} slice #{} ({w}×{h} px, padding {} px) exceeds maximum {}×{} px", source.relative, key.guid, key.slice_id, atlas.padding_px, atlas.max_page_size, atlas.max_page_size)));
        }
        hasher.update(key.guid.as_bytes());
        hasher.update(&key.slice_id.to_le_bytes());
        hasher.update(source_content.hash.as_bytes());
        hasher.update(&[source_content.srgb as u8, region.filter_mode as u8]);
        for value in region.rect_px { hasher.update(&value.to_le_bytes()); }
        for value in [region.pixels_per_unit].into_iter().chain(region.pivot).chain(region.border) { hasher.update(&value.to_bits().to_le_bytes()); }
        entries.insert(key, region);
    }
    for &guid in sources.keys() { normal_slices::hash_binding(&mut hasher, index, guid)?; }
    let linear_page_version = if sources.values().any(|source| !source.srgb) { LINEAR_PAGE_VERSION } else { 0 };
    if linear_page_version != 0 {
        hasher.update(b"ME-SpriteAtlas-LinearPage");
        hasher.update(&linear_page_version.to_le_bytes());
        hasher.update(&(derived.summary.paired_normal_textures as u64).to_le_bytes());
        hasher.update(&(derived.summary.derived_slices as u64).to_le_bytes());
    }
    Ok(PreparedAtlas { guid, max_page_size: atlas.max_page_size, padding_px: atlas.padding_px, content_key: hasher.finalize().to_hex().to_string(),
        sources, entries, derived_normal_rects: derived.entries.into_iter().map(|(key, region)| (key, region.rect_px)).collect(),
        normal_summary: derived.summary, linear_page_version })
}

fn read_manifest(dir: &Path, guid: AssetGuid, content_key: &str) -> Result<SpriteAtlasManifest, AssetError> {
    let path = dir.join("manifest.ron");
    let metadata = std::fs::symlink_metadata(dir)?;
    if !metadata.is_dir() || crate::file::is_link(&metadata) { return Err(invalid("generation is not an immutable cache directory")); }
    if !regular_file(&path) { return Err(invalid(format!("manifest missing in {}", dir.display()))); }
    let manifest: SpriteAtlasManifest = read_ron(&path)?;
    if manifest.magic != MANIFEST_MAGIC || manifest.schema_version != VERSION || manifest.atlas_guid != guid || manifest.content_key != content_key
        || manifest.entries.is_empty() || !manifest.entries.windows(2).all(|pair| pair[0].key < pair[1].key)
        || manifest.pages.is_empty() || manifest.pages.len() > MAX_PAGES
    {
        return Err(invalid("invalid published manifest header"));
    }
    for (index, page) in manifest.pages.iter().enumerate() {
        if page.page_index as usize != index || !(1..=4096).contains(&page.width) || !(1..=4096).contains(&page.height)
            || page.occupied_pixels > u64::from(page.width) * u64::from(page.height) || !is_hash(&page.payload_hash)
        {
            return Err(invalid(format!("invalid page record {index}")));
        }
    }
    for entry in &manifest.entries {
        let [x, y, w, h] = entry.content_rect_px;
        let page = manifest.pages.get(entry.page_index as usize).ok_or_else(|| invalid(format!("invalid page index {}", entry.page_index)))?;
        if entry.source_size_px != [w, h] || w == 0 || h == 0 || x.checked_add(w).is_none_or(|end| end > page.width)
            || y.checked_add(h).is_none_or(|end| end > page.height) || !entry.pixels_per_unit.is_finite() || entry.pixels_per_unit < 1.0
            || !entry.pivot.iter().all(|&p| (0.0..=1.0).contains(&p)) || !entry.border.iter().all(|&b| b.is_finite() && b >= 0.0)
            || entry.border[0] + entry.border[2] > w as f32 || entry.border[1] + entry.border[3] > h as f32
        {
            return Err(invalid(format!("invalid published region for Sprite GUID {} slice {}", entry.key.guid, entry.key.slice_id)));
        }
    }
    Ok(manifest)
}

fn validate_manifest_inputs(manifest: &SpriteAtlasManifest, atlas: &PreparedAtlas) -> Result<(), AssetError> {
    if manifest.entries.len() != atlas.entries.len() || manifest.pages.iter().any(|page| page.width > atlas.max_page_size || page.height > atlas.max_page_size) {
        return Err(invalid("published entry count or page dimensions differ from current atlas inputs"));
    }
    if manifest.normal_summary != atlas.normal_summary || manifest.linear_page_version != atlas.linear_page_version {
        return Err(invalid("published normal summary or linear page version differs from current atlas inputs"));
    }
    let padding = atlas.padding_px;
    for (entry, (&key, region)) in manifest.entries.iter().zip(&atlas.entries) {
        let [x, y, w, h] = entry.content_rect_px;
        let page = &manifest.pages[entry.page_index as usize];
        if entry.key != key || region.rect_px[2..] != [w, h]
            || entry.pixels_per_unit != region.pixels_per_unit || entry.pivot != region.pivot || entry.border != region.border
            || entry.filter_mode != region.filter_mode || page.srgb != atlas.sources[&key.guid].srgb
            || x < padding || y < padding || x.checked_add(w).and_then(|x| x.checked_add(padding)).is_none_or(|x| x > page.width)
            || y.checked_add(h).and_then(|y| y.checked_add(padding)).is_none_or(|y| y > page.height)
        {
            return Err(invalid(format!("invalid region for Sprite GUID {} slice {}", key.guid, key.slice_id)));
        }
    }
    Ok(())
}

fn complete_manifest(dir: &Path, atlas: &PreparedAtlas) -> Result<SpriteAtlasManifest, AssetError> {
    let manifest = read_manifest(dir, atlas.guid, &atlas.content_key)?;
    validate_manifest_inputs(&manifest, atlas)?;
    for page in &manifest.pages { read_page(&page_path(dir, page.page_index), page)?; }
    Ok(manifest)
}

fn read_page(path: &Path, page: &SpriteAtlasPage) -> Result<CookedTexture, AssetError> {
    if !regular_file(path) { return Err(invalid(format!("page {} missing: {}", page.page_index, path.display()))); }
    let texture = crate::load_cooked_texture(path)?;
    let byte_len = page.width * page.height * 4;
    let format = if page.srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
    if texture.width != page.width || texture.height != page.height || texture.format != format || texture.data.len() != byte_len as usize
        || !matches!(texture.mips.as_slice(), [mip] if mip.width == page.width && mip.height == page.height && mip.offset == 0 && mip.byte_len == byte_len)
        || blake3::hash(&texture.data).to_hex().as_str() != page.payload_hash
    {
        return Err(invalid(format!("page {} payload or metadata mismatch: {}", page.page_index, path.display())));
    }
    Ok(texture)
}

#[cfg(not(feature = "ron-format"))]
fn read_ron<T: serde::de::DeserializeOwned>(_path: &Path) -> Result<T, AssetError> {
    Err(AssetError::InvalidMeta("RON format support is disabled".into()))
}

#[cfg(not(feature = "ron-format"))]
fn write_ron<T: Serialize>(_path: &Path, _value: &T) -> Result<(), AssetError> {
    Err(AssetError::InvalidMeta("RON format support is disabled".into()))
}

#[cfg(feature = "ron-format")]
fn read_ron<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, AssetError> {
    let text = std::fs::read_to_string(path)?;
    Ok(ron::from_str(text.trim_start_matches('\u{feff}'))?)
}

#[cfg(feature = "ron-format")]
fn write_ron<T: Serialize>(path: &Path, value: &T) -> Result<(), AssetError> {
    crate::file::atomic_write(path, ron::to_string(value)?.as_bytes())
}

fn is_hash(hash: &str) -> bool { hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) }

fn invalid(reason: impl Into<String>) -> AssetError { AssetError::InvalidSpriteAtlas(reason.into()) }

fn generation_dir(root: &Path, record: &PublishedAtlas) -> PathBuf { root.join("generations").join(&record.generation) }

fn page_path(dir: &Path, page_index: u32) -> PathBuf { dir.join(format!("page-{page_index:02}.mcook")) }
