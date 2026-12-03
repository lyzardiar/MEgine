//! Resolve RuleTile variants reachable from packaged Tilemap cells.

use me_asset::{ResolvedTileAsset, SpriteAssetIndex, SpriteKey, TileAssetIndex};
use me_base::AssetGuid;
use me_render::tile_assets::RuleSpriteValidation;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize)]
pub struct RuleTileVariantDependency {
    pub variant_guid: AssetGuid,
    pub variant_path: String,
    pub base_guid: AssetGuid,
    pub base_path: String,
    pub sprites: Vec<RuleTileVariantSpriteDependency>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RuleTileVariantSpriteDependency {
    pub rule_id: Option<u32>,
    pub is_override: bool,
    pub sprite: SpriteKey,
    pub sprite_path: String,
}

pub(super) fn collect(tiles: &TileAssetIndex, sprites: &SpriteAssetIndex, used: &BTreeMap<(AssetGuid, String), String>)
    -> Result<(BTreeSet<AssetGuid>, Vec<RuleTileVariantDependency>), String>
{
    let mut validation = RuleSpriteValidation::default();
    let mut rules = BTreeSet::new();
    let mut variants = BTreeMap::new();
    for ((guid, hint), origin) in used {
        let tile = tiles.resolve_tile(*guid, hint).map_err(|error| format!("{origin}: Tile {guid} ({hint:?}): {error}"))?;
        match tile {
            ResolvedTileAsset::Static(_) => {}
            ResolvedTileAsset::Rule(tile) => { rules.insert(tile.source.meta.guid); }
            ResolvedTileAsset::Variant(tile) => {
                let variant_guid = tile.source.meta.guid;
                let entry = match variants.entry(variant_guid) {
                    std::collections::btree_map::Entry::Occupied(_) => continue,
                    std::collections::btree_map::Entry::Vacant(entry) => entry,
                };
                let mut dependencies = Vec::new();
                for output in validation.validate_variant(tile, sprites) {
                    let output = output.map_err(|error| format!("{origin}: {error}"))?;
                    dependencies.push(RuleTileVariantSpriteDependency { rule_id: output.rule_id, is_override: output.is_override,
                        sprite: output.sprite.key, sprite_path: output.sprite.source.relative.clone() });
                }
                entry.insert(RuleTileVariantDependency { variant_guid, variant_path: tile.source.relative.clone(),
                    base_guid: tile.base.source.meta.guid, base_path: tile.base.source.relative.clone(), sprites: dependencies });
            }
        }
    }
    Ok((rules, variants.into_values().collect()))
}
