//! Shared authored-cell evaluation for rendering, brush previews and collision.

use super::{ReadyTile, TileAssetState};
use me_asset::{QuadTransform2D, ResolvedTileSprite, RuleTileAsset, RuleTileMatch, RuleTileNeighbor, RuleTileSpriteRef, SpriteAssetIndex, SpriteKey, TileCollision};
use me_base::AssetGuid;
use me_ecs::tilemap::{CellCoord, TileRef, rule_neighbors_with};
use std::collections::BTreeMap;

pub type RuleTileGroups = BTreeMap<AssetGuid, String>;

/// The query returns the logical GUID even when its authored asset cannot be loaded.
pub fn match_rule_tile(asset: &RuleTileAsset, guid: AssetGuid, cell: CellCoord, tile_at: impl FnMut(CellCoord) -> Option<AssetGuid>, groups: &RuleTileGroups) -> RuleTileMatch {
    let neighbors = rule_neighbors_with(cell, tile_at).map(|neighbor| {
        neighbor.map_or(RuleTileNeighbor::Empty, |guid| {
            RuleTileNeighbor::Occupied { guid, match_group: groups.get(&guid).map_or("", String::as_str) }
        })
    });
    asset.evaluate(guid, &neighbors)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuleTileState {
    pub asset: RuleTileAsset,
    /// Default at `None`, enabled outputs keyed by stable rule ID.
    pub outputs: BTreeMap<Option<u32>, TileAssetState>,
}

impl RuleTileState {
    pub(crate) fn resolve<'a>(&'a self, tile: &TileRef, cell: CellCoord, tile_at: impl Fn(CellCoord) -> Option<AssetGuid>, groups: &RuleTileGroups) -> ResolvedTileCell<'a> {
        let matched = match_rule_tile(&self.asset, tile.tile_guid, cell, tile_at, groups);
        ResolvedTileCell { matched: Some(matched), state: self.outputs.get(&matched.rule_id) }
    }
}

/// The selected authored output, even if its source is unavailable.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedTileCell<'a> {
    pub matched: Option<RuleTileMatch>,
    pub state: Option<&'a TileAssetState>,
}

impl ResolvedTileCell<'_> {
    pub fn sample(&self) -> Option<&ReadyTile> {
        match self.state? {
            TileAssetState::Ready(tile) => Some(tile),
            TileAssetState::Missing { .. } => None,
        }
    }

    pub fn sprite(&self) -> Option<SpriteKey> { self.matched.map(|matched| matched.sprite).or_else(|| self.sample().map(|sample| sample.sprite)) }

    pub fn transform(&self) -> QuadTransform2D { self.matched.map_or(QuadTransform2D::Identity, |matched| matched.transform) }

    /// Invalid RuleTile outputs produce an empty collision cell.
    pub fn rule_collision(&self) -> Option<TileCollision> {
        self.matched.map(|matched| if self.sample().is_some() { matched.collision } else { TileCollision::None })
    }
}

#[derive(Default)]
pub struct RuleSpriteValidation {
    decoded: BTreeMap<AssetGuid, Result<(), String>>,
}

impl RuleSpriteValidation {
    /// Validate authored slicing and image payload once per source, independently of atlas residency.
    pub fn validate(&mut self, output: RuleTileSpriteRef<'_>, sprites: &SpriteAssetIndex) -> Result<(), String> {
        let sprite = output.resolve(sprites).map_err(|error| error.to_string())?;
        self.validate_resolved(&sprite)
    }

    pub fn validate_resolved(&mut self, sprite: &ResolvedTileSprite<'_>) -> Result<(), String> {
        self.decoded.entry(sprite.key.guid).or_insert_with(|| {
            let image = std::fs::read(&sprite.source.path).map_err(|error| format!("Sprite {}: {error}", sprite.source.relative))?;
            image::load_from_memory(&image).map(|_| ()).map_err(|error| format!("Sprite {}: {error}", sprite.source.relative))
        }).clone()
    }
}
