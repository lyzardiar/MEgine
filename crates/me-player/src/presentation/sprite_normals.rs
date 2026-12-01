//! Startup residency and diagnostics for optional Sprite normal dependencies.

use me_asset::SpriteKey;
use me_render::SceneRenderer;
use me_render::sprite_assets::{SpriteAssets, SpriteSampling};
use me_render::tile_assets::{TileAssetState, TileAssets};
use me_render::tilemap::TileAssetRef;
use std::collections::BTreeSet;

pub(super) fn add_tile_keys(keys: &mut BTreeSet<SpriteKey>, tiles: &TileAssets, reference: &TileAssetRef) {
    let states = tiles.rule_state(reference).map(|rule| rule.outputs.values());
    for state in states.into_iter().flatten().chain(tiles.state(reference)) {
        if let TileAssetState::Ready(tile) = state { keys.insert(tile.sprite); }
    }
}

pub(super) fn preflight(renderer: &mut SceneRenderer, assets: &mut SpriteAssets, keys: BTreeSet<SpriteKey>) {
    let mut fallback_pages = BTreeSet::new();
    for key in keys {
        // The shared resolver owns loaded textures, flat fallback and diagnostic deduplication.
        if let Some((_, SpriteSampling::SourceFallback { path, atlas, reason })) = assets.resolve_normal(renderer, key)
            && fallback_pages.insert((atlas.guid, atlas.page))
        {
            tracing::info!(albedo_guid = %key.guid, slice_id = key.slice_id, %path, atlas = %atlas.guid, page = atlas.page, %reason,
                "Sprite normal SourceFallback: resolved linear source texture");
        }
    }
}
