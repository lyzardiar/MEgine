//! Tile authoring and identity resolution.

use crate::meta::ASSET_META_SCHEMA_VERSION;
use crate::sprite_index::{asset_files, normalize_asset_path, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind, RuleTileAsset, RuleTileAssetSource, RuleTileNeighbor, RuleTileSpriteDependency, SpriteAssetIndex, SpriteAssetSource, SpriteKey, SpriteRegion};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

mod animation;
mod dependencies;
pub use dependencies::{TileAnimationFrameWarning, TileSpriteDependencies, TileSpriteDependency, TileSpriteRef};
pub use animation::{TileAnimation, TileAnimationClock, TileAnimationFrame, TileAnimationLoopMode, TileAnimationSample, TileAnimationSampler, TilePhaseMode, cell_hash_phase};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<TileAnimation>,
}

fn white() -> [f32; 4] { [1.0; 4] }

impl TileAsset {
    pub fn new(sprite: SpriteKey, sprite_path: impl Into<String>) -> Self {
        Self { version: VERSION, sprite_guid: sprite.guid, sprite_slice_id: sprite.slice_id, sprite_path: sprite_path.into(), tint: white(), collision: TileCollision::None, animation: None }
    }

    pub fn sprite_key(&self) -> SpriteKey { SpriteKey { guid: self.sprite_guid, slice_id: self.sprite_slice_id } }

    /// Resolve the authored base reference or an existing frame reference.
    pub fn sprite_reference(&self, frame_index: Option<usize>) -> Option<TileSpriteRef<'_>> {
        let Some(index) = frame_index else {
            return Some(TileSpriteRef { frame_index: None, sprite: self.sprite_key(), sprite_path: &self.sprite_path });
        };
        let frame = self.animation.as_ref()?.frames.get(index)?;
        Some(TileSpriteRef { frame_index, sprite: frame.sprite_key(self), sprite_path: frame.sprite_path(self) })
    }

    fn sprite_references(&self) -> impl Iterator<Item = TileSpriteRef<'_>> {
        let frame_count = self.animation.as_ref().map_or(0, |animation| animation.frames.len());
        std::iter::once(None).chain((0..frame_count).map(Some)).filter_map(|index| self.sprite_reference(index))
    }

    /// Base first, then frames in author order, deduplicated by (GUID, slice ID).
    pub fn sprite_dependencies(&self) -> impl Iterator<Item = TileSpriteRef<'_>> {
        let mut seen = BTreeSet::new();
        self.sprite_references().filter(move |reference| seen.insert(reference.sprite))
    }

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
        Self::parse(&std::fs::read_to_string(path)?)
    }

    fn parse(text: &str) -> Result<Self, AssetError> {
        let tile: Self = ron::from_str(text.trim_start_matches('\u{feff}'))?;
        tile.validate()?;
        Ok(tile)
    }

    pub fn validate(&self) -> Result<(), AssetError> {
        if self.version != VERSION { return Err(invalid(format!("unsupported Tile version {} (expected {VERSION})", self.version))); }
        if self.sprite_guid.is_zero() { return Err(invalid("Sprite GUID must be nonzero")); }
        if !self.tint.into_iter().all(|value| (0.0..=1.0).contains(&value)) { return Err(invalid("tint must contain finite RGBA components in [0, 1]")); }
        path_hint(&self.sprite_path)?;
        if let Some(animation) = &self.animation { animation.validate_for_tile(self)?; }
        Ok(())
    }

    /// Resolves the authored source and exact slice. Texture and atlas selection use the returned key.
    pub fn resolve_sprite<'a>(&self, sprites: &'a SpriteAssetIndex) -> Result<ResolvedTileSprite<'a>, AssetError> {
        self.validate()?;
        self.resolve_sprite_with_dimensions(sprites, SpriteAssetSource::dimensions)
    }

    fn resolve_sprite_with_dimensions<'a>(&self, sprites: &'a SpriteAssetIndex, dimensions: impl FnOnce(&SpriteAssetSource) -> Result<[u32; 2], AssetError>) -> Result<ResolvedTileSprite<'a>, AssetError> {
        resolve_sprite(sprites, self.sprite_key(), &self.sprite_path, dimensions)
    }

    /// Atomically write edited authoring data without touching the existing sidecar.
    /// Keep the original file bytes when the authored value is unchanged.
    pub fn save(&self, path: &Path) -> Result<(), AssetError> {
        self.validate()?;
        check_edit_path(path)?;
        if Self::load(path).is_ok_and(|current| current == *self) { return Ok(()); }
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_write(path, text.as_bytes())
    }

    /// Restore validated authoring bytes captured by a draft or undo action.
    pub fn restore_bytes(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
        check_edit_path(path)?;
        let text = std::str::from_utf8(bytes).map_err(|err| invalid(err.to_string()))?;
        Self::parse(text)?;
        crate::file::atomic_write(path, bytes)
    }

    /// Creates an authored file and its sidecar in an existing project asset directory.
    /// Both destinations must be available. The asset is published after its sidecar.
    pub fn create(&self, project: &Path, relative: &str) -> Result<TileAssetSource, AssetError> {
        let relative = path_hint(relative)?.filter(|path| Self::is_asset_path(Path::new(path))).ok_or_else(|| invalid("expected an assets/.../<Name>.tile.ron path"))?;
        let path = asset_destination(project, &relative)?;
        let sidecar = AssetMeta::sidecar_path(&path);
        ensure_vacant(&path)?;
        ensure_vacant(&sidecar)?;
        let sprites = SpriteAssetIndex::scan(project)?;
        let sprite = self.resolve_sprite(&sprites)?;
        let mut asset = self.clone();
        asset.sprite_path = sprite.source.relative.clone();
        if let Some(animation) = &mut asset.animation {
            for frame in &mut animation.frames {
                if frame.sprite_guid.is_none() && !frame.sprite_path.is_empty() { frame.sprite_path.clone_from(&asset.sprite_path); }
            }
        }
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Tile);
        // A new file at a moved Tile's former path needs a new identity.
        meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
        let asset_text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        let sidecar_text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        publish_pair(&path, asset_text.as_bytes(), &sidecar, sidecar_text.as_bytes())?;
        Ok(TileAssetSource { path, relative, meta, asset })
    }
}

fn check_edit_path(path: &Path) -> Result<(), AssetError> {
    if !TileAsset::is_asset_path(path) || !regular_file(path) { return Err(invalid(format!("expected an existing regular Tile file: {}", path.display()))); }
    Ok(())
}

pub(crate) fn resolve_sprite<'a>(sprites: &'a SpriteAssetIndex, key: SpriteKey, path: &str, dimensions: impl FnOnce(&SpriteAssetSource) -> Result<[u32; 2], AssetError>) -> Result<ResolvedTileSprite<'a>, AssetError> {
    let dependency_error = |error: AssetError| invalid(format!("Sprite {} #{} (hint {:?}): {}", key.guid, key.slice_id, path, diagnostic(&error)));
    let source = sprites.resolve(Some(key.guid), path).map_err(dependency_error)?;
    if !(1..=ASSET_META_SCHEMA_VERSION).contains(&source.meta.schema_version) {
        return Err(dependency_error(invalid(format!("{}: unsupported Sprite sidecar schema {}", source.relative, source.meta.schema_version))));
    }
    let size = dimensions(source).map_err(dependency_error)?;
    let region = source.meta.sprite.region(size, key.slice_id).map_err(dependency_error)?;
    Ok(ResolvedTileSprite { key, source, region, stale_path_hint: path_hint(path)?.is_some_and(|hint| hint != source.relative) })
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
pub struct ResolvedRuleTile<'a> {
    pub source: &'a RuleTileAssetSource,
    pub stale_path_hint: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum ResolvedTileAsset<'a> {
    Static(ResolvedTile<'a>),
    Rule(ResolvedRuleTile<'a>),
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedTileSprite<'a> {
    pub key: SpriteKey,
    pub source: &'a SpriteAssetSource,
    pub region: SpriteRegion,
    pub stale_path_hint: bool,
}

#[derive(Debug)]
enum TileSource {
    Static(TileAssetSource),
    Rule(RuleTileAssetSource),
}

struct TileEntry {
    guid: Option<AssetGuid>,
    importer: ImporterKind,
    source: Result<TileSource, AssetError>,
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
        let mut candidates = BTreeMap::new();
        let files = asset_files(project)?;
        for (relative, _) in &files {
            let asset = relative.strip_suffix(".meta").unwrap_or(relative);
            let asset_path = Path::new(asset);
            if TileAsset::is_asset_path(asset_path) {
                candidates.insert(asset.to_owned(), ImporterKind::Tile);
            } else if RuleTileAsset::is_asset_path(asset_path) {
                candidates.insert(asset.to_owned(), ImporterKind::RuleTile);
            }
        }
        let mut rule_guids = BTreeSet::new();
        for (relative, importer) in candidates {
            let entry = read_entry(project.join(&relative), &relative, importer);
            if let Some(guid) = entry.guid.filter(|guid| !guid.is_zero()) {
                index.by_guid.entry(guid).or_default().push(relative.clone());
                if importer == ImporterKind::RuleTile { rule_guids.insert(guid); }
            }
            index.entries.insert(relative, entry);
        }
        if !rule_guids.is_empty() {
            for (relative, path) in files {
                let Some(relative) = relative.strip_suffix(".meta").filter(|asset| !index.entries.contains_key(*asset)) else { continue; };
                if let Some(guid) = read_sidecar_guid(&path).filter(|guid| rule_guids.contains(guid)) {
                    index.by_guid.get_mut(&guid).expect("indexed RuleTile GUID").push(relative.to_owned());
                }
            }
            for guid in rule_guids { index.by_guid.get_mut(&guid).expect("indexed RuleTile GUID").sort_unstable(); }
        }
        Ok(index)
    }

    pub fn refresh(&mut self) -> Result<(), AssetError> {
        *self = Self::scan(&self.project)?;
        Ok(())
    }

    /// Resolves the Tile identity and authoring data even when its Sprite is unavailable.
    pub fn resolve(&self, guid: AssetGuid, path: &str) -> Result<ResolvedTile<'_>, AssetError> {
        match self.resolve_tile(guid, path)? {
            ResolvedTileAsset::Static(tile) => Ok(tile),
            ResolvedTileAsset::Rule(_) => Err(invalid(format!("GUID {guid} identifies a RuleTile, expected Tile"))),
        }
    }

    pub fn resolve_rule_tile(&self, guid: AssetGuid, path: &str) -> Result<ResolvedRuleTile<'_>, AssetError> {
        match self.resolve_tile_with_hint(guid, path, true)? {
            ResolvedTileAsset::Rule(tile) => Ok(tile),
            ResolvedTileAsset::Static(_) => Err(rule_error(format!("GUID {guid} identifies a Tile, expected RuleTile"))),
        }
    }

    /// Resolve either logical Tile type. A valid GUID takes priority over a stale path hint.
    pub fn resolve_tile(&self, guid: AssetGuid, path: &str) -> Result<ResolvedTileAsset<'_>, AssetError> {
        self.resolve_tile_with_hint(guid, path, false)
    }

    fn resolve_tile_with_hint(&self, guid: AssetGuid, path: &str, prefer_rule: bool) -> Result<ResolvedTileAsset<'_>, AssetError> {
        let hint = path_hint(path)?;
        let is_rule = prefer_rule || hint.as_ref().is_some_and(|hint| RuleTileAsset::is_asset_path(Path::new(hint)));
        let name = if is_rule { "RuleTile" } else { "Tile" };
        let error: fn(String) -> AssetError = if is_rule { rule_error } else { invalid };
        if guid.is_zero() { return Err(error(format!("{name} GUID must be nonzero"))); }
        if let Some(paths) = self.by_guid.get(&guid).map(Vec::as_slice) {
            let [relative] = paths else { return Err(duplicate(guid, paths)); };
            let source = self.entry_source(relative, &self.entries[relative])?;
            let stale_path_hint = hint.is_some_and(|hint| hint != *relative);
            return Ok(match source {
                TileSource::Static(source) => ResolvedTileAsset::Static(ResolvedTile { source, stale_path_hint }),
                TileSource::Rule(source) => ResolvedTileAsset::Rule(ResolvedRuleTile { source, stale_path_hint }),
            });
        }
        if let Some(relative) = hint.as_ref()
            && let Some(entry) = self.entries.get(relative)
        {
            if let Some(actual) = entry.guid.filter(|actual| !actual.is_zero() && *actual != guid) {
                return Err(error(format!("identity conflict: {relative} has GUID {actual}, reference requires {guid}")));
            }
            if let Err(cause) = self.entry_source(relative, entry) { return Err(error(format!("{name} GUID {guid}: {}", diagnostic(&cause)))); }
        }
        Err(error(format!("missing {name} file or sidecar for GUID {guid} (hint {path:?})")))
    }

    pub fn iter(&self) -> impl Iterator<Item = &TileAssetSource> {
        self.valid_sources().filter_map(|source| match source {
            TileSource::Static(source) => Some(source),
            TileSource::Rule(_) => None,
        })
    }

    pub fn iter_rule_tiles(&self) -> impl Iterator<Item = &RuleTileAssetSource> {
        self.valid_sources().filter_map(|source| match source {
            TileSource::Rule(source) => Some(source),
            TileSource::Static(_) => None,
        })
    }

    fn valid_sources(&self) -> impl Iterator<Item = &TileSource> {
        self.entries.values().filter_map(|entry| {
            let unique = self.by_guid.get(&entry.guid?).is_some_and(|paths| paths.len() == 1);
            entry.source.as_ref().ok().filter(|_| unique)
        })
    }

    /// Resolve group metadata for occupied cells without losing unresolved logical GUIDs.
    pub fn rule_tile_neighbor(&self, guid: Option<AssetGuid>) -> RuleTileNeighbor<'_> {
        match guid {
            None => RuleTileNeighbor::Empty,
            Some(guid) => RuleTileNeighbor::Occupied { guid, match_group: self.rule_tile_group(guid) },
        }
    }

    pub fn rule_tile_group(&self, guid: AssetGuid) -> &str {
        let Some([relative]) = self.by_guid.get(&guid).map(Vec::as_slice) else { return ""; };
        let Ok(TileSource::Rule(source)) = &self.entries[relative].source else { return ""; };
        source.asset.match_group()
    }

    /// Project-wide cook preflight. Reports every invalid pair and Tile-to-Sprite edge in path order.
    /// Check every RuleTile pair and its default and enabled Sprite dependencies in path order.
    pub fn validate_rule_tile_sprite_dependencies(&self, sprites: &SpriteAssetIndex) -> Result<Vec<RuleTileSpriteDependency>, AssetError> {
        let mut dependencies = Vec::new();
        let mut errors = Vec::new();
        let mut sizes = BTreeMap::new();
        for (relative, entry) in &self.entries {
            if entry.importer != ImporterKind::RuleTile { continue; }
            match self.entry_source(relative, entry) {
                Ok(TileSource::Rule(tile)) => {
                    for reference in tile.asset.sprite_dependencies() {
                        match reference.resolve_with_dimensions(sprites, |source| cached_dimensions(&mut sizes, source)) {
                            Ok(sprite) => dependencies.push(RuleTileSpriteDependency {
                                tile_guid: tile.meta.guid, tile_path: relative.clone(), rule_id: reference.rule_id, rule_index: reference.rule_index,
                                sprite: sprite.key, sprite_path: sprite.source.relative.clone(), stale_sprite_path_hint: sprite.stale_path_hint,
                            }),
                            Err(error) => errors.push(format!("RuleTile {relative} (GUID {}) -> {}", tile.meta.guid, diagnostic(&error))),
                        }
                    }
                }
                Ok(TileSource::Static(_)) => unreachable!("RuleTile entry"),
                Err(error) => errors.push(diagnostic(&error)),
            }
        }
        if errors.is_empty() { Ok(dependencies) } else { Err(rule_error(errors.join("; "))) }
    }

    fn entry_source<'a>(&self, relative: &str, entry: &'a TileEntry) -> Result<&'a TileSource, AssetError> {
        if let Some(guid) = entry.guid
            && let Some(paths) = self.by_guid.get(&guid).filter(|paths| paths.len() > 1)
        {
            return Err(duplicate(guid, paths));
        }
        entry.source.as_ref().map_err(|error| {
            let identity = entry.guid.map_or_else(String::new, |guid| format!(" (GUID {guid})"));
            let message = format!("{relative}{identity}: {}", diagnostic(error));
            if entry.importer == ImporterKind::RuleTile { rule_error(message) } else { invalid(message) }
        })
    }
}

pub(crate) fn cached_dimensions(sizes: &mut BTreeMap<AssetGuid, Result<[u32; 2], String>>, source: &SpriteAssetSource) -> Result<[u32; 2], AssetError> {
    sizes.entry(source.meta.guid).or_insert_with(|| source.dimensions().map_err(|err| err.to_string()))
        .as_ref().copied().map_err(|err| invalid(format!("{}: {err}", source.relative)))
}

fn duplicate(guid: AssetGuid, paths: &[String]) -> AssetError {
    if paths.iter().any(|path| RuleTileAsset::is_asset_path(Path::new(path))) {
        rule_error(format!("duplicate RuleTile GUID {guid}: {}", paths.join(", ")))
    } else {
        invalid(format!("duplicate Tile GUID {guid}: {}", paths.join(", ")))
    }
}

#[derive(Deserialize)]
struct SidecarIdentity { guid: AssetGuid }

fn read_sidecar_guid(path: &Path) -> Option<AssetGuid> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    ron::from_str::<SidecarIdentity>(text).ok().map(|identity| identity.guid).or_else(|| crate::meta::extract_legacy_guid(text))
}

fn read_entry(path: PathBuf, relative: &str, importer: ImporterKind) -> TileEntry {
    let name = if importer == ImporterKind::RuleTile { "RuleTile" } else { "Tile" };
    let mut guid = None;
    let source = (|| {
        let sidecar = AssetMeta::sidecar_path(&path);
        if !regular_file(&sidecar) { return Err(invalid(format!("missing or non-regular {name} sidecar"))); }
        let text = std::fs::read_to_string(sidecar)?;
        let text = text.trim_start_matches('\u{feff}');
        let meta = match ron::from_str::<AssetMeta>(text) {
            Ok(meta) => meta,
            Err(error) => {
                guid = ron::from_str::<SidecarIdentity>(text).ok().map(|identity| identity.guid);
                if importer == ImporterKind::RuleTile && guid.is_none() { guid = crate::meta::extract_legacy_guid(text); }
                return Err(invalid(format!("invalid {name} sidecar: {error}")));
            }
        };
        guid = Some(meta.guid);
        if meta.schema_version != ASSET_META_SCHEMA_VERSION { return Err(invalid(format!("unsupported {name} sidecar schema {}", meta.schema_version))); }
        if meta.guid.is_zero() { return Err(invalid(format!("{name} sidecar requires a nonzero GUID"))); }
        if meta.importer != importer { return Err(invalid(format!("sidecar uses {:?} importer, expected {name}", meta.importer))); }
        if !regular_file(&path) { return Err(invalid(format!("missing or non-regular {name} file"))); }
        let relative = relative.to_owned();
        if importer == ImporterKind::RuleTile {
            let asset = RuleTileAsset::load(&path)?;
            Ok(TileSource::Rule(RuleTileAssetSource { path, relative, meta, asset }))
        } else {
            let asset = TileAsset::load(&path)?;
            Ok(TileSource::Static(TileAssetSource { path, relative, meta, asset }))
        }
    })();
    TileEntry { guid, importer, source }
}

pub(crate) fn path_hint(path: &str) -> Result<Option<String>, AssetError> {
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

pub(crate) fn asset_destination(project: &Path, relative: &str) -> Result<PathBuf, AssetError> {
    let mut directory = project.to_path_buf();
    let (folders, name) = relative.rsplit_once('/').expect("normalized asset path has an assets parent");
    for folder in folders.split('/') {
        directory.push(folder);
        let metadata = std::fs::symlink_metadata(&directory)?;
        if !metadata.is_dir() || crate::file::is_link(&metadata) { return Err(invalid(format!("{} must be a regular asset directory", directory.display()))); }
    }
    Ok(directory.join(name))
}

pub(crate) fn ensure_vacant(path: &Path) -> Result<(), AssetError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(invalid(format!("destination already exists: {}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn publish_pair(asset: &Path, asset_bytes: &[u8], sidecar: &Path, sidecar_bytes: &[u8]) -> Result<(), AssetError> {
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
    result.map_err(|error| {
        let name = if RuleTileAsset::is_asset_path(asset) { "RuleTile" } else { "Tile" };
        invalid(format!("cannot create {name} pair at {}: {error}", asset.display()))
    })
}

fn invalid(reason: impl Into<String>) -> AssetError { AssetError::InvalidTile(reason.into()) }
fn rule_error(reason: impl Into<String>) -> AssetError { AssetError::InvalidRuleTile(reason.into()) }

pub(crate) fn diagnostic(error: &AssetError) -> String {
    match error {
        AssetError::InvalidTile(reason) | AssetError::InvalidRuleTile(reason) | AssetError::InvalidSprite(reason) => reason.clone(),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests;
