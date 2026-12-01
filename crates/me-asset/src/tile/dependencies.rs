//! Tile Sprite dependencies and per-frame degradation diagnostics.

use super::{ResolvedTileSprite, TileAssetIndex, TileSource, diagnostic, invalid, resolve_sprite};
use crate::{AssetError, ImporterKind, SpriteAssetIndex, SpriteAssetSource, SpriteKey};
use me_base::AssetGuid;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TileSpriteRef<'a> {
    pub frame_index: Option<usize>,
    pub sprite: SpriteKey,
    pub sprite_path: &'a str,
}

impl TileSpriteRef<'_> {
    pub fn resolve<'a>(self, sprites: &'a SpriteAssetIndex) -> Result<ResolvedTileSprite<'a>, AssetError> {
        resolve_sprite(sprites, self.sprite, self.sprite_path, SpriteAssetSource::dimensions)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TileSpriteDependency {
    pub tile_guid: AssetGuid,
    pub tile_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_index: Option<usize>,
    pub sprite: SpriteKey,
    pub sprite_path: String,
    pub stale_sprite_path_hint: bool,
}

/// A broken frame retains its index so callers can report and repair individual rows.
#[derive(Clone, Debug, Serialize)]
pub struct TileAnimationFrameWarning {
    pub tile_guid: AssetGuid,
    pub tile_path: String,
    pub frame_index: usize,
    pub sprite: SpriteKey,
    pub sprite_path: String,
    pub reason: String,
}

impl std::fmt::Display for TileAnimationFrameWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TileAnimationFrameFallback: Tile {} (GUID {}) frame #{} -> Sprite {} #{} ({}): {}; using base Sprite",
            self.tile_path, self.tile_guid, self.frame_index, self.sprite.guid, self.sprite.slice_id, self.sprite_path, self.reason)
    }
}

#[derive(Debug, Default)]
pub struct TileSpriteDependencies {
    pub dependencies: Vec<TileSpriteDependency>,
    pub frame_warnings: Vec<TileAnimationFrameWarning>,
}

impl TileAssetIndex {
    pub fn validate_sprite_dependencies(&self, sprites: &SpriteAssetIndex) -> Result<Vec<TileSpriteDependency>, AssetError> {
        Ok(self.check_sprite_dependencies(sprites)?.dependencies)
    }

    /// Check every Tile in path order. Invalid bases are fatal, invalid frames are reported individually.
    pub fn check_sprite_dependencies(&self, sprites: &SpriteAssetIndex) -> Result<TileSpriteDependencies, AssetError> {
        self.check_sprite_dependencies_with(sprites, |source| source.dimensions())
    }

    /// Use an importer-provided image check when full source decoding is already available.
    pub fn check_sprite_dependencies_with(&self, sprites: &SpriteAssetIndex, mut dimensions: impl FnMut(&SpriteAssetSource) -> Result<[u32; 2], AssetError>) -> Result<TileSpriteDependencies, AssetError> {
        let mut report = TileSpriteDependencies::default();
        let mut errors = Vec::new();
        let mut sizes = BTreeMap::new();
        for (relative, entry) in &self.entries {
            if entry.importer != ImporterKind::Tile { continue; }
            let tile = match self.entry_source(relative, entry) {
                Ok(TileSource::Static(tile)) => tile,
                Ok(TileSource::Rule(_)) => unreachable!("Tile entry"),
                Err(error) => { errors.push(diagnostic(&error)); continue; }
            };
            let mut seen = BTreeSet::new();
            for reference in tile.asset.sprite_references() {
                let resolved = resolve_sprite(sprites, reference.sprite, reference.sprite_path, |source| {
                    let size = sizes.entry(source.meta.guid).or_insert_with(|| dimensions(source).map_err(|error| error.to_string()));
                    size.as_ref().copied().map_err(|reason| invalid(reason.clone()))
                });
                match resolved {
                    Ok(sprite) if seen.insert(sprite.key) => report.dependencies.push(TileSpriteDependency {
                        tile_guid: tile.meta.guid, tile_path: relative.clone(), frame_index: reference.frame_index,
                        sprite: sprite.key, sprite_path: sprite.source.relative.clone(), stale_sprite_path_hint: sprite.stale_path_hint,
                    }),
                    Ok(_) => {}
                    Err(error) => {
                        let reason = diagnostic(&error);
                        if let Some(frame_index) = reference.frame_index {
                            report.frame_warnings.push(TileAnimationFrameWarning {
                                tile_guid: tile.meta.guid, tile_path: relative.clone(), frame_index,
                                sprite: reference.sprite, sprite_path: reference.sprite_path.to_owned(), reason,
                            });
                        } else {
                            errors.push(format!("Tile {relative} (GUID {}) -> {reason}", tile.meta.guid));
                            break;
                        }
                    }
                }
            }
        }
        if errors.is_empty() { Ok(report) } else { Err(invalid(errors.join("; "))) }
    }
}
