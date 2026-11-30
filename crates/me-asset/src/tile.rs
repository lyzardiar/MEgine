//! Static Tile authoring and identity resolution.

use crate::meta::ASSET_META_SCHEMA_VERSION;
use crate::sprite_index::{asset_files, normalize_asset_path, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAssetSource, SpriteKey, SpriteRegion};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
const EXTENSION: &str = ".tile.ron";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum TileCollision {
    #[default]
    None,
    SolidCell,
}

/// An in-memory variant rule. A GUID constrains one neighbor and None leaves the slot unconstrained.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TileSpriteRule {
    /// Slots in row order: SW, S, SE, W, E, NW, N, NE.
    pub neighbors: [Option<AssetGuid>; 8],
    pub sprite: SpriteKey,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileAsset {
    pub version: u32,
    pub sprite_guid: AssetGuid,
    #[serde(default)]
    pub sprite_slice_id: u32,
    #[serde(default)]
    pub sprite_path: String,
    #[serde(default = "white")]
    pub tint: [f32; 4],
    #[serde(default)]
    pub collision: TileCollision,
}

fn white() -> [f32; 4] { [1.0; 4] }

impl TileAsset {
    pub fn new(sprite: SpriteKey, sprite_path: impl Into<String>) -> Self {
        Self { version: VERSION, sprite_guid: sprite.guid, sprite_slice_id: sprite.slice_id, sprite_path: sprite_path.into(), tint: white(), collision: TileCollision::None }
    }

    pub fn sprite_key(&self) -> SpriteKey { SpriteKey { guid: self.sprite_guid, slice_id: self.sprite_slice_id } }

    /// Derive a key from the first matching rule in author order, falling back to the authored key.
    /// A missing neighbor never matches a required GUID. Static tiles supply an empty rule slice.
    pub fn variant_sprite_key(&self, neighbors: &[Option<AssetGuid>; 8], rules: &[TileSpriteRule]) -> SpriteKey {
        rules.iter()
            .find(|rule| rule.neighbors.iter().zip(neighbors).all(|(expected, actual)| expected.is_none() || expected == actual))
            .map_or_else(|| self.sprite_key(), |rule| rule.sprite)
    }

    pub fn is_asset_path(path: &Path) -> bool {
        path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(EXTENSION))
    }

    pub fn load(path: &Path) -> Result<Self, AssetError> {
        let text = std::fs::read_to_string(path)?;
        let tile: Self = ron::from_str(text.trim_start_matches('\u{feff}'))?;
        tile.validate()?;
        Ok(tile)
    }

    pub fn validate(&self) -> Result<(), AssetError> {
        if self.version != VERSION { return Err(invalid(format!("unsupported Tile version {} (expected {VERSION})", self.version))); }
        if self.sprite_guid.is_zero() { return Err(invalid("Sprite GUID must be nonzero")); }
        if !self.tint.into_iter().all(|value| (0.0..=1.0).contains(&value)) { return Err(invalid("tint must contain finite RGBA components in [0, 1]")); }
        path_hint(&self.sprite_path)?;
        Ok(())
    }

    /// Resolves the authored source and exact slice. Texture and atlas selection use the returned key.
    pub fn resolve_sprite<'a>(&self, sprites: &'a SpriteAssetIndex) -> Result<ResolvedTileSprite<'a>, AssetError> {
        self.validate()?;
        self.resolve_sprite_with_dimensions(sprites, SpriteAssetSource::dimensions)
    }

    fn resolve_sprite_with_dimensions<'a>(&self, sprites: &'a SpriteAssetIndex, dimensions: impl FnOnce(&SpriteAssetSource) -> Result<[u32; 2], AssetError>) -> Result<ResolvedTileSprite<'a>, AssetError> {
        let key = self.sprite_key();
        let dependency_error = |error: AssetError| invalid(format!("Sprite {} #{} (hint {:?}): {}", key.guid, key.slice_id, self.sprite_path, diagnostic(&error)));
        let source = sprites.resolve(Some(key.guid), &self.sprite_path).map_err(dependency_error)?;
        if !(1..=ASSET_META_SCHEMA_VERSION).contains(&source.meta.schema_version) {
            return Err(dependency_error(invalid(format!("{}: unsupported Sprite sidecar schema {}", source.relative, source.meta.schema_version))));
        }
        let size = dimensions(source).map_err(dependency_error)?;
        let region = source.meta.sprite.region(size, key.slice_id).map_err(dependency_error)?;
        Ok(ResolvedTileSprite { key, source, region, stale_path_hint: path_hint(&self.sprite_path)?.is_some_and(|hint| hint != source.relative) })
    }

    /// Creates an authored file and its sidecar in an existing project asset directory.
    /// Both destinations must be available. The asset is published after its sidecar.
    pub fn create(&self, project: &Path, relative: &str) -> Result<TileAssetSource, AssetError> {
        let relative = path_hint(relative)?.filter(|path| Self::is_asset_path(Path::new(path))).ok_or_else(|| invalid("expected an assets/.../<Name>.tile.ron path"))?;
        let mut directory = project.to_path_buf();
        let (folders, name) = relative.rsplit_once('/').expect("normalized Tile path has an assets parent");
        for folder in folders.split('/') {
            directory.push(folder);
            let metadata = std::fs::symlink_metadata(&directory)?;
            if !metadata.is_dir() || crate::file::is_link(&metadata) { return Err(invalid(format!("{} must be a regular asset directory", directory.display()))); }
        }
        let path = directory.join(name);
        let sidecar = AssetMeta::sidecar_path(&path);
        ensure_vacant(&path)?;
        ensure_vacant(&sidecar)?;
        let sprites = SpriteAssetIndex::scan(project)?;
        let sprite = self.resolve_sprite(&sprites)?;
        let mut asset = self.clone();
        asset.sprite_path = sprite.source.relative.clone();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Tile);
        // A new file at a moved Tile's former path needs a new identity.
        meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
        let asset_text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        let sidecar_text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        publish_pair(&path, asset_text.as_bytes(), &sidecar, sidecar_text.as_bytes())?;
        Ok(TileAssetSource { path, relative, meta, asset })
    }
}

#[derive(Clone, Debug)]
pub struct TileAssetSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
    pub asset: TileAsset,
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedTile<'a> {
    pub source: &'a TileAssetSource,
    pub stale_path_hint: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedTileSprite<'a> {
    pub key: SpriteKey,
    pub source: &'a SpriteAssetSource,
    pub region: SpriteRegion,
    pub stale_path_hint: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TileSpriteDependency {
    pub tile_guid: AssetGuid,
    pub tile_path: String,
    pub sprite: SpriteKey,
    pub sprite_path: String,
    pub stale_sprite_path_hint: bool,
}

struct TileEntry {
    guid: Option<AssetGuid>,
    source: Result<TileAssetSource, AssetError>,
}

/// Project Tile snapshots are independent of Sprite index and atlas refreshes.
pub struct TileAssetIndex {
    project: PathBuf,
    entries: BTreeMap<String, TileEntry>,
    by_guid: BTreeMap<AssetGuid, Vec<String>>,
}

impl TileAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let mut index = Self { project: project.to_path_buf(), entries: BTreeMap::new(), by_guid: BTreeMap::new() };
        let mut candidates = BTreeSet::new();
        for (relative, path) in asset_files(project)? {
            if TileAsset::is_asset_path(&path) {
                candidates.insert(relative);
            } else if let Some(asset) = relative.strip_suffix(".meta").filter(|name| TileAsset::is_asset_path(Path::new(name))) {
                candidates.insert(asset.to_owned());
            }
        }
        for relative in candidates {
            let entry = read_entry(project.join(&relative), &relative);
            if let Some(guid) = entry.guid.filter(|guid| !guid.is_zero()) { index.by_guid.entry(guid).or_default().push(relative.clone()); }
            index.entries.insert(relative, entry);
        }
        Ok(index)
    }

    pub fn refresh(&mut self) -> Result<(), AssetError> {
        *self = Self::scan(&self.project)?;
        Ok(())
    }

    /// Resolves the Tile identity and authoring data even when its Sprite is unavailable.
    pub fn resolve(&self, guid: AssetGuid, path: &str) -> Result<ResolvedTile<'_>, AssetError> {
        let hint = path_hint(path)?;
        if guid.is_zero() { return Err(invalid("Tile GUID must be nonzero")); }
        if let Some(paths) = self.by_guid.get(&guid).map(Vec::as_slice) {
            let [relative] = paths else { return Err(duplicate(guid, paths)); };
            let source = self.entry_source(relative, &self.entries[relative])?;
            return Ok(ResolvedTile { source, stale_path_hint: hint.is_some_and(|hint| hint != *relative) });
        }
        if let Some(relative) = hint.as_ref()
            && let Some(entry) = self.entries.get(relative)
        {
            if let Some(actual) = entry.guid.filter(|actual| !actual.is_zero() && *actual != guid) {
                return Err(invalid(format!("identity conflict: {relative} has GUID {actual}, reference requires {guid}")));
            }
            if let Err(error) = self.entry_source(relative, entry) { return Err(invalid(format!("Tile GUID {guid}: {}", diagnostic(&error)))); }
        }
        Err(invalid(format!("missing Tile file or sidecar for GUID {guid} (hint {path:?})")))
    }

    pub fn iter(&self) -> impl Iterator<Item = &TileAssetSource> {
        self.entries.values().filter_map(|entry| {
            let source = entry.source.as_ref().ok()?;
            (self.by_guid[&source.meta.guid].len() == 1).then_some(source)
        })
    }

    /// Project-wide cook preflight. Reports every invalid pair and Tile-to-Sprite edge in path order.
    pub fn validate_sprite_dependencies(&self, sprites: &SpriteAssetIndex) -> Result<Vec<TileSpriteDependency>, AssetError> {
        let mut dependencies = Vec::new();
        let mut errors = Vec::new();
        let mut sizes = BTreeMap::new();
        for (relative, entry) in &self.entries {
            let result = self.entry_source(relative, entry).and_then(|tile| {
                let sprite = tile.asset.resolve_sprite_with_dimensions(sprites, |source| {
                    sizes.entry(source.meta.guid).or_insert_with(|| source.dimensions().map_err(|err| err.to_string()))
                        .as_ref().copied().map_err(|err| invalid(format!("{}: {err}", source.relative)))
                }).map_err(|error| invalid(format!("Tile {relative} (GUID {}) -> {}", tile.meta.guid, diagnostic(&error))))?;
                Ok(TileSpriteDependency { tile_guid: tile.meta.guid, tile_path: relative.clone(), sprite: sprite.key, sprite_path: sprite.source.relative.clone(), stale_sprite_path_hint: sprite.stale_path_hint })
            });
            match result {
                Ok(dependency) => dependencies.push(dependency),
                Err(error) => errors.push(diagnostic(&error)),
            }
        }
        if errors.is_empty() { Ok(dependencies) } else { Err(invalid(errors.join("; "))) }
    }

    fn entry_source<'a>(&self, relative: &str, entry: &'a TileEntry) -> Result<&'a TileAssetSource, AssetError> {
        if let Some(guid) = entry.guid
            && let Some(paths) = self.by_guid.get(&guid).filter(|paths| paths.len() > 1)
        {
            return Err(duplicate(guid, paths));
        }
        entry.source.as_ref().map_err(|error| {
            let identity = entry.guid.map_or_else(String::new, |guid| format!(" (GUID {guid})"));
            invalid(format!("{relative}{identity}: {}", diagnostic(error)))
        })
    }
}

fn duplicate(guid: AssetGuid, paths: &[String]) -> AssetError {
    invalid(format!("duplicate Tile GUID {guid}: {}", paths.join(", ")))
}

fn read_entry(path: PathBuf, relative: &str) -> TileEntry {
    #[derive(Deserialize)]
    struct SidecarIdentity { guid: AssetGuid }

    let mut guid = None;
    let source = (|| {
        let sidecar = AssetMeta::sidecar_path(&path);
        if !regular_file(&sidecar) { return Err(invalid("missing or non-regular Tile sidecar")); }
        let text = std::fs::read_to_string(sidecar)?;
        let text = text.trim_start_matches('\u{feff}');
        let meta = match ron::from_str::<AssetMeta>(text) {
            Ok(meta) => meta,
            Err(error) => {
                guid = ron::from_str::<SidecarIdentity>(text).ok().map(|identity| identity.guid);
                return Err(invalid(format!("invalid Tile sidecar: {error}")));
            }
        };
        guid = Some(meta.guid);
        if meta.schema_version != ASSET_META_SCHEMA_VERSION { return Err(invalid(format!("unsupported Tile sidecar schema {}", meta.schema_version))); }
        if meta.guid.is_zero() { return Err(invalid("Tile sidecar requires a nonzero GUID")); }
        if meta.importer != ImporterKind::Tile { return Err(invalid(format!("sidecar uses {:?} importer, expected Tile", meta.importer))); }
        if !regular_file(&path) { return Err(invalid("missing or non-regular Tile file")); }
        let asset = TileAsset::load(&path)?;
        Ok(TileAssetSource { path, relative: relative.to_owned(), meta, asset })
    })();
    TileEntry { guid, source }
}

fn path_hint(path: &str) -> Result<Option<String>, AssetError> {
    if path.is_empty() { return Ok(None); }
    if path.chars().any(|ch| ch.is_control() || "<>:\"|?*".contains(ch))
        || path.split(['/', '\\']).any(|part| part.ends_with(['.', ' ']))
    {
        return Err(invalid(format!("invalid project asset path: {path:?}")));
    }
    let normalized = normalize_asset_path(path).map_err(|error| invalid(diagnostic(&error)))?;
    if normalized == "assets" || path.ends_with(['/', '\\']) { return Err(invalid(format!("expected a project asset file path: {path:?}"))); }
    Ok(Some(normalized))
}

fn ensure_vacant(path: &Path) -> Result<(), AssetError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(invalid(format!("destination already exists: {}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn publish_pair(asset: &Path, asset_bytes: &[u8], sidecar: &Path, sidecar_bytes: &[u8]) -> Result<(), AssetError> {
    let name = crate::file::unique_name();
    let staged_asset = asset.with_file_name(format!(".tile-{name}.tmp"));
    let staged_sidecar = asset.with_file_name(format!(".tile-{name}.meta.tmp"));
    let mut staged = Vec::new();
    let result = (|| {
        for (path, bytes) in [(&staged_asset, asset_bytes), (&staged_sidecar, sidecar_bytes)] {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            staged.push(path);
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        // Hard links publish complete files with atomic no-clobber behavior.
        std::fs::hard_link(&staged_sidecar, sidecar)?;
        if let Err(error) = std::fs::hard_link(&staged_asset, asset) {
            std::fs::remove_file(sidecar)?;
            return Err(error);
        }
        Ok(())
    })();
    for path in staged { let _ = std::fs::remove_file(path); }
    result.map_err(|error| invalid(format!("cannot create Tile pair at {}: {error}", asset.display())))
}

fn invalid(reason: impl Into<String>) -> AssetError { AssetError::InvalidTile(reason.into()) }

fn diagnostic(error: &AssetError) -> String {
    match error {
        AssetError::InvalidTile(reason) | AssetError::InvalidSprite(reason) => reason.clone(),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests;
