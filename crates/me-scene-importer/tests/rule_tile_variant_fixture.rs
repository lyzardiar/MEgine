//! Structural checks for the RuleTile variant acceptance project before runtime integration.

use me_scene_importer::load_scene_ron;

use me_asset::RuleTileAsset;
use std::path::PathBuf;

#[test]
fn rule_tile_variant_fixture_scenes_and_base_rules() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/tilemap-rule-tile-variant/assets");
    let base = RuleTileAsset::load(&root.join("Tiles/A.ruletile.ron")).expect("valid base RuleTile");
    assert_eq!(base.rules.iter().map(|rule| rule.id).collect::<Vec<_>>(), [10, 20]);
    assert_eq!(base.next_rule_id, 31);
    for name in ["This", "NotThis", "MatchGroup", "SpecificV", "Empty", "AnyNonEmpty", "DontCare"] {
        RuleTileAsset::load(&root.join(format!("Tiles/Predicate{name}.ruletile.ron"))).expect("valid predicate RuleTile");
    }
    for (name, count) in [("Main", 5), ("Seam", 6), ("BaseOnly", 3), ("Predicates", 25)] {
        let scene = load_scene_ron(&root.join(format!("scenes/{name}.mscene.ron"))).expect("valid scene archive");
        let grid = scene.entities.iter().find_map(|entity| entity.grid_2d.as_ref()).expect("grid");
        assert_eq!(grid.cell_size, [2.0, 2.0]);
        let layer = scene.entities.iter().find(|entity| entity.tilemap.is_some()).expect("tilemap layer");
        assert!(layer.tilemap_collider_2d.is_some());
        let map = layer.tilemap.as_ref().unwrap();
        assert_eq!(map.chunks.iter().map(|chunk| chunk.cells.len()).sum::<usize>(), count, "{name}");
        assert!(map.chunks.iter().flat_map(|chunk| &chunk.cells).all(|cell| (cell.tile_index as usize) < map.tiles.len()));
    }
}
