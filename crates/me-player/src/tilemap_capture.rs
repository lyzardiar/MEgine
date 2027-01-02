//! Compact GPU-backed Tilemap asset receipts for the Player capture path.

use me_asset::{ProjectFileSnapshot, ResolvedTileAsset, SpriteAssetIndex, TileAssetIndex};
use me_ecs::World;
#[cfg(any(test, feature = "qa-harness"))]
use me_gpu::GpuDevice;
#[cfg(any(test, feature = "qa-harness"))]
use me_render::{CaptureStats, ExtractedScene, sprite_assets::SpriteSampling};
#[cfg(any(test, feature = "qa-harness"))]
use me_render::tile_assets::{TileAssetState, TileAssets};
use me_render::tile_assets::{RuleSpriteValidation, rule_output_diagnostic};
#[cfg(any(test, feature = "qa-harness"))]
use me_render::tilemap::{TileAssetRef, TileUse};
use me_render::tilemap::authored_tile_references;
use me_scene::SceneName;
#[cfg(any(test, feature = "qa-harness"))]
use std::collections::BTreeMap;
use std::path::Path;

/// Inspect every logical reference before creating a window, GPU or capture output.
pub(super) fn preflight(project: &Path, scene: &Path, world: &mut World) -> Result<(), String> {
    let used = authored_tile_references(world);
    if used.is_empty() { return Ok(()); }
    let (tiles, sprites) = match ProjectFileSnapshot::scan(project) {
        Ok(snapshot) => (
            Ok(TileAssetIndex::from_snapshot(&snapshot)),
            SpriteAssetIndex::from_snapshot(&snapshot).map_err(|error| error.to_string()),
        ),
        Err(error) => {
            let message = error.to_string();
            (Err(message.clone()), Err(message))
        }
    };
    let mut validation = RuleSpriteValidation::default();
    for (reference, location) in used {
        let (guid, hint) = &reference;
        let layer = world.get::<SceneName>(location.layer).map_or("<unnamed>", |name| name.0.as_str());
        let context = format!("Tilemap preflight failed for scene {} (layer {layer:?} {:?}, cell ({},{}))", scene.display(), location.layer, location.cell.x, location.cell.y);
        let resolved = tiles.as_ref().map_err(Clone::clone).and_then(|tiles| tiles.resolve_tile(*guid, hint).map_err(|error| error.to_string()))
            .map_err(|reason| format!("{context}: tile {guid} ({hint:?}): {reason}"))?;
        let sprites = sprites.as_ref().map_err(|reason| format!("{context}: tile {guid} ({hint:?}): {reason}"))?;
        match resolved {
            ResolvedTileAsset::Static(tile) => {
                tile.source.asset.resolve_sprite(sprites).map_err(|error| format!("{context}: Tile {guid} ({hint:?}): {error}"))?;
            }
            ResolvedTileAsset::Rule(tile) => {
                for output in tile.source.asset.sprite_dependencies() {
                    validation.validate(output, sprites).map_err(|reason| {
                        format!("{context}: {}", rule_output_diagnostic(&(*guid, tile.source.relative.clone()), output.rule_id, output.sprite, &reason))
                    })?;
                }
            }
            ResolvedTileAsset::Variant(tile) => {
                for output in validation.validate_variant(tile, sprites) {
                    output.map_err(|error| format!("{context}: {error}"))?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "qa-harness"))]
pub(super) fn report(tiles: &TileAssets, used: &BTreeMap<TileAssetRef, TileUse>) {
    let (mut source, mut atlas, mut fallback) = (0, 0, 0);
    for reference in used.keys() {
        let rule = tiles.rule_state(reference);
        let states = rule.into_iter().flat_map(|rule| rule.output_slots().map(|(_, _, state)| state))
            .chain(tiles.state(reference).filter(|_| rule.is_none()));
        for state in states {
            let TileAssetState::Ready(tile) = state else { continue };
            let mode = match &tile.sampling {
                SpriteSampling::Source { .. } => { source += 1; "source" }
                SpriteSampling::Atlas(_) => { atlas += 1; "atlas" }
                SpriteSampling::SourceFallback { .. } => { fallback += 1; "fallback" }
            };
            let origin = match &tile.sampling {
                SpriteSampling::Atlas(origin) | SpriteSampling::SourceFallback { atlas: origin, .. } =>
                    format!(" atlas={}/{} digest={} page={}", origin.guid, origin.generation, origin.content_key, origin.page),
                SpriteSampling::Source { .. } => String::new(),
            };
            println!("Tilemap Player sprite: guid={} slice={} mode={mode} binding={}/{} slot={} tile={}{}",
                tile.sprite.guid, tile.sprite.slice_id, tile.gpu.binding_page, tile.gpu.generation, tile.gpu.slot, reference.0, origin);
            if let SpriteSampling::SourceFallback { reason, .. } = &tile.sampling {
                println!("Tilemap Player fallback: tile={} reason={reason:?}", reference.0);
            }
        }
    }
    println!("Tilemap Player assets: source={source} atlas={atlas} fallback={fallback}");
}

#[cfg(any(test, feature = "qa-harness"))]
pub(super) fn report_adapter(scene: &ExtractedScene, gpu: &GpuDevice) {
    if scene.tilemaps.layers.is_empty() { return; }
    let adapter = gpu.adapter.get_info();
    println!("Tilemap Player GPU {} / {:?} (headless capture, scale=1.0)", adapter.name, adapter.backend);
}

#[cfg(any(test, feature = "qa-harness"))]
pub(super) fn report_frame(scene: &ExtractedScene, gpu: &GpuDevice, stats: &CaptureStats) {
    if scene.tilemaps.layers.is_empty() { return; }
    let tiles = stats.frame_2d.tilemap;
    let world = stats.frame_2d.world;
    println!("Tilemap submission: visible={} culled={} uploaded={} quads={} batches={} world_quads={} world_batches={}",
        tiles.visible_chunks, tiles.culled_chunks, tiles.uploaded_chunks, tiles.quads, tiles.batches, world.quads, world.batches);
    if let Ok(Some(layout)) = scene.pixel_perfect_layout([stats.width, stats.height], gpu.device.limits().max_texture_dimension_2d) {
        let [rw, rh] = layout.reference_resolution;
        let [vx, vy] = layout.offset;
        let [vw, vh] = layout.world_size;
        println!("Tilemap Player pixel viewport: reference={rw}x{rh} rect={vx},{vy},{vw},{vh} scale={}", layout.scale);
    }
}
