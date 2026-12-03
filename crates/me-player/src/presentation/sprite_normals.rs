//! Startup residency for optional Sprite normal dependencies.

use me_asset::SpriteKey;
use me_render::SceneRenderer;
use me_render::sprite_assets::{SpriteAssets, SpriteSampling};
use me_render::tile_assets::{TileAssetState, TileAssets};
use me_render::tilemap::TileAssetRef;
use std::collections::BTreeSet;

pub(super) fn add_tile_keys(keys: &mut BTreeSet<SpriteKey>, tiles: &TileAssets, reference: &TileAssetRef) {
    let rule = tiles.rule_state(reference);
    let states = rule.into_iter().flat_map(|rule| rule.output_slots().map(|(_, _, state)| state))
        .chain(tiles.state(reference).filter(|_| rule.is_none()));
    for state in states {
        if let TileAssetState::Ready(tile) = state { keys.insert(tile.sprite); }
    }
}

pub(super) fn preflight(renderer: &mut SceneRenderer, assets: &mut SpriteAssets, keys: BTreeSet<SpriteKey>) {
    let mut fallback_pages = BTreeSet::new();
    for key in keys {
        if let Some(SpriteSampling::SourceFallback { path, atlas, reason }) = assets.bind_world_normal(renderer, key)
            && fallback_pages.insert((atlas.guid, atlas.page)) {
            tracing::info!(albedo_guid = %key.guid, slice_id = key.slice_id, %path, atlas = %atlas.guid, page = atlas.page, %reason,
                "Sprite normal SourceFallback: resolved linear source texture");
        }
    }
}
