//! RuleTile authoring and deterministic eight-neighbor evaluation.

use crate::tile::{asset_destination, cached_dimensions, diagnostic, ensure_vacant, path_hint, publish_pair, resolve_sprite};
use crate::{AssetError, AssetMeta, ImporterKind, ResolvedTileSprite, SpriteAssetIndex, SpriteAssetSource, SpriteKey, TileAssetIndex, TileCollision};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod shadow;
pub use shadow::RuleTileShadow;

const VERSION: u32 = 1;
const EXTENSION: &str = ".ruletile.ron";

/// Inspector row order with +Y up: NW, N, NE, W, E, SW, S, SE.
pub const RULE_NEIGHBOR_OFFSETS: [[i32; 2]; 8] = [[-1, 1], [0, 1], [1, 1], [-1, 0], [1, 0], [-1, -1], [0, -1], [1, -1]];

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum NeighborCondition {
    #[default]
    DontCare,
    This,
    NotThis,
    Empty,
    AnyNonEmpty,
    Specific { guid: AssetGuid, #[serde(default)] path: String },
    MatchGroup(String),
}

/// A missing asset still occupies its cell. Static and missing assets have an empty group.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RuleTileNeighbor<'a> {
    #[default]
    Empty,
    Occupied { guid: AssetGuid, match_group: &'a str },
    OccupiedVariant { guid: AssetGuid, family_guid: AssetGuid, match_group: &'a str },
}

impl NeighborCondition {
    pub fn matches(&self, own_family: AssetGuid, neighbor: RuleTileNeighbor<'_>) -> bool {
        let (guid, family_guid, match_group) = match neighbor {
            RuleTileNeighbor::Empty => return matches!(self, Self::DontCare | Self::NotThis | Self::Empty),
            RuleTileNeighbor::Occupied { guid, match_group } => (guid, guid, match_group),
            RuleTileNeighbor::OccupiedVariant { guid, family_guid, match_group } => (guid, family_guid, match_group),
        };
        match self {
            Self::DontCare | Self::AnyNonEmpty => true,
            Self::Empty => false,
            Self::This => family_guid == own_family,
            Self::NotThis => family_guid != own_family,
            Self::Specific { guid: expected, .. } => guid == *expected,
            Self::MatchGroup(name) => {
                let name = name.trim();
                !name.is_empty() && (family_guid == own_family || match_group == name)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum RuleSymmetry {
    #[default]
    Fixed,
    Rotate90,
    MirrorX,
    MirrorY,
    MirrorXY,
}

impl RuleSymmetry {
    /// The first matching transform in this sequence wins.
    pub fn transforms(self) -> &'static [QuadTransform2D] {
        use QuadTransform2D::*;
        match self {
            Self::Fixed => &[Identity],
            Self::Rotate90 => &[Identity, Rotate90CW, Rotate180, Rotate270CW],
            Self::MirrorX => &[Identity, FlipX],
            Self::MirrorY => &[Identity, FlipY],
            Self::MirrorXY => &[Identity, FlipX, FlipY, FlipXY],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum QuadTransform2D {
    #[default]
    Identity,
    Rotate90CW,
    Rotate180,
    Rotate270CW,
    FlipX,
    FlipY,
    FlipXY,
}

impl QuadTransform2D {
    /// Map an authored normalized offset to the grid, with +X right and +Y up.
    pub const fn map_offset(self, [x, y]: [i32; 2]) -> [i32; 2] {
        match self {
            Self::Identity => [x, y],
            Self::Rotate90CW => [y, -x],
            Self::Rotate180 | Self::FlipXY => [-x, -y],
            Self::Rotate270CW => [-y, x],
            Self::FlipX => [-x, y],
            Self::FlipY => [x, -y],
        }
    }

    /// For each authored corner BL, BR, TR, TL, the index of its transformed grid corner.
    pub fn quad_corner_indices(self) -> [usize; 4] {
        [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(|corner| match self.map_offset(corner) {
            [-1, -1] => 0,
            [1, -1] => 1,
            [1, 1] => 2,
            [-1, 1] => 3,
            _ => unreachable!("orthogonal transform preserves corners"),
        })
    }

    const fn build_neighbor_permutation(self) -> [usize; 8] {
        let mut permutation = [0; 8];
        let mut index = 0;
        while index < permutation.len() {
            let [x, y] = self.map_offset(RULE_NEIGHBOR_OFFSETS[index]);
            let slot = (1 - y) * 3 + x + 1;
            permutation[index] = (slot - (slot > 4) as i32) as usize;
            index += 1;
        }
        permutation
    }

    fn neighbor_permutation(self) -> [usize; 8] {
        use QuadTransform2D::*;
        const PERMUTATIONS: [[usize; 8]; 7] = [
            Identity.build_neighbor_permutation(), Rotate90CW.build_neighbor_permutation(), Rotate180.build_neighbor_permutation(),
            Rotate270CW.build_neighbor_permutation(), FlipX.build_neighbor_permutation(), FlipY.build_neighbor_permutation(), FlipXY.build_neighbor_permutation(),
        ];
        PERMUTATIONS[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleTileAsset {
    #[serde(default = "version")]
    pub version: u32,
    pub default_sprite_guid: AssetGuid,
    #[serde(default)]
    pub default_sprite_path: String,
    #[serde(default)]
    pub default_sprite_slice_id: u32,
    #[serde(default = "white")]
    pub tint: [f32; 4],
    #[serde(default)]
    pub default_collision: TileCollision,
    #[serde(default)]
    pub match_group: String,
    #[serde(default = "first_rule_id")]
    pub next_rule_id: u32,
    #[serde(default)]
    pub rules: Vec<TilingRule>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TilingRule {
    pub id: u32,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub neighbors: [NeighborCondition; 8],
    #[serde(default)]
    pub symmetry: RuleSymmetry,
    #[serde(default)]
    pub sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub sprite_path: String,
    #[serde(default)]
    pub sprite_slice_id: u32,
    #[serde(default = "yes")]
    pub apply_symmetry_to_output: bool,
    #[serde(default)]
    pub collision_override: Option<TileCollision>,
}

impl TilingRule {
    pub fn new(id: u32) -> Self {
        Self {
            id, enabled: true, neighbors: std::array::from_fn(|_| NeighborCondition::DontCare), symmetry: RuleSymmetry::Fixed,
            sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, apply_symmetry_to_output: true, collision_override: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuleTileMatch {
    pub rule_id: Option<u32>,
    pub rule_index: Option<usize>,
    pub sprite: SpriteKey,
    pub collision: TileCollision,
    /// The winning predicate pose, even when the authored output stays upright.
    pub matched_transform: QuadTransform2D,
    pub transform: QuadTransform2D,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuleTileSpriteRef<'a> {
    pub rule_id: Option<u32>,
    pub rule_index: Option<usize>,
    pub sprite: SpriteKey,
    pub sprite_path: &'a str,
}

impl RuleTileSpriteRef<'_> {
    pub fn resolve(self, sprites: &SpriteAssetIndex) -> Result<ResolvedTileSprite<'_>, AssetError> {
        self.resolve_with_dimensions(sprites, SpriteAssetSource::dimensions)
    }

    pub(crate) fn resolve_with_dimensions<'s>(self, sprites: &'s SpriteAssetIndex, dimensions: impl FnOnce(&SpriteAssetSource) -> Result<[u32; 2], AssetError>) -> Result<ResolvedTileSprite<'s>, AssetError> {
        resolve_sprite(sprites, self.sprite, self.sprite_path, dimensions).map_err(|error| {
            let label = self.rule_id.map_or_else(|| "default Sprite".into(), |id| format!("rule ID {id}"));
            invalid(format!("{label}: {}", diagnostic(&error)))
        })
    }
}

#[derive(Clone, Debug)]
pub struct RuleTileAssetSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
    pub asset: RuleTileAsset,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RuleTileSpriteDependency {
    pub tile_guid: AssetGuid,
    pub tile_path: String,
    pub rule_id: Option<u32>,
    pub rule_index: Option<usize>,
    pub sprite: SpriteKey,
    pub sprite_path: String,
    pub stale_sprite_path_hint: bool,
}

impl RuleTileAsset {
    pub const MAX_RULES: usize = 128;
    pub const MAX_GROUP_LENGTH: usize = 64;

    pub fn new(default_sprite: SpriteKey, default_sprite_path: impl Into<String>) -> Self {
        Self {
            version: VERSION, default_sprite_guid: default_sprite.guid, default_sprite_path: default_sprite_path.into(),
            default_sprite_slice_id: default_sprite.slice_id, tint: white(), default_collision: TileCollision::None,
            match_group: String::new(), next_rule_id: first_rule_id(), rules: Vec::new(),
        }
    }

    pub fn is_asset_path(path: &Path) -> bool {
        path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(EXTENSION))
    }

    /// Read the authoring file. Use TileAssetIndex to require and resolve its sidecar identity.
    #[cfg(feature = "ron-format")]
    pub fn load(path: &Path) -> Result<Self, AssetError> {
        let text = std::fs::read_to_string(path)?;
        let mut tile: Self = ron::from_str(text.trim_start_matches('\u{feff}'))?;
        tile.validate()?;
        tile.normalize()?;
        Ok(tile)
    }

    pub fn validate(&self) -> Result<(), AssetError> {
        if self.version != VERSION { return Err(AssetError::UnsupportedRuleTileVersion(self.version)); }
        if self.default_sprite_guid.is_zero() { return Err(invalid("default Sprite GUID must be nonzero")); }
        if !self.tint.into_iter().all(|value| (0.0..=1.0).contains(&value)) { return Err(invalid("tint must contain finite RGBA components in [0, 1]")); }
        validate_group(&self.match_group)?;
        rule_path_hint(&self.default_sprite_path)?;
        if self.rules.len() > Self::MAX_RULES { return Err(invalid(format!("at most {} rules are allowed", Self::MAX_RULES))); }
        if self.next_rule_id == 0 { return Err(invalid("next_rule_id must be nonzero")); }
        let mut ids = BTreeSet::new();
        for rule in &self.rules {
            if rule.id == 0 || rule.id >= self.next_rule_id || !ids.insert(rule.id) {
                return Err(invalid(format!("invalid or duplicate rule ID {} (next_rule_id {})", rule.id, self.next_rule_id)));
            }
            if rule.sprite_guid.is_some_and(|guid| guid.is_zero()) { return Err(invalid(format!("rule ID {} requires a nonzero Sprite GUID", rule.id))); }
            rule_path_hint(&rule.sprite_path)?;
            for condition in &rule.neighbors {
                match condition {
                    NeighborCondition::Specific { guid, path } => {
                        if guid.is_zero() { return Err(invalid(format!("rule ID {} requires a nonzero Specific GUID", rule.id))); }
                        rule_path_hint(path)?;
                    }
                    NeighborCondition::MatchGroup(group) => validate_group(group)?,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Reserve a new stable ID for an insertion or duplication. Deleted IDs are never recycled.
    pub fn allocate_rule_id(&mut self) -> Result<u32, AssetError> {
        let id = self.next_rule_id;
        if self.rules.len() >= Self::MAX_RULES { return Err(invalid(format!("at most {} rules are allowed", Self::MAX_RULES))); }
        if id == 0 || self.rules.iter().any(|rule| rule.id >= id) { return Err(invalid("invalid next_rule_id")); }
        self.next_rule_id = id.checked_add(1).ok_or_else(|| invalid("rule ID space exhausted"))?;
        Ok(id)
    }

    pub fn add_rule(&mut self) -> Result<u32, AssetError> {
        let id = self.allocate_rule_id()?;
        self.rules.push(TilingRule { sprite_slice_id: self.default_sprite_slice_id, ..TilingRule::new(id) });
        Ok(id)
    }

    pub fn default_sprite_key(&self) -> SpriteKey {
        SpriteKey { guid: self.default_sprite_guid, slice_id: self.default_sprite_slice_id }
    }

    pub fn match_group(&self) -> &str { self.match_group.trim() }

    /// Resolve the default reference, or the reference of an existing rule (including disabled rules).
    pub fn sprite_reference(&self, rule_index: Option<usize>) -> Option<RuleTileSpriteRef<'_>> {
        let Some(index) = rule_index else {
            return Some(RuleTileSpriteRef { rule_id: None, rule_index: None, sprite: self.default_sprite_key(), sprite_path: &self.default_sprite_path });
        };
        let rule = self.rules.get(index)?;
        let (guid, path) = rule.sprite_guid.map_or((self.default_sprite_guid, &self.default_sprite_path), |guid| (guid, &rule.sprite_path));
        Some(RuleTileSpriteRef { rule_id: Some(rule.id), rule_index, sprite: SpriteKey { guid, slice_id: rule.sprite_slice_id }, sprite_path: path })
    }

    /// Default first, then every enabled rule in author order, including shadowed rules.
    pub fn sprite_dependencies(&self) -> impl Iterator<Item = RuleTileSpriteRef<'_>> {
        std::iter::once(None).chain(self.rules.iter().enumerate().filter(|(_, rule)| rule.enabled).map(|(index, _)| Some(index)))
            .filter_map(|index| self.sprite_reference(index))
    }

    /// Match in RULE_NEIGHBOR_OFFSETS order using the center cell's family GUID.
    pub fn evaluate(&self, family_guid: AssetGuid, neighbors: &[RuleTileNeighbor<'_>; 8]) -> RuleTileMatch {
        for (index, rule) in self.rules.iter().enumerate().filter(|(_, rule)| rule.enabled) {
            for &transform in rule.symmetry.transforms() {
                let permutation = transform.neighbor_permutation();
                if rule.neighbors.iter().zip(permutation).all(|(expected, slot)| expected.matches(family_guid, neighbors[slot])) {
                    let sprite = SpriteKey { guid: rule.sprite_guid.unwrap_or(self.default_sprite_guid), slice_id: rule.sprite_slice_id };
                    return RuleTileMatch {
                        rule_id: Some(rule.id), rule_index: Some(index), sprite,
                        collision: rule.collision_override.unwrap_or(self.default_collision),
                        matched_transform: transform,
                        transform: if rule.apply_symmetry_to_output { transform } else { QuadTransform2D::Identity },
                    };
                }
            }
        }
        RuleTileMatch {
            rule_id: None, rule_index: None, sprite: self.default_sprite_key(), collision: self.default_collision,
            matched_transform: QuadTransform2D::Identity, transform: QuadTransform2D::Identity,
        }
    }

    /// Publish a new authoring file and sidecar. Both destinations must be vacant.
    #[cfg(feature = "ron-format")]
    pub fn create(&self, project: &Path, relative: &str) -> Result<RuleTileAssetSource, AssetError> {
        let (relative, path) = destination(project, relative)?;
        let sidecar = AssetMeta::sidecar_path(&path);
        ensure_vacant(&path).and_then(|()| ensure_vacant(&sidecar)).map_err(as_rule_error)?;
        let mut asset = self.normalized_copy()?;
        let sprites = SpriteAssetIndex::scan(project)?;
        let mut sizes = BTreeMap::new();
        let mut dependencies = asset.sprite_dependencies();
        let default_sprite = dependencies.next().expect("default Sprite reference")
            .resolve_with_dimensions(&sprites, |source| cached_dimensions(&mut sizes, source))?;
        for dependency in dependencies {
            dependency.resolve_with_dimensions(&sprites, |source| cached_dimensions(&mut sizes, source))?;
        }
        asset.default_sprite_path = default_sprite.source.relative.clone();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::RuleTile);
        meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
        let asset_text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        let sidecar_text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        publish_pair(&path, asset_text.as_bytes(), &sidecar, sidecar_text.as_bytes()).map_err(as_rule_error)?;
        Ok(RuleTileAssetSource { path, relative, meta, asset })
    }

    /// Replace the current authoring file for this identity, preserving every sidecar byte.
    /// GUID resolution also permits a stale path hint after a move.
    #[cfg(feature = "ron-format")]
    pub fn update(&self, project: &Path, relative: &str, guid: AssetGuid) -> Result<RuleTileAssetSource, AssetError> {
        let asset = self.normalized_copy()?;
        let index = TileAssetIndex::scan(project)?;
        let mut source = index.resolve_rule_tile(guid, relative)?.source.clone();
        destination(project, &source.relative)?;
        let text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_write(&source.path, text.as_bytes())?;
        source.asset = asset;
        Ok(source)
    }

    fn normalized_copy(&self) -> Result<Self, AssetError> {
        self.validate()?;
        let mut asset = self.clone();
        asset.normalize()?;
        Ok(asset)
    }

    fn normalize(&mut self) -> Result<(), AssetError> {
        self.default_sprite_path = rule_path_hint(&self.default_sprite_path)?.unwrap_or_default();
        self.match_group = self.match_group.trim().into();
        for rule in &mut self.rules {
            rule.sprite_path = rule_path_hint(&rule.sprite_path)?.unwrap_or_default();
            for condition in &mut rule.neighbors {
                match condition {
                    NeighborCondition::Specific { path, .. } => *path = rule_path_hint(path)?.unwrap_or_default(),
                    NeighborCondition::MatchGroup(group) => *group = group.trim().into(),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn destination(project: &Path, relative: &str) -> Result<(String, PathBuf), AssetError> {
    let relative = rule_path_hint(relative)?.filter(|path| RuleTileAsset::is_asset_path(Path::new(path)))
        .ok_or_else(|| invalid("expected an assets/.../<Name>.ruletile.ron path"))?;
    let path = asset_destination(project, &relative).map_err(as_rule_error)?;
    Ok((relative, path))
}

fn rule_path_hint(path: &str) -> Result<Option<String>, AssetError> { path_hint(path).map_err(as_rule_error) }
fn as_rule_error(error: AssetError) -> AssetError { invalid(diagnostic(&error)) }
fn invalid(reason: impl Into<String>) -> AssetError { AssetError::InvalidRuleTile(reason.into()) }
fn version() -> u32 { VERSION }
fn first_rule_id() -> u32 { 1 }
fn white() -> [f32; 4] { [1.0; 4] }
fn yes() -> bool { true }

fn validate_group(group: &str) -> Result<(), AssetError> {
    if group.trim().chars().count() > RuleTileAsset::MAX_GROUP_LENGTH { return Err(invalid("match group must contain at most 64 characters")); }
    Ok(())
}

#[cfg(test)]
mod tests;
