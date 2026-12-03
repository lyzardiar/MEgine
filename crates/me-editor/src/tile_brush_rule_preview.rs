//! Virtual Tilemap queries for Scene brush previews and the Pick readout.

use crate::state::EditorState;
use me_asset::{QuadTransform2D, ResolvedTileAsset, RuleTileMatch};
use me_base::AssetGuid;
use me_ecs::{World, tilemap::{CellCoord, TileRef, Tilemap, TilemapChanges}};
use me_render::tile_assets::{ReadyTile, ResolvedTileCell, RuleTileGroups, TileAssets, match_rule_tile};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(crate) enum Paint<'a> {
    Cell { sample: Option<&'a ReadyTile>, transform: QuadTransform2D },
    Erase,
}

pub(crate) struct Preview<'a> {
    pub cell: CellCoord,
    pub paint: Paint<'a>,
    pub direct: bool,
    pub mask: bool,
}

pub(crate) fn preview<'a, 'tile>(map: &'tile Tilemap, assets: &'a TileAssets, edits: &HashMap<CellCoord, Option<&'tile TileRef>>) -> Vec<Preview<'a>> {
    query_preview(map, edits, |cell, query| assets.resolve_cell(cell, query))
}

fn query_preview<'a, 'tile>(map: &'tile Tilemap, edits: &HashMap<CellCoord, Option<&'tile TileRef>>,
    resolve: impl Fn(CellCoord, &dyn Fn(CellCoord) -> Option<&'tile TileRef>) -> Option<ResolvedTileCell<'a>>,
) -> Vec<Preview<'a>> {
    if edits.is_empty() { return Vec::new(); }
    let current = |cell| map.tile_at(cell);
    let virtual_tile = |cell| edits.get(&cell).copied().unwrap_or_else(|| current(cell));
    let affected = TilemapChanges::from_occupied_cells(edits.keys().copied(), |cell| virtual_tile(cell).is_some());
    affected.affected_cells.into_iter().filter_map(|cell| {
        let direct = edits.contains_key(&cell);
        let mask = current(cell).is_some();
        let paint = match resolve(cell, &virtual_tile) {
            Some(next) => {
                if !direct {
                    let previous = resolve(cell, &current)?;
                    if (previous.sprite(), previous.transform()) == (next.sprite(), next.transform()) { return None; }
                }
                Paint::Cell { sample: next.sample(), transform: next.transform() }
            }
            None if direct && mask => Paint::Erase,
            None => return None,
        };
        Some(Preview { cell, paint, direct, mask })
    }).collect()
}

pub(crate) fn pick(state: &EditorState, map: &Tilemap, cell: CellCoord) -> Option<RuleTileMatch> {
    let tile = map.tile_at(cell)?;
    crate::tile_palette::with_tile_assets(state, |assets| {
        let asset = match assets.resolve_tile(tile.tile_guid, &tile.tile_path).ok()? {
            ResolvedTileAsset::Rule(rule) => &rule.source.asset,
            ResolvedTileAsset::Variant(variant) => &variant.base.source.asset,
            ResolvedTileAsset::Static(_) => return None,
        };
        let groups = RuleTileGroups::from_index(assets);
        Some(match_rule_tile(asset, tile.tile_guid, cell, |neighbor| map.tile_at(neighbor).map(|tile| tile.tile_guid), &groups))
    }).flatten()
}

pub(crate) fn summary(result: RuleTileMatch) -> String {
    let Some((index, id)) = result.rule_index.zip(result.rule_id) else { return "Default".into() };
    let pose = match result.transform {
        QuadTransform2D::Identity => "0°",
        QuadTransform2D::Rotate90CW => "90°",
        QuadTransform2D::Rotate180 => "180°",
        QuadTransform2D::Rotate270CW => "270°",
        QuadTransform2D::FlipX => "Mirror X",
        QuadTransform2D::FlipY => "Mirror Y",
        QuadTransform2D::FlipXY => "Mirror XY",
    };
    format!("Rule #{index} (ID:{id}, {pose})")
}

pub(crate) fn invalidate(state: &EditorState, world: &mut World, guid: AssetGuid, before: &str, after: &str) {
    crate::tile_palette::with_tile_assets(state, |assets| {
        for mut tilemap in world.query::<&mut Tilemap>().iter_mut(world) {
            if let Err(error) = tilemap.refresh_rule_tile(guid, before, after, |id| assets.rule_tile_group(id)) {
                tracing::warn!(%guid, %error, "Could not refresh RuleTile chunk revisions");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{NeighborCondition, RuleSymmetry, RuleTileAsset, SpriteKey, TilingRule};
    use me_render::{SpriteTexture, sprite_assets::SpriteSampling, tile_assets::{TileAssetState, TileCellStatus, TileGpuBinding}};
    use std::sync::Arc;

    #[test]
    fn tile_rule_virtual_corner_changes_neighbor_and_leaves_chunk_revisions_intact() {
        let guid = AssetGuid::from_hash(b"test rule tile");
        let tile = TileRef { tile_guid: guid, tile_path: "assets/Test.ruletile.ron".into() };
        let mut asset = RuleTileAsset::new(SpriteKey { guid, slice_id: 1 }, "assets/Swatches.png");
        let mut rule = TilingRule::new(1);
        rule.neighbors[2] = NeighborCondition::This;
        rule.sprite_slice_id = 2;
        rule.symmetry = RuleSymmetry::Rotate90;
        asset.rules.push(rule);
        let groups = RuleTileGroups::new();
        let mut map = Tilemap::default();
        for coord in [CellCoord::new(-1, -1), CellCoord::new(0, -1), CellCoord::new(-1, 0)] {
            map.set_tile(coord, Some(tile.clone())).unwrap();
        }
        let center = CellCoord::new(-1, -1);
        let corner = CellCoord::new(0, 0);
        let revisions = map.chunks().map(|(coord, chunk)| (coord, chunk.revision())).collect::<Vec<_>>();
        let empty = HashMap::new();
        let edits = HashMap::from([(corner, Some(&tile))]);
        let samples = [1, 2].map(|slice_id| TileAssetState::Ready(Arc::new(ReadyTile {
            tile_path: tile.tile_path.clone(), sprite: SpriteKey { guid, slice_id },
            texture: SpriteTexture { texture: 1, texture_size: [2, 1], rect_px: [slice_id - 1, 0, 1, 1], pixels_per_unit: 1.0,
                pivot: [0.5; 2], border: [0.0; 4], filter: me_gpu::QuadFilter::Nearest },
            normal: None, tint: [1.0; 4], sampling: SpriteSampling::Source { path: "assets/Swatches.png".into() },
            gpu: TileGpuBinding { slot: 1, binding_page: 0, generation: 1 },
        })));
        let preview = query_preview(&map, &edits, |cell, query| {
            let guid = query(cell)?.tile_guid;
            let matched = match_rule_tile(&asset, guid, cell, |neighbor| query(neighbor).map(|tile| tile.tile_guid), &groups);
            Some(ResolvedTileCell { actual_guid: guid, family_guid: guid, base: None, matched: Some(matched),
                state: Some(&samples[(matched.sprite.slice_id - 1) as usize]), status: TileCellStatus::Base, override_slot: None })
        });
        let direct = preview.iter().find(|entry| entry.cell == corner).unwrap();
        assert!(direct.direct && !direct.mask);
        assert!(matches!(direct.paint, Paint::Cell { transform: QuadTransform2D::Rotate180, .. }));
        let neighbor = preview.iter().find(|entry| entry.cell == center).unwrap();
        assert!(!neighbor.direct && neighbor.mask);
        assert!(matches!(neighbor.paint, Paint::Cell { transform: QuadTransform2D::Identity, .. }));
        assert!(query_preview(&map, &empty, |_, _| unreachable!("empty preview does not evaluate rules")).is_empty());
        assert!(map.tile_at(corner).is_none());
        assert_eq!(map.chunks().map(|(coord, chunk)| (coord, chunk.revision())).collect::<Vec<_>>(), revisions);
    }
}
