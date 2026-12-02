//! Shared Tile asset status, strict startup validation, and Editor refresh tracking.

mod animation;
mod rule_tile;

pub(crate) use animation::ReadyTileAnimation;
pub use rule_tile::{ResolvedTileCell, RuleSpriteValidation, RuleTileGroups, RuleTileState, match_rule_tile};

use crate::SceneRenderer;
use crate::sprite_assets::{FileStamp, SpriteAssets, SpriteReference, SpriteSampling, file_stamp};
use crate::sprite_pass::SpriteTexture;
use crate::tilemap::{TileAssetRef, TileUse};
use me_asset::{AssetMeta, ResolvedTileAsset, SpriteKey, TileAssetIndex};
use me_base::AssetGuid;
use me_ecs::tilemap::{CellCoord, TileRef};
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
    pub normal: Option<(SpriteTexture, f32)>,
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
    groups: RuleTileGroups,
    diagnostics: HashSet<TileDiagnostic>,
    dirty: bool,
}

struct TileEntry {
    state: TileAssetState,
    animation: Option<Arc<ReadyTileAnimation>>,
    rule: Option<Arc<RuleTileState>>,
    tile_path: Option<PathBuf>,
    watched: Vec<(PathBuf, Option<FileStamp>)>,
}

impl TileAssets {
    pub fn state(&self, reference: &TileAssetRef) -> Option<&TileAssetState> {
        self.entries.get(reference).map(|entry| &entry.state)
    }

    pub fn rule_state(&self, reference: &TileAssetRef) -> Option<&RuleTileState> {
        self.entries.get(reference)?.rule.as_deref()
    }

    /// Resolve from the caller's real or virtual Tilemap, including cross-chunk neighbors.
    pub fn resolve_cell<'a, 'tile>(&'a self, cell: CellCoord, tile_at: impl Fn(CellCoord) -> Option<&'tile TileRef>) -> Option<ResolvedTileCell<'a>> {
        let tile = tile_at(cell)?;
        let reference = (tile.tile_guid, tile.tile_path.clone());
        let entry = self.entries.get(&reference);
        if let Some(rule) = entry.and_then(|entry| entry.rule.as_deref()) {
            return Some(rule.resolve(tile, cell, |cell| tile_at(cell).map(|tile| tile.tile_guid), &self.groups));
        }
        Some(ResolvedTileCell { matched: None, state: entry.map(|entry| &entry.state) })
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
            if !retained {
                renderer.frame_2d.tilemaps.set_sample(reference, None);
                renderer.frame_2d.tilemaps.set_animation(reference, None);
                renderer.frame_2d.tilemaps.set_rule(reference, None);
            }
            retained
        });
        if !used.is_empty() {
            // A newly painted reference can follow asset creation outside the previous snapshot.
            if used.keys().any(|reference| !self.entries.contains_key(reference)) {
                self.index = None;
            }
            let reloaded = self.index.is_none();
            let index = self.index.get_or_insert_with(|| TileAssetIndex::scan(project).map_err(|error| error.to_string()));
            self.groups = index.as_ref().ok().into_iter().flat_map(TileAssetIndex::iter_rule_tiles)
                .filter(|source| !source.asset.match_group().is_empty())
                .map(|source| (source.meta.guid, source.asset.match_group().to_owned())).collect();
            renderer.frame_2d.tilemaps.set_groups(&self.groups);
            for reference in used.keys() {
                if !self.dirty && !reloaded && self.entries.contains_key(reference) { continue; }
                let previous = self.entries.get(reference);
                let entry = load_tile(project, renderer, index, sprites, reference, previous);
                renderer.frame_2d.tilemaps.set_sample(reference, entry.rule.is_none().then(|| entry.state.sample()).flatten());
                renderer.frame_2d.tilemaps.set_animation(reference, entry.animation.clone());
                renderer.frame_2d.tilemaps.set_rule(reference, entry.rule.clone());
                if let TileAssetState::Ready(tile) = &entry.state
                    && entry.rule.is_none() && previous.is_none_or(|old| old.state != entry.state)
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
            for frame in entry.animation.iter().flat_map(|animation| &animation.frames) {
                if let TileAssetState::Ready(tile) = &frame.state
                    && let Some((key, message)) = binding_diagnostic(reference, tile)
                    && diagnostics.insert(key.clone()) && !self.diagnostics.contains(&key) { messages.push(message); }
            }
            if let Some(rule) = &entry.rule {
                for state in rule.outputs.values() {
                    if let TileAssetState::Ready(tile) = state
                        && let Some((key, message)) = binding_diagnostic(reference, tile)
                        && diagnostics.insert(key.clone()) && !self.diagnostics.contains(&key)
                    {
                        messages.push(message);
                    }
                }
            } else if let Some(message) = diagnostic(reference, &entry.state) {
                let key = match &entry.state {
                    TileAssetState::Missing { sprite: None, .. } => TileDiagnostic::Asset(reference.0),
                    TileAssetState::Missing { sprite: Some(_), .. } => TileDiagnostic::Other(message.clone()),
                    TileAssetState::Ready(tile) => binding_diagnostic(reference, tile).map_or_else(|| TileDiagnostic::Other(message.clone()), |(key, _)| key),
                };
                if diagnostics.insert(key.clone()) && !self.diagnostics.contains(&key) {
                    if !matches!(key, TileDiagnostic::Fallback(..)) { tracing::warn!("{message}"); }
                    messages.push(message);
                }
            }
        }
        self.diagnostics = diagnostics;
        messages
    }

    pub fn preflight(&self, used: &BTreeMap<TileAssetRef, TileUse>) -> Result<(), String> {
        let mut failures = Vec::new();
        for (reference, location) in used {
            let suffix = format!(" (layer {:?}, cell ({},{}))", location.layer, location.cell.x, location.cell.y);
            if let Some(rule) = self.rule_state(reference) {
                for (rule_id, state) in &rule.outputs {
                    if let TileAssetState::Missing { sprite: Some(sprite), reason } = state {
                        failures.push(rule_output_diagnostic(reference, *rule_id, *sprite, reason) + &suffix);
                    }
                }
            } else {
                match self.state(reference) {
                    Some(TileAssetState::Ready(_)) => {}
                    Some(state) => failures.push(diagnostic(reference, state).expect("missing Tile diagnostic") + &suffix),
                    None => failures.push(format!("Tile {} ({:?}) was not resolved{suffix}", reference.0, reference.1)),
                }
            }
        }
        if failures.is_empty() { Ok(()) } else { Err(format!("Tilemap preflight failed:\n{}", failures.join("\n"))) }
    }
}

fn load_tile(project: &Path, renderer: &mut SceneRenderer, index: &Result<TileAssetIndex, String>, sprites: &mut Result<SpriteAssets, String>,
    (guid, hint): &TileAssetRef, previous: Option<&TileEntry>) -> TileEntry
{
    let mut tile_path = previous.and_then(|entry| entry.tile_path.clone());
    let mut paths: HashSet<_> = project_hint(project, hint).into_iter().collect();
    let mut animation = None;
    let (state, rule) = match index.as_ref().map_err(Clone::clone).and_then(|index| index.resolve_tile(*guid, hint).map_err(|error| error.to_string())) {
        Ok(ResolvedTileAsset::Static(tile)) => {
            tile_path = Some(tile.source.path.clone());
            let asset = &tile.source.asset;
            let state = load_output(project, renderer, sprites, &tile.source.relative, asset.sprite_key(), &asset.sprite_path, (asset.tint, asset.normal_scale), &mut paths);
            if matches!(state, TileAssetState::Ready(_)) {
                animation = ReadyTileAnimation::load(project, renderer, sprites, &tile.source.relative, asset, &mut paths);
            }
            (state, None)
        }
        Ok(ResolvedTileAsset::Rule(tile)) => {
            tile_path = Some(tile.source.path.clone());
            let asset = &tile.source.asset;
            let outputs: BTreeMap<_, _> = asset.sprite_dependencies().map(|output| {
                let state = load_output(project, renderer, sprites, &tile.source.relative, output.sprite, output.sprite_path, (asset.tint, 1.0), &mut paths);
                (output.rule_id, state)
            }).collect();
            (outputs[&None].clone(), Some(Arc::new(RuleTileState { asset: asset.clone(), outputs })))
        }
        Ok(ResolvedTileAsset::Variant(tile)) => {
            tile_path = Some(tile.source.path.clone());
            paths.insert(tile.base.source.path.clone());
            let reason = format!("RuleTileVariant {} requires runtime variant resolution", tile.source.relative);
            (TileAssetState::Missing { sprite: None, reason }, None)
        }
        Err(reason) => (TileAssetState::Missing { sprite: None, reason }, None),
    };
    paths.extend(tile_path.iter().cloned());
    // Preserve the last known source paths across a temporary failure, including moved sources.
    let unresolved = rule.as_ref().map_or(matches!(state, TileAssetState::Missing { .. }), |rule| rule.outputs.values().any(|output| matches!(output, TileAssetState::Missing { .. })))
        || animation.as_ref().is_some_and(|anim| anim.frames.iter().any(|frame| matches!(frame.state, TileAssetState::Missing { .. })));
    if unresolved && let Some(previous) = previous {
        paths.extend(previous.watched.iter().filter(|(path, _)| path.extension().is_none_or(|ext| ext != "meta")).map(|(path, _)| path.clone()));
    }
    let watched = paths.into_iter().flat_map(|path| [AssetMeta::sidecar_path(&path), path]).map(|path| {
        let stamp = file_stamp(&path);
        (path, stamp)
    }).collect();
    TileEntry { state, animation, rule, tile_path, watched }
}

fn load_output(project: &Path, renderer: &mut SceneRenderer, sprites: &mut Result<SpriteAssets, String>, tile_path: &str,
    sprite: SpriteKey, path: &str, (tint, normal_scale): ([f32; 4], f32), watched: &mut HashSet<PathBuf>) -> TileAssetState
{
    watched.extend(project_hint(project, path));
    let reference = SpriteReference { guid: Some(sprite.guid), path: path.to_owned(), slice_id: sprite.slice_id };
    let resolved = (|| {
        let sprites = sprites.as_mut().map_err(|error| error.clone())?;
        if let Some(path) = sprites.source_path(&reference) { watched.insert(path.to_owned()); }
        let (loaded, sampling) = sprites.resolve_with_sampling(renderer, &reference)?;
        sprites.take_tile_fallback(&sampling);
        let scale = me_asset::effective_sprite_normal_scale(normal_scale).0;
        let normal = if scale > 0.0 { sprites.resolve_normal(renderer, loaded.key).map(|(sample, _)| (sample, scale)) } else { None };
        let slot = loaded.texture.texture;
        let binding_page = renderer.frame_2d.textures.as_ref().expect("loaded Sprite texture table").binding_page(slot);
        let gpu = TileGpuBinding { slot, binding_page, generation: renderer.frame_2d.sprite_slot_generations[&slot] };
        Ok(ReadyTile { tile_path: tile_path.to_owned(), sprite: loaded.key, texture: loaded.texture, normal, tint, sampling, gpu })
    })();
    match resolved {
        Ok(tile) => TileAssetState::Ready(Arc::new(tile)),
        Err(reason) => TileAssetState::Missing { sprite: Some(sprite), reason },
    }
}

fn project_hint(project: &Path, path: &str) -> Option<PathBuf> {
    let normalized = path.replace('\\', "/");
    let path = Path::new(&normalized);
    (path.starts_with("assets") && path.components().all(|part| matches!(part, std::path::Component::Normal(_)))).then(|| project.join(path))
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum TileDiagnostic {
    Asset(AssetGuid),
    Fallback(AssetGuid, String, u32),
    Other(String),
}

pub fn rule_output_diagnostic((guid, path): &TileAssetRef, rule_id: Option<u32>, sprite: SpriteKey, reason: &str) -> String {
    let rule = rule_id.map_or_else(|| "default Sprite".to_owned(), |id| format!("rule ID {id}"));
    format!("RuleTile {guid} ({path:?}) {rule} → Sprite {} #{}: {reason}", sprite.guid, sprite.slice_id)
}

fn binding_diagnostic(reference: &TileAssetRef, tile: &ReadyTile) -> Option<(TileDiagnostic, String)> {
    let SpriteSampling::SourceFallback { path, atlas, reason } = &tile.sampling else { return None };
    let (guid, _) = reference;
    let key = TileDiagnostic::Fallback(atlas.guid, atlas.generation.clone(), atlas.page);
    let message = format!("Tile {guid} ({:?}) → Sprite {} #{}: Source Sprite fallback ({path:?}) from atlas {} generation {} page {}: {reason}",
        tile.tile_path, tile.sprite.guid, tile.sprite.slice_id, atlas.guid, atlas.generation, atlas.page);
    Some((key, message))
}

fn diagnostic((guid, hint): &TileAssetRef, state: &TileAssetState) -> Option<String> {
    match state {
        TileAssetState::Missing { sprite, reason } => {
            let source = sprite.map_or_else(String::new, |key| format!(" → Sprite {} #{}", key.guid, key.slice_id));
            let kind = if me_asset::RuleTileAsset::is_asset_path(Path::new(hint)) { "RuleTile" } else { "Tile" };
            Some(format!("{kind} {guid} ({hint:?}){source}: {reason}"))
        }
        TileAssetState::Ready(tile) => binding_diagnostic(&(*guid, hint.clone()), tile).map(|(_, message)| message).or_else(|| {
            (!hint.is_empty() && hint.replace('\\', "/") != tile.tile_path).then(|| format!("Tile {guid} moved from {hint:?} to {:?}", tile.tile_path))
        }),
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
