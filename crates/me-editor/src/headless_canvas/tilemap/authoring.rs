use super::{BLUE, DIMS, MAIN, PACK, PIXEL, RED, SWATCH, Replay, VerifyResult, center, copy_fixture};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey, TileAsset, bake_sprite_atlases};
use me_ecs::{LocalTransform, ParentEntity, tilemap::{Grid2D, Tilemap}};
use me_ui::{DockNode, SplitAxis, WidgetKind};
use std::fs;
use std::io::Write;
use std::path::Path;
use winit::event::ElementState::{Pressed, Released};
use winit::keyboard::{KeyCode, ModifiersState};

const SORTING_SAMPLES: [([u32; 2], [u8; 4]); 6] = [
    ([28, 86], [0, 0, 255, 255]), ([36, 86], [255, 0, 0, 255]), ([156, 86], [0, 0, 255, 255]),
    ([164, 86], [0, 255, 0, 255]), ([284, 86], [255, 0, 0, 255]), ([292, 86], [255, 0, 0, 255]),
];

pub(super) fn create_and_dock(replay: &mut Replay) -> VerifyResult {
    replay.click("Menu_File");
    replay.click("New2DSceneBtn");
    assert_eq!(counts(replay), (0, 0));
    replay.create_layer();
    let grid = replay.ui.entity("Grid");
    let layer = replay.ui.state.selected.expect("new layer selected");
    assert_eq!(replay.ui.app.world.get::<Grid2D>(grid), Some(&Grid2D::default()));
    assert_eq!(replay.ui.app.world.get::<ParentEntity>(layer).map(|parent| parent.0), Some(grid));
    assert_eq!(replay.ui.app.world.get::<LocalTransform>(layer), Some(&LocalTransform::IDENTITY));
    let defaults = replay.layer(layer);
    assert_eq!((defaults.enabled, defaults.sorting_layer.as_str(), defaults.order_in_layer, defaults.color), (true, "Default", 0, [1.0; 4]));
    assert_eq!(replay.dimensions(layer), (0, 0));
    assert!(replay.ui.state.scene_is_2d);
    assert_eq!(replay.ui.state.focus_panel, crate::state::FocusPanel::Scene);
    assert_eq!(replay.history(), (1, 0));
    replay.select_entity("Grid");
    replay.create_layer();
    assert_eq!(counts(replay), (1, 2));
    assert_eq!(replay.ui.app.world.get::<ParentEntity>(replay.ui.state.selected.unwrap()).unwrap().0, grid);
    assert_eq!(replay.history(), (2, 0));
    for expected in [(1, 1), (0, 0)] { replay.undo(); assert_eq!(counts(replay), expected); }
    for expected in [(1, 1), (1, 2)] { replay.redo(); assert_eq!(counts(replay), expected); }

    let mut palette = Vec::new();
    let mut project = Vec::new();
    locate_tabs(&replay.ui.state.dock.main, "r", "tile_palette", &mut palette);
    locate_tabs(&replay.ui.state.dock.main, "r", "project", &mut project);
    assert_eq!(palette.len(), 1);
    assert_eq!(palette[0].0, project[0].0, "Palette first dock next to Project");
    replay.click(&format!("DockClose_{}_{}", palette[0].0, palette[0].1));
    assert!(!replay.ui.state.dock.is_tab_active("tile_palette"));
    replay.palette();
    replay.palette();
    palette.clear();
    locate_tabs(&replay.ui.state.dock.main, "r", "tile_palette", &mut palette);
    assert_eq!(palette.len(), 1, "opening an existing Palette should not duplicate it");
    replay.click(&format!("DockTab_{}_{}", palette[0].0, palette[0].1));
    replay.key(KeyCode::Space, ModifiersState::SHIFT);
    assert_eq!(replay.ui.state.dock.maximized.as_ref().map(|tab| tab.id.as_str()), Some("tile_palette"));
    replay.key(KeyCode::Space, ModifiersState::SHIFT);
    assert!(replay.ui.state.dock.maximized.is_none());
    replay.capture("TP-01-dock")?;
    Ok(())
}

fn counts(replay: &mut Replay) -> (usize, usize) {
    let world = &mut replay.ui.app.world;
    (world.query::<&Grid2D>().iter(world).count(), world.query::<&Tilemap>().iter(world).count())
}

fn locate_tabs(node: &DockNode, path: &str, id: &str, found: &mut Vec<(String, usize)>) {
    match node {
        DockNode::Tabs { tabs, .. } => found.extend(tabs.iter().enumerate().filter(|(_, tab)| tab.id == id).map(|(index, _)| (path.into(), index))),
        DockNode::Split { first, second, .. } => {
            locate_tabs(first, &format!("{path}0"), id, found);
            locate_tabs(second, &format!("{path}1"), id, found);
        }
    }
}

pub(super) fn create_tiles(replay: &mut Replay) -> VerifyResult {
    replay.open_fixture();
    assert_game_samples(replay, "TP-02-initial-sorting", &SORTING_SAMPLES)?;
    replay.open_asset(SWATCH);
    let source_guid = AssetMeta::read(&replay.root().join(SWATCH), SWATCH, ImporterKind::Sprite)?.guid;
    replay.create_tile_from_project();
    let whole = replay.confirm_new_tile("QA Whole");
    assert_new_tile(&whole, source_guid, 0)?;

    replay.open_asset(SWATCH);
    replay.click("SpriteEditorOpenBtn");
    replay.select_blue_slice();
    replay.create_tile_from_slice();
    let sliced = replay.confirm_new_tile("QA Blue Slice");
    assert_new_tile(&sliced, source_guid, 7)?;

    let original = fs::read(&sliced)?;
    let original_meta = fs::read(AssetMeta::sidecar_path(&sliced))?;
    replay.open_asset(SWATCH);
    replay.create_tile_from_project();
    replay.fill_tile_name("QA Blue Slice");
    replay.submit_tile_name();
    assert!(replay.tile_create_is_open() && replay.has_text("already exists"), "duplicate must keep the dialog and show its error");
    assert_eq!(fs::read(&sliced)?, original);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&sliced))?, original_meta);
    replay.cancel_tile_name();
    replay.palette();
    replay.assert_selected_asset(&sliced);

    replay.palette();
    replay.click_palette_search();
    replay.text("QA Blue");
    assert!(replay.has_text("QA Blue Slice"));
    assert!(!replay.has_text("QA Whole"));
    replay.key(KeyCode::Tab, ModifiersState::empty());
    replay.key(KeyCode::ArrowDown, ModifiersState::empty());
    replay.key(KeyCode::Enter, ModifiersState::empty());
    let meta = AssetMeta::read(&sliced, "QA Blue Slice.tile.ron", ImporterKind::Tile)?;
    replay.assert_selected_asset(&sliced);
    assert!(replay.palette_has_thumbnail(meta.guid));
    assert!(replay.has_text("#7"), "Palette source slice badge");
    replay.ping_tile();
    assert_eq!(replay.ui.state.selected_asset.as_deref(), Some(sliced.as_path()));
    replay.capture("TP-02-asset")?;
    replay.palette();
    replay.click_palette_search();
    replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
    replay.key(KeyCode::Backspace, ModifiersState::empty());
    replay.key(KeyCode::Enter, ModifiersState::empty());
    replay.open_view("Win_Scene");
    replay.frame_cells();
    Ok(())
}

fn assert_new_tile(path: &Path, guid: me_base::AssetGuid, slice: u32) -> VerifyResult {
    let tile = TileAsset::load(path)?;
    assert_eq!((tile.sprite_guid, tile.sprite_slice_id), (guid, slice));
    let sidecar = AssetMeta::read(path, path.file_name().unwrap().to_str().unwrap(), ImporterKind::Tile)?;
    assert_eq!(sidecar.importer, ImporterKind::Tile);
    Ok(())
}

fn save(replay: &mut Replay) {
    replay.click("Menu_File");
    replay.click("SaveSceneBtn");
    assert!(!replay.ui.state.scene_dirty, "Editor Save Scene did not finish");
}

pub(super) fn faults(replay: &mut Replay) -> VerifyResult {
    save(replay);
    let proof = replay.output.parent().unwrap().to_path_buf();
    let red_guid = replay.guid(RED).to_string();
    let sprite_guid = replay.asset(RED).sprite_guid;
    for label in ["missing-tile", "missing-slice", "missing-page"] {
        let dir = proof.join(label);
        let project = dir.join("project");
        copy_fixture(&replay.root().join(PACK), &project.join(PACK))?;
        let mut child = Replay::new(&project, &dir, DIMS, Some(&replay.ui.gpu))?;
        let tile = project.join(RED);
        let sprite = project.join(SWATCH);
        let meta_path = AssetMeta::sidecar_path(&sprite);
        let meta_bytes = fs::read(&meta_path)?;
        let files = match label {
            "missing-tile" => vec![tile.clone(), AssetMeta::sidecar_path(&tile)],
            "missing-slice" => {
                let mut meta = AssetMeta::read(&sprite, SWATCH, ImporterKind::Sprite)?;
                assert_eq!(meta.sprite.slices.len(), 2);
                meta.sprite.slices.retain(|slice| slice.id != 3);
                meta.write(&sprite)?;
                Vec::new()
            }
            "missing-page" => {
                bake_sprite_atlases(&project, false)?;
                let index = SpriteAssetIndex::scan(&project)?;
                let catalog = SpriteAtlasCatalog::open(&project, &index)?;
                let (atlas, slice) = catalog.lookup(SpriteKey { guid: sprite_guid, slice_id: 3 }).expect("published Red slice");
                vec![catalog.page_path(atlas, slice.page_index).expect("baked atlas page")]
            }
            _ => unreachable!(),
        };
        let saved = files.iter().map(fs::read).collect::<std::io::Result<Vec<_>>>()?;
        for path in &files { fs::remove_file(path)?; }
        child.open_fixture();
        let base = child.select_entity("Base");
        assert_eq!(child.dimensions(base), (40, 8));
        child.palette();
        let color = if label == "missing-page" { [255, 0, 0, 255] } else { [255, 0, 255, 255] };
        assert_game_samples(&mut child, "TP-09-fault", &[([36, 86], color)])?;
        child.tool("Pick");
        child.click_cell(-16, 0);
        if label == "missing-page" {
            assert!(child.has_text("fallback"), "Palette should disclose source fallback");
            child.tool("Paint");
            child.click_cell(1, 2);
            assert_eq!(child.tile_guid(base, 1, 2), Some(replay.guid(RED)));
        } else {
            assert!(child.has_text(&red_guid) && child.has_text("Red.tile.ron"), "{label}: selected Tile identity absent from diagnostic");
            if label == "missing-slice" {
                assert!(child.has_text(&sprite_guid.to_string()) && child.has_text("#3"), "broken slice identity absent from diagnostic");
            }
            let history = child.history();
            child.tool("Paint");
            child.click_cell(1, 2);
            assert_eq!(child.history(), history, "invalid Tile must not paint");
            assert_eq!(child.tile_guid(base, 1, 2), None);
            child.tool("Erase");
            child.click_cell(-16, 0);
            assert_eq!(child.tile_guid(base, -16, 0), None, "invalid Tile can be erased");
            child.undo();
            let seen = child.diagnostic_count(&red_guid);
            assert!(seen > 0, "{label}: Console diagnostic missing");
            child.capture("TP-09-dedupe")?;
            assert_eq!(child.diagnostic_count(&red_guid), seen, "{label}: repeated diagnostic");
        }

        for (path, bytes) in files.iter().zip(&saved) { fs::write(path, bytes)?; }
        if label == "missing-slice" { fs::write(&meta_path, &meta_bytes)?; }
        child.key(KeyCode::KeyR, ModifiersState::CONTROL);
        assert_game_samples(&mut child, "TP-09-restored", &[([36, 86], [255, 0, 0, 255])])?;
        assert_eq!(child.tile_guid(base, -16, 0), Some(replay.guid(RED)));
        // Leave the clean saved scene and exact injected fault for the Player process.
        for path in &files { fs::remove_file(path)?; }
        if label == "missing-slice" {
            let mut meta = AssetMeta::read(&sprite, SWATCH, ImporterKind::Sprite)?;
            meta.sprite.slices.retain(|slice| slice.id != 3);
            meta.write(&sprite)?;
        }
    }
    Ok(())
}

pub(super) fn empty_and_invalid(replay: &mut Replay) -> VerifyResult {
    replay.click("Menu_File");
    replay.click("New2DSceneBtn");
    replay.palette();
    assert!(replay.has_text("No Tilemap in this scene"));
    replay.create_layer_from_palette();
    let layer = replay.ui.state.selected.expect("new rectangular Tilemap selected");
    let grid = replay.ui.app.world.get::<ParentEntity>(layer).unwrap().0;
    assert_eq!(replay.ui.app.world.get::<Grid2D>(grid), Some(&Grid2D::default()));
    if !replay.has("TilemapSortingLayerPickBtn") { replay.click("Fold_Tilemap"); }
    assert_cell_count(replay, layer, 0, 0)?;
    replay.click_palette_search();
    replay.text("does-not-exist-Tile");
    assert!(replay.has_text("No matching Tiles"));
    replay.clear_filter();
    assert!(replay.has_text("Red"));
    replay.choose_tile("Red");
    replay.ui.state.cam_target = me_base::Vec3::ZERO;
    replay.ui.state.cam_distance = 8.;
    replay.tool("Paint");
    replay.click_cell(0, 0);
    assert_eq!(replay.tile_guid(layer, 0, 0), Some(replay.guid(RED)));
    assert_cell_count(replay, layer, 1, 1)?;
    let history = replay.history();
    replay.tool("Erase");
    replay.click_cell(0, 0);
    assert_eq!(replay.tile_guid(layer, 0, 0), None);
    assert_eq!(replay.history(), (history.0 + 1, 0));
    assert_cell_count(replay, layer, 0, 0)?;
    replay.capture("TP-10-erased")?;

    replay.open_fixture();
    let base = replay.select_entity("Base");
    replay.palette();
    let transform = LocalTransform { translation: [1.0, 0.0, 0.0], ..Default::default() };
    *replay.ui.app.world.get_mut::<LocalTransform>(base).unwrap() = transform;
    replay.ui.app.tick_edit_only();
    assert!(replay.has_text("Local Transform") || replay.has_text("unit"), "invalid Tilemap transform feedback");
    replay.choose_tile("Red");
    replay.tool("Paint");
    replay.click_cell(1, 2);
    assert_eq!(replay.dimensions(base), (7, 5));
    replay.select_entity("Base");
    replay.reset_local_transform();
    assert_eq!(replay.ui.app.world.get::<LocalTransform>(base), Some(&LocalTransform::default()));
    assert_eq!(replay.history().0, 1);
    replay.target("Base");
    replay.tool("Paint");
    replay.click_cell(1, 2);
    assert_eq!(replay.dimensions(base), (8, 5));
    assert_eq!(replay.tile_guid(base, 1, 2), Some(replay.guid(RED)));
    replay.undo();
    replay.undo();
    assert_eq!(replay.ui.app.world.get::<LocalTransform>(base), Some(&transform));
    assert_eq!(replay.dimensions(base), (7, 5));
    replay.capture("TP-10-invalid")?;
    Ok(())
}

fn assert_cell_count(replay: &mut Replay, layer: me_ecs::Entity, cells: usize, chunks: usize) -> VerifyResult {
    assert_eq!(replay.dimensions(layer), (cells, chunks));
    let tree = replay.ui.tree();
    let palette = format!("{cells} cells");
    let inspector = format!("{palette} · {chunks} chunks");
    assert!(tree.iter().any(|(_, node)| node.name == "TilePaletteBody::cellCount0"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == &palette)));
    assert!(tree.iter().any(|(_, node)| node.name == "TilemapCells::line"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.starts_with(&inspector))));
    writeln!(replay.trace, "TP-10\tECS={cells} cells/{chunks} chunks\tPalette={palette}\tInspector={inspector}")?;
    Ok(())
}

pub(super) fn narrow(replay: &Replay, fixture: &Path) -> VerifyResult {
    for dimensions in [DIMS, [1024, 720], [880, 640]] {
        for layout in [crate::state::EditorLayout::Default, crate::state::EditorLayout::TwoByThree] {
            let out = replay.output.join(format!("TP-11-{}x{}-{layout:?}", dimensions[0], dimensions[1]));
            let root = out.join("project");
            copy_fixture(fixture, &root.join(PACK))?;
            let mut child = Replay::new(&root, &out, dimensions, Some(&replay.ui.gpu))?;
            child.ui.state.apply_layout(layout);
            child.open_fixture();
            let base = child.select_entity("Base");
            child.palette();
            narrow_palette(&mut child)?;
            child.click_palette_search();
            child.keyboard_text(KeyCode::KeyR, "r");
            assert!(child.palette_search().ends_with('r'));
            child.key(KeyCode::Tab, ModifiersState::empty());
            child.key(KeyCode::ArrowDown, ModifiersState::empty());
            child.key(KeyCode::Enter, ModifiersState::empty());
            child.key(KeyCode::Tab, ModifiersState::empty());
            child.ping_tile();
            assert!(child.ui.state.selected_asset.as_ref().is_some_and(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".tile.ron"))), "keyboard activation did not select a Tile");
            child.palette();
            child.scroll_palette(100.0);
            let red = format!("TilePaletteTile_{}", child.guid(RED));
            let tree = child.ui.tree();
            let red_visible = crate::controls_ctx::find_named_rect(&tree, &red).is_some_and(|rect| {
                let [x, y] = center(rect);
                crate::controls_ctx::hover_name(&tree, x, y) == red
            });
            if !red_visible { child.scroll_palette(-1.0); }
            child.choose_tile("Red");
            child.scroll_palette(100.0);
            child.tool("Paint");
            child.click_palette_search();
            let data = child.ui.snapshot();
            let history = child.history();
            child.click_cell(1, 1);
            assert_eq!(child.ui.snapshot(), data, "first Scene click from search should only move focus");
            assert_eq!(child.history(), history);
            let nav = child.cell_point(0, 1);
            child.space_pan(nav);
            assert_eq!(child.history(), history, "navigation must not paint");
            child.test_other_viewports();
            assert_eq!(child.ui.snapshot(), data);
            assert_eq!(child.history(), history);
            child.tool("Paint");
            child.click_cell(1, 1);
            assert_eq!(child.tile_guid(base, 1, 1), Some(child.guid(RED)), "valid Scene content receives the next stroke");
            child.capture("focus-and-input")?;
        }
    }
    Ok(())
}

fn narrow_palette(replay: &mut Replay) -> VerifyResult {
    let mut pane = replay.palette_bounds();
    let _ = replay.ui.tree();
    let split = replay.ui.state.dock_split_rects.borrow().iter().rev().find_map(|(path, axis, bounds)| {
        if *axis != SplitAxis::Horizontal || pane.y < bounds.y || pane.y + pane.height > bounds.y + bounds.height + 1.0 { return None; }
        let left = (pane.x - bounds.x).abs() < 2.0;
        let right = (pane.x + pane.width - bounds.x - bounds.width).abs() < 2.0;
        (left ^ right).then(|| (path.clone(), left, *bounds))
    });
    let (path, left, parent) = split.ok_or("Palette requires a horizontal splitter to test 200 logical pixels")?;
    let from = center(replay.rect(&format!("DockSplit_{path}")));
    let total = (parent.width - crate::dock_host::DOCK_SPLIT_PX).max(1.0);
    let desired = if left { 200.0 } else { total - 200.0 };
    let to = [parent.x + (desired + 0.4) / total * parent.width, from[1]];
    replay.pointer(from, Pressed);
    replay.move_to(to);
    replay.pointer(to, Released);
    pane = replay.palette_bounds();
    assert!((pane.width - 200.0).abs() <= 2.0, "narrow Palette width {} px", pane.width);
    replay.assert_palette_controls(pane);
    replay.capture("narrow-200px")?;
    Ok(())
}

pub(super) fn save_reopen_play(replay: &mut Replay) -> VerifyResult {
    let path = replay.root().join(MAIN);
    let sidecar = AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(AssetMeta::sidecar_path(&std::env::current_dir()?.join(MAIN)))?;
    assert_eq!(fs::read(&sidecar)?, original_meta, "Save Scene must preserve the original sidecar");
    let red = replay.guid(RED);
    let sprite = replay.asset(RED).sprite_guid;
    assert_eq!((replay.asset(RED).sprite_slice_id, replay.asset(BLUE).sprite_slice_id), (3, 7));
    assert_eq!(replay.asset(BLUE).sprite_guid, sprite);
    let base = replay.ui.entity("Base");
    let front = replay.ui.entity("Front");
    assert_eq!(replay.dimensions(base), (40, 8));
    assert_eq!(replay.dimensions(front), (1, 1));
    assert_eq!((replay.layer(base).order_in_layer, replay.layer(front).order_in_layer), (-1, 1));
    let history = replay.history();
    replay.target("Base");
    replay.tool("Paint");
    replay.key(KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(replay.ui.state.is_playing);
    replay.show_scene_for_play();
    replay.click_cell(1, 2);
    assert_eq!(replay.tile_guid(base, 1, 2), None, "Play forbids painting");
    replay.key(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(replay.ui.state.is_paused);
    replay.click_cell(1, 2);
    assert_eq!(replay.tile_guid(base, 1, 2), None, "Pause forbids painting");
    replay.capture("TP-12-paused")?;
    replay.key(KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(!replay.ui.state.is_playing);
    let restored = replay.ui.entity("Base");
    replay.click_cell(1, 2);
    assert_eq!(replay.tile_guid(restored, 1, 2), None, "Stop requires explicit Paint activation");
    assert_eq!(replay.dimensions(restored), (40, 8));
    assert_eq!(replay.history(), history);
    replay.undo();
    assert_eq!(replay.dimensions(restored), (41, 9), "Stop rebinds undo entry to restored entity");
    replay.redo();
    assert_eq!(replay.dimensions(restored), (40, 8));

    replay.target("Base");
    replay.tool("Paint");
    replay.click_cell(1, 2);
    assert_eq!(replay.tile_guid(restored, 1, 2), Some(red));
    replay.undo();
    save(replay);
    let first_records = tile_records(&fs::read_to_string(&path)?)?;
    replay.open_asset(MAIN);
    replay.open_selected_asset(MAIN);
    assert!(replay.ui.state.scene_is_2d);
    let reopened = replay.ui.entity("Base");
    let front = replay.ui.entity("Front");
    assert_eq!(replay.dimensions(reopened), (40, 8));
    assert_eq!(replay.dimensions(front), (1, 1));
    assert_eq!(replay.tile_guid(reopened, -16, 0), Some(red));
    replay.click_cell(1, 2);
    assert_eq!(replay.tile_guid(reopened, 1, 2), None, "reopen must drop brush activation");
    save(replay);
    let second = me_scene::load_scene_ron(&path)?;
    assert!(first_records == tile_records(&fs::read_to_string(&path)?)?, "second Save Scene changed Tilemap record bytes");
    assert_eq!(fs::read(&sidecar)?, original_meta);
    let author_pixel = me_scene::load_scene_ron(&replay.root().join(PIXEL))?;
    assert!(tile_records(&ron::to_string(&second)?)? == tile_records(&ron::to_string(&author_pixel)?)?, "Main and Pixel Tilemap records differ");
    let binary = replay.output.join("tilemap-roundtrip.bin");
    me_scene::save_scene_bin(&binary, &second)?;
    assert!(me_scene::load_scene_bin(&binary)? == second, "current binary round-trip changed the scene");
    let magic = fs::read(&binary)?;
    let version = me_scene::format::SCENE_SCHEMA_VERSION;
    assert!(version >= 7 && magic.starts_with(me_scene::format::SCENE_BIN_MAGIC), "expected current Tilemap writer schema {version}");
    writeln!(replay.trace, "archive writer\t{}", std::str::from_utf8(me_scene::format::SCENE_BIN_MAGIC).expect("ASCII scene archive magic"))?;
    verify_cache(replay)?;
    Ok(())
}

fn tile_records(source: &str) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    // Inspect the writer's actual Tilemap record, independent of the archive's Rust field layout.
    #[derive(serde::Deserialize)]
    struct Document { entities: Vec<Record> }
    #[derive(serde::Deserialize)]
    struct Record {
        name: String,
        #[serde(default)]
        tilemap: Option<Box<ron::value::RawValue>>,
    }
    let document: Document = ron::from_str(source)?;
    let records: Vec<_> = document.entities.into_iter().filter_map(|record| {
        record.tilemap.map(|tilemap| (record.name, tilemap.get_ron().to_owned()))
    }).collect();
    assert_eq!(records.len(), 2, "writer must serialize both fixture Tilemap records");
    Ok(records)
}

fn verify_cache(replay: &mut Replay) -> VerifyResult {
    let mut samples = SORTING_SAMPLES.to_vec();
    samples.extend([
        ([28, 94], [255, 0, 0, 255]), ([164, 94], [255, 0, 0, 255]), ([284, 94], [255, 0, 0, 255]), ([292, 94], [0, 0, 0, 255]),
    ]);
    assert_game_samples(replay, "TP-12-reopened", &samples)?;
    let first = replay.game_tile_stats();
    writeln!(replay.trace, "cache-readback\t{first:?}")?;
    assert_eq!((first.visible_chunks, first.culled_chunks, first.quads, first.batches), (8, 1, 40, 8));
    replay.capture("TP-12-cache-warm")?;
    let warm = replay.game_tile_stats();
    writeln!(replay.trace, "cache-warm\t{warm:?}")?;
    assert_eq!(warm.uploaded_chunks, 0, "static warm frame chunk uploads");
    replay.shift_game_camera();
    replay.capture("TP-12-cache-camera-moved")?;
    let moved = replay.game_tile_stats();
    writeln!(replay.trace, "cache-camera-move\t{moved:?}")?;
    assert_eq!((moved.visible_chunks, moved.culled_chunks, moved.uploaded_chunks), (8, 1, 0), "camera motion must reuse chunks");
    Ok(())
}

fn assert_game_samples(replay: &mut Replay, label: &str, samples: &[([u32; 2], [u8; 4])]) -> VerifyResult {
    replay.ui.state.game_aspect = crate::state::GameAspect::Ratio16x9;
    let rect = replay.rect("game_view");
    let rgba = replay.capture(label)?;
    for ([x, y], expected) in samples {
        let column = (rect.x + (*x as f32 + 0.5) * rect.width / 320.0).floor() as u32;
        let row = (rect.y + (*y as f32 + 0.5) * rect.height / 180.0).floor() as u32;
        assert_eq!(rgba.get_pixel(column, row).0, *expected, "{label} Game sample at ({x},{y}) in 320x180 reference");
    }
    Ok(())
}
