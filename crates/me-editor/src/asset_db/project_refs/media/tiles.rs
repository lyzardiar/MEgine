use super::reference;
use crate::rule_tile_diagnostics::DIRECTIONS;
use me_asset::{NeighborCondition, RuleTileAsset, RuleTileVariantAsset, TileAsset};
use me_base::AssetGuid;
use std::collections::BTreeSet;

pub(super) fn tile(tile: TileAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if tile.version != 1 { return Err(format!("Unsupported Tile version {}", tile.version)); }
    let frame_count = tile.animation.as_ref().map_or(0, |animation| animation.frames.len());
    let mut seen = BTreeSet::new();
    for index in std::iter::once(None).chain((0..frame_count).map(Some)) {
        let Some(sprite) = tile.sprite_reference(index) else { continue };
        let identity = (sprite.sprite.guid, sprite.sprite.slice_id, sprite.sprite_path);
        if !seen.insert(identity) { continue; }
        let label = index.map_or_else(|| "Tile Sprite".into(), |index| format!("Tile animation frame {}", index + 1));
        reference(emit, &label, Some(sprite.sprite.guid), sprite.sprite_path, sprite.sprite.slice_id);
    }
    tile.validate().map_err(|error| error.to_string())
}

pub(super) fn rule_tile(tile: RuleTileAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if tile.version != 1 { return Err(format!("Unsupported Rule Tile version {}", tile.version)); }
    reference(emit, "Default Sprite", Some(tile.default_sprite_guid), &tile.default_sprite_path, tile.default_sprite_slice_id);
    for (index, rule) in tile.rules.iter().enumerate() {
        if let Some(sprite) = tile.sprite_reference(Some(index))
            && (rule.sprite_guid.is_some() || sprite.sprite.slice_id != tile.default_sprite_slice_id)
        {
            reference(emit, &format!("Rule {} Sprite", rule.id), Some(sprite.sprite.guid), sprite.sprite_path, sprite.sprite.slice_id);
        }
        for (direction, neighbor) in DIRECTIONS.into_iter().zip(&rule.neighbors) {
            if let NeighborCondition::Specific { guid, path } = neighbor {
                reference(emit, &format!("Rule {} {direction} neighbor", rule.id), Some(*guid), path, 0);
            }
        }
    }
    tile.validate().map_err(|error| error.to_string())
}

pub(super) fn variant(tile: RuleTileVariantAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if tile.version != 1 { return Err(format!("Unsupported Rule Tile Variant version {}", tile.version)); }
    reference(emit, "Base Rule Tile", Some(tile.base.guid), &tile.base.path, 0);
    if let Some(sprite) = &tile.default_override {
        reference(emit, "Default Sprite override", Some(sprite.guid), &sprite.path, sprite.slice_id);
    }
    for entry in &tile.rule_overrides {
        let sprite = &entry.sprite;
        reference(emit, &format!("Rule {} Sprite override", entry.rule_id), Some(sprite.guid), &sprite.path, sprite.slice_id);
    }
    tile.validate().map_err(|error| error.to_string())
}
