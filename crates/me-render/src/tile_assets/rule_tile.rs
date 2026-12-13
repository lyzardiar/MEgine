//! Shared authored-cell evaluation for rendering, brush previews and collision.

use super::{ReadyTile, TileAssetState};
use crate::{sprite_assets::SpriteSampling, tilemap::TileAssetRef};
use me_asset::{QuadTransform2D, ResolvedRuleTileVariant, ResolvedTileSprite, RuleTileAsset, RuleTileMatch, RuleTileNeighbor, RuleTileSpriteRef, SpriteAssetIndex, SpriteKey, TileAssetIndex, TileCollision};
use me_base::AssetGuid;
use me_ecs::tilemap::{CellCoord, TileRef, rule_neighbors_with};
use std::collections::BTreeMap;

/// Index snapshot keyed by the actual authored Tile GUID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleTileGroups(BTreeMap<AssetGuid, (AssetGuid, String)>);

impl RuleTileGroups {
    pub fn new() -> Self { Self::default() }

    pub fn from_index(index: &TileAssetIndex) -> Self {
        let mut groups = Self::new();
        let guids = index.iter_rule_tiles().map(|source| source.meta.guid)
            .chain(index.iter_rule_tile_variants().map(|source| source.meta.guid));
        for guid in guids {
            groups.set_family(guid, index.rule_tile_family(guid), index.rule_tile_group(guid).to_owned());
        }
        groups
    }

    pub fn insert(&mut self, guid: AssetGuid, group: String) { self.set_family(guid, guid, group); }

    pub fn set_family(&mut self, guid: AssetGuid, family: AssetGuid, group: String) {
        if guid == family && group.is_empty() { self.0.remove(&guid); } else { self.0.insert(guid, (family, group)); }
    }

    pub fn family(&self, guid: AssetGuid) -> AssetGuid { self.0.get(&guid).map_or(guid, |entry| entry.0) }

    pub fn changed_guids<'a>(&'a self, next: &'a Self) -> impl Iterator<Item = AssetGuid> + 'a {
        self.0.iter().filter(move |(guid, metadata)| next.0.get(*guid) != Some(*metadata)).map(|(guid, _)| *guid)
            .chain(next.0.keys().filter(move |guid| !self.0.contains_key(*guid)).copied())
    }

    fn neighbor(&self, guid: AssetGuid) -> RuleTileNeighbor<'_> {
        match self.0.get(&guid) {
            Some((family_guid, match_group)) if *family_guid != guid => RuleTileNeighbor::OccupiedVariant { guid, family_guid: *family_guid, match_group },
            entry => RuleTileNeighbor::Occupied { guid, match_group: entry.map_or("", |entry| entry.1.as_str()) },
        }
    }
}

/// The query returns the logical GUID even when its authored asset cannot be loaded.
pub fn match_rule_tile(asset: &RuleTileAsset, guid: AssetGuid, cell: CellCoord, tile_at: impl FnMut(CellCoord) -> Option<AssetGuid>, groups: &RuleTileGroups) -> RuleTileMatch {
    let neighbors = rule_neighbors_with(cell, tile_at).map(|neighbor| {
        neighbor.map_or(RuleTileNeighbor::Empty, |guid| groups.neighbor(guid))
    });
    asset.evaluate(groups.family(guid), &neighbors)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuleTileState {
    pub base: TileAssetRef,
    pub tile_path: String,
    pub asset: RuleTileAsset,
    /// Default at `None`, enabled outputs keyed by stable rule ID.
    pub outputs: BTreeMap<Option<u32>, TileAssetState>,
    pub overrides: BTreeMap<Option<u32>, RuleTileOverride>,
    pub(crate) fault_generations: BTreeMap<(Option<u32>, bool), u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DormantRuleOverride {
    RuleDisabled,
    RuleMissing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RuleTileOverrideState {
    Active(TileAssetState),
    Dormant(DormantRuleOverride),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuleTileOverride {
    pub sprite: SpriteKey,
    pub path: String,
    pub state: RuleTileOverrideState,
}

impl RuleTileOverride {
    pub fn output(&self) -> Option<&TileAssetState> {
        match &self.state {
            RuleTileOverrideState::Active(state) => Some(state),
            RuleTileOverrideState::Dormant(_) => None,
        }
    }
}

/// Logical output selection. The separate sampling field describes atlas or source residency.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TileCellStatus {
    Static,
    Base,
    Override,
    OverrideFallback,
    InvalidBaseSprite,
    MissingBase,
    InvalidVariant,
    MissingAsset,
}

impl RuleTileState {
    /// Default and enabled rules, followed by active variant overrides.
    pub fn output_slots(&self) -> impl Iterator<Item = (Option<u32>, bool, &TileAssetState)> {
        self.outputs.iter().map(|(id, state)| (*id, false, state)).chain(
            self.overrides.iter().filter_map(|(id, slot)| Some((*id, true, slot.output()?)))
        )
    }

    pub(crate) fn output_failure(&self, guid: AssetGuid, id: Option<u32>, is_override: bool) -> Option<String> {
        let state = if is_override { self.overrides.get(&id)?.output()? } else { self.outputs.get(&id)? };
        let TileAssetState::Missing { sprite: Some(sprite), reason } = state else { return None; };
        if guid == self.base.0 {
            return Some(super::rule_output_diagnostic(&self.base, id, *sprite, reason));
        }
        let sprite_path = if is_override { self.overrides.get(&id)?.path.as_str() }
            else { self.asset.sprite_reference(self.asset.rules.iter().position(|rule| Some(rule.id) == id))?.sprite_path };
        let output = RuleTileSpriteRef { rule_id: id, rule_index: None, sprite: *sprite, sprite_path };
        Some(variant_output_diagnostic((guid, &self.tile_path), (self.base.0, &self.base.1), is_override, output, reason))
    }

    pub(crate) fn resolve<'a>(&'a self, tile: &TileRef, cell: CellCoord, tile_at: impl Fn(CellCoord) -> Option<AssetGuid>, groups: &RuleTileGroups) -> ResolvedTileCell<'a> {
        let matched = match_rule_tile(&self.asset, tile.tile_guid, cell, tile_at, groups);
        let (state, status) = self.select(matched.rule_id);
        let override_slot = self.overrides.get(&matched.rule_id);
        ResolvedTileCell { actual_guid: tile.tile_guid, family_guid: groups.family(tile.tile_guid), base: Some(&self.base), matched: Some(matched), state, status, override_slot }
    }

    pub(crate) fn select(&self, rule_id: Option<u32>) -> (Option<&TileAssetState>, TileCellStatus) {
        let base = self.outputs.get(&rule_id);
        let override_slot = self.overrides.get(&rule_id);
        match (base, override_slot.and_then(RuleTileOverride::output)) {
            (Some(TileAssetState::Ready(_)), Some(ready @ TileAssetState::Ready(_))) => (Some(ready), TileCellStatus::Override),
            (Some(TileAssetState::Ready(_)), Some(TileAssetState::Missing { .. })) => (base, TileCellStatus::OverrideFallback),
            (Some(TileAssetState::Ready(_)), None) => (base, TileCellStatus::Base),
            _ => (base, TileCellStatus::InvalidBaseSprite),
        }
    }
}

/// The selected authored output, even if its source is unavailable.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedTileCell<'a> {
    pub actual_guid: AssetGuid,
    pub family_guid: AssetGuid,
    pub base: Option<&'a TileAssetRef>,
    pub matched: Option<RuleTileMatch>,
    pub state: Option<&'a TileAssetState>,
    pub status: TileCellStatus,
    pub override_slot: Option<&'a RuleTileOverride>,
}

impl<'a> ResolvedTileCell<'a> {
    pub fn sample(&self) -> Option<&'a ReadyTile> {
        match self.state? {
            TileAssetState::Ready(tile) => Some(tile),
            TileAssetState::Missing { .. } => None,
        }
    }

    pub fn base_sprite(&self) -> Option<SpriteKey> { self.matched.map(|matched| matched.sprite) }

    pub fn sprite(&self) -> Option<SpriteKey> { self.sample().map(|sample| sample.sprite) }

    pub fn sampling(&self) -> Option<&SpriteSampling> { self.sample().map(|sample| &sample.sampling) }

    pub fn reason(&self) -> Option<&str> {
        let fault = if self.status == TileCellStatus::OverrideFallback { self.override_slot?.output() } else { self.state };
        match fault {
            Some(TileAssetState::Missing { reason, .. }) => Some(reason),
            _ => match self.sampling()? { SpriteSampling::SourceFallback { reason, .. } => Some(reason), _ => None },
        }
    }

    pub fn transform(&self) -> QuadTransform2D { self.matched.map_or(QuadTransform2D::Identity, |matched| matched.transform) }

    /// Invalid RuleTile outputs produce an empty collision cell.
    pub fn rule_collision(&self) -> Option<TileCollision> {
        self.matched.map(|matched| if self.sample().is_some() { matched.collision } else { TileCollision::None })
            .or_else(|| matches!(self.status, TileCellStatus::MissingBase | TileCellStatus::InvalidVariant).then_some(TileCollision::None))
    }
}

#[derive(Default)]
pub struct RuleSpriteValidation {
    decoded: BTreeMap<AssetGuid, Result<(), String>>,
}

pub struct CheckedVariantSprite<'a> {
    pub rule_id: Option<u32>,
    pub is_override: bool,
    pub sprite: ResolvedTileSprite<'a>,
}

impl RuleSpriteValidation {
    /// Validate authored slicing and image payload once per source, independently of atlas residency.
    pub fn validate(&mut self, output: RuleTileSpriteRef<'_>, sprites: &SpriteAssetIndex) -> Result<(), String> {
        self.resolve(output, sprites).map(|_| ())
    }

    /// Includes every enabled base output and every active override, in that order.
    pub fn validate_variant<'a>(&'a mut self, tile: ResolvedRuleTileVariant<'a>, sprites: &'a SpriteAssetIndex) -> impl Iterator<Item = Result<CheckedVariantSprite<'a>, String>> + 'a {
        let base = tile.base.source.asset.sprite_dependencies().map(|output| (false, output));
        let overrides = tile.source.asset.active_overrides(&tile.base.source.asset).map(|output| (true, output));
        base.chain(overrides).map(move |(is_override, output)| {
            let sprite = self.resolve(output, sprites).map_err(|reason| {
                let variant = (tile.source.meta.guid, tile.source.relative.as_str());
                let base = (tile.base.source.meta.guid, tile.base.source.relative.as_str());
                variant_output_diagnostic(variant, base, is_override, output, &reason)
            })?;
            Ok(CheckedVariantSprite { rule_id: output.rule_id, is_override, sprite })
        })
    }

    fn resolve<'s>(&mut self, output: RuleTileSpriteRef<'_>, sprites: &'s SpriteAssetIndex) -> Result<ResolvedTileSprite<'s>, String> {
        let sprite = output.resolve(sprites).map_err(|error| error.to_string())?;
        self.decoded.entry(sprite.key.guid).or_insert_with(|| {
            let image = std::fs::read(&sprite.source.path).map_err(|error| format!("Sprite {}: {error}", sprite.source.relative))?;
            me_asset::decode_source_image(&sprite.source.path, &image).map(|_| ()).map_err(|error| format!("Sprite {}: {error}", sprite.source.relative))
        }).as_ref().map_err(Clone::clone)?;
        Ok(sprite)
    }
}

fn variant_output_diagnostic(variant: (AssetGuid, &str), base: (AssetGuid, &str), is_override: bool, output: RuleTileSpriteRef<'_>, reason: &str) -> String {
    let kind = if is_override { "override" } else { "base" };
    let slot = output.rule_id.map_or_else(|| "default Sprite".to_owned(), |id| format!("rule ID {id}"));
    format!("RuleTileVariant {} ({:?}) → base {} ({:?}) {slot} {kind} → Sprite {} #{} ({:?}): {reason}",
        variant.0, variant.1, base.0, base.1, output.sprite.guid, output.sprite.slice_id, output.sprite_path)
}
