use super::*;
use me_base::AssetGuid;
use me_ecs::tilemap::{CellCoord, TileRef};
use std::fs;
use std::path::PathBuf;

fn artifact(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_badbba7b")
        .join(format!("{name}-{}", std::process::id()))
}

fn tile(byte: u8, file: &str) -> TileRef {
    TileRef { tile_guid: AssetGuid([byte; 16]), tile_path: format!("assets/Tiles/{file}.tile.ron") }
}

fn example_scene() -> SceneAsset {
    let mut world = World::new();
    let grid = world.spawn((LocalTransform::IDENTITY, Grid2D { cell_size: [2.0, 3.0], ..Default::default() })).id();
    let mut map = Tilemap::default();
    map.order_in_layer = 3;
    map.color = [0.5, 1.0, 0.0, 1.0];
    for (coord, tile) in [(CellCoord::new(16, 0), tile(2, "Red")), (CellCoord::new(-1, -1), tile(1, "Blue")), (CellCoord::new(-16, -1), tile(2, "Red"))] {
        map.set_tile(coord, Some(tile)).unwrap();
    }
    world.spawn((LocalTransform::IDENTITY, ParentEntity(grid), map, SerializedTilemapCollider2D::default()));
    capture_scene_snapshot(&mut world, "Tilemap fixture")
}

fn layer(scene: &mut SceneAsset) -> &mut EntityRecord {
    scene.entities.iter_mut().find(|record| record.tilemap.is_some()).unwrap()
}

#[test]
fn tilemap_ron_bin_are_canonical_and_keep_scene_sidecar() {
    let mut scene = example_scene();
    let layer = layer(&mut scene);
    let layer_id = layer.stable_id;
    let grid_id = layer.parent_id.unwrap();
    let map = layer.tilemap.as_mut().unwrap();
    assert_eq!(map.tiles.iter().map(|tile| tile.tile_guid).collect::<Vec<_>>(), [AssetGuid([1; 16]), AssetGuid([2; 16])]);
    assert_eq!(map.chunks.iter().map(|chunk| chunk.coord).collect::<Vec<_>>(), [[-1, -1], [1, 0]]);
    assert_eq!(map.chunks[0].cells, [SerializedTileCell { index: 240, tile_index: 1 }, SerializedTileCell { index: 255, tile_index: 0 }]);

    let mut shuffled = scene.clone();
    let map = self::layer(&mut shuffled).tilemap.as_mut().unwrap();
    map.tiles.reverse();
    map.chunks.reverse();
    for chunk in &mut map.chunks {
        chunk.cells.reverse();
        for cell in &mut chunk.cells { cell.tile_index = 1 - cell.tile_index; }
    }
    map.tiles.push(SerializedTileRef { tile_guid: AssetGuid([3; 16]), tile_path: String::new() });
    map.chunks.push(SerializedTileChunk { coord: [0, 1], cells: Vec::new() });

    let ron = artifact("canonical.mscene.ron");
    let bin = artifact("canonical.mscene.bin");
    let sidecar = ron.with_file_name(format!("{}.meta", ron.file_name().unwrap().to_string_lossy()));
    fs::create_dir_all(ron.parent().unwrap()).unwrap();
    let sidecar_contents = b"guid: 86d6295f-0ab0-45aa-ae60-cc502f61d70c";
    fs::write(&sidecar, sidecar_contents).unwrap();
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let ron_bytes = fs::read(&ron).unwrap();
    let bin_bytes = fs::read(&bin).unwrap();
    assert!(bin_bytes.starts_with(SCENE_BIN_MAGIC));
    save_scene_ron(&ron, &shuffled).unwrap();
    save_scene_bin(&bin, &shuffled).unwrap();
    assert_eq!(fs::read(&ron).unwrap(), ron_bytes);
    assert_eq!(fs::read(&bin).unwrap(), bin_bytes);
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_contents);
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    assert_eq!(world.get::<ParentEntity>(ids[&layer_id]), Some(&ParentEntity(ids[&grid_id])));
    assert_eq!(world.get::<Grid2D>(ids[&grid_id]).unwrap().cell_size, [2.0, 3.0]);
    assert!(world.get::<SerializedTilemapCollider2D>(ids[&layer_id]).is_some());
    let map = world.get::<Tilemap>(ids[&layer_id]).unwrap();
    assert_eq!(map.occupied_count(), 3);
    assert_eq!(map.tile_at(CellCoord::new(-1, -1)), Some(&tile(1, "Blue")));
    for path in [ron, bin, sidecar] { fs::remove_file(path).unwrap(); }
}

#[test]
fn tilemap_rejects_invalid_archives_before_writing_or_replacing_scene() {
    let path = artifact("invalid-tilemap");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut world = World::new();
    let sentinel = world.spawn(LocalTransform::IDENTITY).id();
    let original_count = world.entities().len();
    let scene = example_scene();
    let edits: &[(fn(&mut SerializedTilemap), &str)] = &[
        (|map| map.tiles.push(map.tiles[0].clone()), "duplicate Tile GUID"),
        (|map| map.chunks.push(map.chunks[0].clone()), "duplicate Tilemap chunk"),
        (|map| {
            let cells = &mut map.chunks[0].cells;
            cells.push(cells[0].clone());
        }, "duplicate index"),
        (|map| map.chunks[0].cells[0].tile_index = u32::MAX, "invalid Tile index"),
        (|map| map.chunks[0].coord = [i32::MAX, 0], "out of range"),
        (|map| map.tiles[0].tile_path = "assets/../Tile.tile.ron".into(), "invalid project-relative Tile path"),
        (|map| map.color[2] = f32::NAN, "Tilemap color"),
    ];
    for (edit, expected) in edits {
        let mut invalid = scene.clone();
        edit(layer(&mut invalid).tilemap.as_mut().unwrap());
        assert!(save_scene_ron(&path, &invalid).unwrap_err().to_string().contains(expected));
        fs::write(&path, ron::to_string(&invalid).unwrap()).unwrap();
        assert!(load_scene_ron(&path).unwrap_err().to_string().contains(expected));
        let mut bytes = SCENE_BIN_MAGIC.to_vec();
        bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&invalid).unwrap());
        fs::write(&path, bytes).unwrap();
        assert!(load_scene_bin(&path).unwrap_err().to_string().contains(expected));
        assert!(try_restore_scene_snapshot(&mut world, &invalid).unwrap_err().to_string().contains(expected));
        assert!(world.get_entity(sentinel).is_ok());
        assert_eq!(world.entities().len(), original_count);
    }
    let mut invalid = scene;
    invalid.entities.iter_mut().find_map(|record| record.grid_2d.as_mut()).unwrap().cell_size = [0.0, 1.0];
    assert!(save_scene_bin(&path, &invalid).unwrap_err().to_string().contains("finite and positive"));
    fs::write(&path, ron::to_string(&invalid).unwrap()).unwrap();
    let recovered = load_scene_ron(&path).unwrap();
    let grid = recovered.entities.iter().find(|record| record.grid_2d.is_some()).unwrap();
    let layer = recovered.entities.iter().find(|record| record.tilemap.is_some()).unwrap();
    let ids = try_restore_scene_snapshot(&mut world, &recovered).unwrap();
    assert_eq!(world.get::<Grid2D>(ids[&grid.stable_id]).unwrap().cell_size, [0.0, 1.0]);
    assert_eq!(world.get::<Tilemap>(ids[&layer.stable_id]).unwrap().occupied_count(), 3);
    fs::remove_file(path).unwrap();
}

#[test]
fn tilemap_frozen_v9_matches_original_document() {
    let frozen = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/legacy-v9.bin");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tilemap-grid/scenes/Main.mscene.ron");
    assert!(fs::read(&frozen).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V9));
    let scene = load_scene_bin(&frozen).unwrap();
    assert_eq!(scene, load_scene_ron(&source).unwrap());
    assert!(scene.entities.iter().any(|record| record.tilemap.as_ref().is_some_and(|map| !map.chunks.is_empty())));
    assert!(scene.entities.iter().filter_map(|record| record.tilemap.as_ref()).all(|map| map.light_mode == me_render::LightMode2D::Lit));
    assert!(scene.entities.iter().any(|record| record.grid_2d.is_some()));
    assert!(scene.entities.iter().all(|record| record.ui_rect_mask_2d.is_none() && record.ui_scroll_rect.is_none() && record.ui_input_field.is_none()));
}

#[test]
fn tilemap_frozen_v2_through_v8_migrate_to_missing_components() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    for version in 2..=8 {
        let scene = load_scene_bin(&fixtures.join(format!("legacy-v{version}.bin"))).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(scene.entities.iter().all(|record| record.tilemap.is_none() && record.grid_2d.is_none()));
        if version == 8 {
            // The v8 fixture was written by 96ee2b0's original writer.
            assert_eq!(scene.name, "Canvas Layout V8");
            let row = scene.entities.iter().find(|record| record.name == "Row").unwrap();
            let item = scene.entities.iter().find(|record| record.name == "Layout item").unwrap();
            assert_eq!(item.parent_id, Some(row.stable_id));
            assert_eq!(item.rect_transform.unwrap().rotation_degrees, 45.0);
            assert!(scene.entities.iter().any(|record| record.layout_group.is_some()));
            assert!(scene.entities.iter().any(|record| record.layout_element.is_some()));
        }
    }
    for version in [4, 5, 6] {
        let scene = load_scene_ron(&fixtures.join(format!("legacy-v{version}.ron"))).unwrap();
        assert!(scene.entities.iter().all(|record| record.tilemap.is_none() && record.grid_2d.is_none()));
    }
}

#[test]
fn isometric_schema_round_trips_and_preserves_rectangular_ron_defaults() {
    let mut scene = example_scene();
    let legacy: SerializedGrid2D = ron::from_str("()").unwrap();
    let explicit: SerializedGrid2D = ron::from_str("(layout: Rectangular)").unwrap();
    assert_eq!(legacy, SerializedGrid2D::default());
    assert_eq!(explicit, legacy);
    assert_eq!(legacy.cell_size, [1.0, 1.0]);
    let grid = scene.entities.iter_mut().find(|row| row.grid_2d.is_some()).unwrap();
    let grid_id = grid.stable_id;
    grid.grid_2d = Some(SerializedGrid2D { layout: SerializedGridLayout2D::Isometric, cell_size: [2.0, 1.0] });
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(super::binary::SCENE_BIN_MAGIC));
    let reopened = binary::decode_scene_bin(&bin).unwrap();
    assert_eq!(scene, reopened);
    let reopened_ron: SceneAsset = ron::from_str(&ron::to_string(&scene).unwrap()).unwrap();
    assert_eq!(scene, reopened_ron);
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &reopened).unwrap();
    assert_eq!(world.get::<Grid2D>(ids[&grid_id]).unwrap().layout, me_ecs::tilemap::GridLayout2D::Isometric);
    assert_eq!(layer(&mut scene).tilemap.as_ref().unwrap().chunks[0].cells[1].index, 255);
}
