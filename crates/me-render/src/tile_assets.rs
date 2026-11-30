//! Shared Tile asset status, strict startup validation, and Editor refresh tracking.

use crate::SceneRenderer;
use crate::sprite_assets::{FileStamp, SpriteAssets, SpriteReference, SpriteSampling, file_stamp};
use crate::sprite_pass::SpriteTexture;
use crate::tilemap::{TileAssetRef, TileUse};
use me_asset::{AssetMeta, SpriteKey, TileAssetIndex};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Combine the two linear authoring colors and encode RGB for the shared Quad input.
pub fn tile_tint(layer: [f32; 4], asset: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = std::array::from_fn(|i| layer[i] * asset[i]);
    let [r, g, b] = [r, g, b].map(|linear| {
        if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 }
    });
    [r, g, b, a]
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct TileGpuBinding {
    pub slot: u16,
    pub binding_page: usize,
    /// Changes when the residency at this slot is uploaded or replaced.
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadyTile {
    pub tile_path: String,
    pub sprite: SpriteKey,
    pub texture: SpriteTexture,
    pub tint: [f32; 4],
    pub sampling: SpriteSampling,
    pub gpu: TileGpuBinding,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TileAssetState {
    Ready(Arc<ReadyTile>),
    Missing { sprite: Option<SpriteKey>, reason: String },
}

impl TileAssetState {
    fn sample(&self) -> Option<Arc<ReadyTile>> {
        match self {
            Self::Ready(tile) => Some(Arc::clone(tile)),
            Self::Missing { .. } => None,
        }
    }
}

#[derive(Default)]
pub struct TileAssets {
    index: Option<Result<TileAssetIndex, String>>,
    entries: BTreeMap<TileAssetRef, TileEntry>,
    diagnostics: HashSet<String>,
    dirty: bool,
}

struct TileEntry {
    state: TileAssetState,
    tile_path: Option<PathBuf>,
    sprite_path: Option<PathBuf>,
    watched: Vec<(PathBuf, Option<FileStamp>)>,
}

impl TileAssets {
    pub fn state(&self, reference: &TileAssetRef) -> Option<&TileAssetState> {
        self.entries.get(reference).map(|entry| &entry.state)
    }

    pub fn files_changed(&self) -> bool {
        self.entries.values().any(|entry| entry.watched.iter().any(|(path, stamp)| file_stamp(path) != *stamp))
    }

    pub fn invalidate(&mut self) {
        self.index = None;
        self.dirty = true;
    }

    /// Resolve occupied references once per asset change. Returns newly active Console messages.
    pub fn sync(&mut self, project: &Path, renderer: &mut SceneRenderer, sprites: &mut Result<SpriteAssets, String>, used: &BTreeMap<TileAssetRef, TileUse>) -> Vec<String> {
        if !self.dirty && used.len() == self.entries.len() && used.keys().all(|reference| self.entries.contains_key(reference)) {
            return Vec::new();
        }
        self.entries.retain(|reference, _| {
            let retained = used.contains_key(reference);
            if !retained { renderer.frame_2d.tilemaps.set_sample(reference, None); }
            retained
        });
        if !used.is_empty() {
            // A newly painted reference can follow asset creation outside the previous snapshot.
            if used.keys().any(|reference| !self.entries.contains_key(reference)) {
                self.index = None;
            }
            let index = self.index.get_or_insert_with(|| TileAssetIndex::scan(project).map_err(|error| error.to_string()));
            for reference in used.keys() {
                if !self.dirty && self.entries.contains_key(reference) { continue; }
                let previous = self.entries.get(reference);
                let entry = load_tile(project, renderer, index, sprites, reference, previous);
                renderer.frame_2d.tilemaps.set_sample(reference, entry.state.sample());
                if let TileAssetState::Ready(tile) = &entry.state
                    && previous.is_none_or(|old| old.state != entry.state)
                {
                    report_binding(reference, tile);
                }
                self.entries.insert(reference.clone(), entry);
            }
        }
        self.dirty = false;
        let mut diagnostics = HashSet::new();
        let mut messages = Vec::new();
        for (reference, entry) in &self.entries {
            if let Some(message) = diagnostic(reference, &entry.state)
                && diagnostics.insert(message.clone()) && !self.diagnostics.contains(&message)
            {
                tracing::warn!("{message}");
                messages.push(message);
            }
        }
        self.diagnostics = diagnostics;
        messages
    }

    pub fn preflight(&self, used: &BTreeMap<TileAssetRef, TileUse>) -> Result<(), String> {
        let failures: Vec<_> = used.iter().filter_map(|(reference, location)| {
            let error = match self.state(reference) {
                Some(TileAssetState::Ready(_)) => return None,
                Some(state) => diagnostic(reference, state).expect("missing Tile diagnostic"),
                None => format!("Tile {} ({:?}) was not resolved", reference.0, reference.1),
            };
            Some(format!("{error} (layer {:?}, cell ({},{}))", location.layer, location.cell.x, location.cell.y))
        }).collect();
        if failures.is_empty() { Ok(()) } else { Err(format!("Tilemap preflight failed:\n{}", failures.join("\n"))) }
    }
}

fn load_tile(project: &Path, renderer: &mut SceneRenderer, index: &Result<TileAssetIndex, String>, sprites: &mut Result<SpriteAssets, String>,
    (guid, hint): &TileAssetRef, previous: Option<&TileEntry>) -> TileEntry
{
    let mut tile_path = previous.and_then(|entry| entry.tile_path.clone());
    let mut sprite_path = previous.and_then(|entry| entry.sprite_path.clone());
    let mut sprite_hint = None;
    let mut sprite = None;
    let resolved = (|| {
        let tile = index.as_ref().map_err(Clone::clone)?.resolve(*guid, hint).map_err(|error| error.to_string())?;
        tile_path = Some(tile.source.path.clone());
        let asset = &tile.source.asset;
        sprite = Some(asset.sprite_key());
        sprite_hint = project_hint(project, &asset.sprite_path);
        let reference = SpriteReference { guid: Some(asset.sprite_guid), path: asset.sprite_path.clone(), slice_id: asset.sprite_slice_id };
        let sprites = sprites.as_mut().map_err(|error| error.clone())?;
        if let Some(path) = sprites.source_path(&reference) { sprite_path = Some(path.to_owned()); }
        sprites.validate_tile_sprite(asset)?;
        let (loaded, sampling) = sprites.resolve_with_sampling(renderer, &reference)?;
        let slot = loaded.texture.texture;
        let binding_page = renderer.frame_2d.textures.as_ref().expect("loaded Sprite texture table").binding_page(slot);
        let gpu = TileGpuBinding { slot, binding_page, generation: renderer.frame_2d.sprite_slot_generations[&slot] };
        Ok(ReadyTile { tile_path: tile.source.relative.clone(), sprite: loaded.key, texture: loaded.texture, tint: asset.tint, sampling, gpu })
    })();
    let state = match resolved {
        Ok(tile) => TileAssetState::Ready(Arc::new(tile)),
        Err(reason) => TileAssetState::Missing { sprite, reason },
    };
    let watched = project_hint(project, hint).into_iter().chain(tile_path.iter().cloned()).chain(sprite_hint).chain(sprite_path.iter().cloned())
        .flat_map(|path| [AssetMeta::sidecar_path(&path), path]).map(|path| {
            let stamp = file_stamp(&path);
            (path, stamp)
        }).collect();
    TileEntry { state, tile_path, sprite_path, watched }
}

fn project_hint(project: &Path, path: &str) -> Option<PathBuf> {
    let normalized = path.replace('\\', "/");
    let path = Path::new(&normalized);
    (path.starts_with("assets") && path.components().all(|part| matches!(part, std::path::Component::Normal(_)))).then(|| project.join(path))
}

fn diagnostic((guid, hint): &TileAssetRef, state: &TileAssetState) -> Option<String> {
    match state {
        TileAssetState::Missing { sprite, reason } => {
            let source = sprite.map_or_else(String::new, |key| format!(" → Sprite {} #{}", key.guid, key.slice_id));
            Some(format!("Tile {guid} ({hint:?}){source}: {reason}"))
        }
        TileAssetState::Ready(tile) => match &tile.sampling {
            SpriteSampling::SourceFallback { path, atlas, reason } => Some(format!(
                "Tile {guid} ({:?}) → Sprite {} #{}: Source Sprite fallback ({path:?}) from atlas {} generation {} page {}: {reason}",
                tile.tile_path, tile.sprite.guid, tile.sprite.slice_id, atlas.guid, atlas.generation, atlas.page,
            )),
            _ if !hint.is_empty() && hint.replace('\\', "/") != tile.tile_path => {
                Some(format!("Tile {guid} moved from {hint:?} to {:?}", tile.tile_path))
            }
            _ => None,
        },
    }
}

fn report_binding((guid, _): &TileAssetRef, tile: &ReadyTile) {
    let sampling = match &tile.sampling {
        SpriteSampling::Source { .. } => "source",
        SpriteSampling::Atlas(_) => "atlas",
        SpriteSampling::SourceFallback { .. } => "source-fallback",
    };
    tracing::info!(tile_guid = %guid, tile_path = %tile.tile_path, source_guid = %tile.sprite.guid, slice = tile.sprite.slice_id, sampling,
        origin = ?tile.sampling, gpu_slot = tile.gpu.slot, gpu_binding_page = tile.gpu.binding_page, gpu_binding_generation = tile.gpu.generation, "Tilemap sampled Sprite");
}

#[cfg(test)]
mod tests;
