//! Compact GPU-backed Tilemap asset receipts for the Player capture path.

use me_gpu::GpuDevice;
use me_render::{CaptureStats, ExtractedScene, sprite_assets::SpriteSampling};
use me_render::tile_assets::{TileAssetState, TileAssets};
use me_render::tilemap::{TileAssetRef, TileUse};
use std::collections::BTreeMap;

pub(super) fn report(tiles: &TileAssets, used: &BTreeMap<TileAssetRef, TileUse>) {
    let (mut source, mut atlas, mut fallback) = (0, 0, 0);
    for reference in used.keys() {
        let Some(TileAssetState::Ready(tile)) = tiles.state(reference) else { continue };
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
    println!("Tilemap Player assets: source={source} atlas={atlas} fallback={fallback}");
}

pub(super) fn report_adapter(scene: &ExtractedScene, gpu: &GpuDevice) {
    if scene.tilemaps.layers.is_empty() { return; }
    let adapter = gpu.adapter.get_info();
    println!("Tilemap Player GPU {} / {:?} (headless capture, scale=1.0)", adapter.name, adapter.backend);
}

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
