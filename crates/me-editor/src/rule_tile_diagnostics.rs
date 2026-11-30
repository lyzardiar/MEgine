//! RuleTile Inspector source and atlas diagnostics.

use crate::state::EditorState;
use me_asset::{SpriteKey, RuleTileAsset};
use std::path::PathBuf;

pub(crate) const DIRECTIONS: [&str; 8] = ["NW", "N", "NE", "W", "E", "SW", "S", "SE"];

pub(crate) fn atlas_fallback(state: &EditorState, asset: &RuleTileAsset) -> Option<PathBuf> {
    crate::tile_palette::rule_atlas_fallback(state, asset.sprite_dependencies())
}

pub(crate) fn sprite_available(state: &EditorState, key: SpriteKey, path: &str) -> bool {
    crate::tile_palette::rule_sprite_available(state, key, path)
}
