use super::*;
use me_ecs::tilemap::CellCoord;
use me_physics::{
    ComputedTileColliderChunks2D, PhysicsWorld2D, QueryFilter2D, TileChunkCollisionShape2D,
    TileColliderGeometryMode, TilemapCollider2D, sync_bodies_and_colliders_2d,
};

fn solid_tile(state: &mut EditorState) -> (PathBuf, TileRef) {
    let (sprite, guid) = source(state);
    let mut tile = TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png");
    tile.collision = me_asset::TileCollision::SolidCell;
    let asset = tile.create(&state.project_root, "assets/Blue.tile.ron").unwrap();
    state.refresh_assets();
    (sprite, TileRef { tile_guid: asset.meta.guid, tile_path: asset.relative })
}

#[test]
fn audit_route_tile_collider_switches_runtime_geometry_and_restores_hits() {
    use me_base::Vec2;
    use TileColliderGeometryMode::{MergedRects, OutlinePolylines};
    let (_project, mut state, mut app) = editor();
    let (_, tile) = solid_tile(&mut state);
    assert!(command("CreateTilemapBtn", &mut state, &mut app));
    let layer = state.selected.unwrap();
    for x in [0, 1] {
        app.world.get_mut::<Tilemap>(layer).unwrap()
            .set_tile(CellCoord::new(x, 0), Some(tile.clone())).unwrap();
    }
    me_scene::tilemap_physics::set_tilemap_physics_project(
        &mut app.world, &state.project_root, state.asset_index_revision,
    );

    let check = |app: &App, enabled, mode| {
        let config = app.world.get::<TilemapCollider2D>(layer).unwrap();
        assert_eq!((config.enabled, config.geometry_mode), (enabled, mode));
        let chunks = app.world.get::<ComputedTileColliderChunks2D>(layer);
        let physics = app.world.resource::<PhysicsWorld2D>();
        let hits = physics.raycast_all(Vec2::new(0.5, 2.0), Vec2::NEG_Y, 2.0, false, QueryFilter2D::default());
        let hit = hits.iter().find(|hit| hit.entity == layer);
        if !enabled {
            assert!(chunks.is_none() && hit.is_none());
            return;
        }
        assert_eq!(hit.unwrap().point, Vec2::new(0.5, 1.0));
        let shape = &chunks.unwrap().chunks[&[0, 0]].shape;
        match mode {
            MergedRects => assert_eq!(shape, &TileChunkCollisionShape2D::Rectangles(vec![([1.0, 0.5], [1.0, 0.5])])),
            OutlinePolylines => {
                let TileChunkCollisionShape2D::Polylines(rings) = shape else { panic!("expected outline") };
                assert_eq!(rings.len(), 1);
                assert_eq!(rings[0].len(), 4);
                for corner in [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]] {
                    assert!(rings[0].contains(&corner), "{rings:?}");
                }
            }
        }
    };
    for (id, enabled, mode) in [
        ("P2AddTilemapCollider", true, MergedRects),
        ("P2TileOutlines", true, OutlinePolylines),
        ("P2TileEnabled", false, OutlinePolylines),
        ("P2TileRects", false, OutlinePolylines),
        ("P2TileEnabled", true, OutlinePolylines),
        ("P2TileRects", true, MergedRects),
    ] {
        assert!(crate::control_actions::handle_unity_command(id, &mut state, &mut app, None), "{id}");
        sync_bodies_and_colliders_2d(&mut app.world);
        check(&app, enabled, mode);
    }
}

#[test]
fn audit_route_refresh_index_recovers_stale_slice_and_is_inert_in_play() {
    let (_project, mut state, mut app) = editor();
    let (sprite, tile) = solid_tile(&mut state);
    let tile_path = state.project_root.join(&tile.tile_path);
    let meta_path = AssetMeta::sidecar_path(&sprite);
    let original = fs::read(&meta_path).unwrap();
    let mut meta = AssetMeta::read(&sprite, "assets/Swatches.png", ImporterKind::Sprite).unwrap();
    meta.sprite.slices[0].id = 6;
    meta.write(&sprite).unwrap();
    state.refresh_assets();
    open(&mut state);
    assert!(pick_tile(&mut state, Some(tile.clone())));
    assert!(state.tile_palette.reported_errors[&tile.tile_guid].1.contains("#7"));
    assert!(state.tile_palette.selected_tile(&state).is_none());
    // Repair only the disk copy. The published palette still has the old error.
    fs::write(meta_path, original).unwrap();
    crate::control_actions::inspect_asset(&mut state, sprite.clone());
    open(&mut state);
    let revision = state.asset_index_revision;
    let mut input = EditorInputController::default();
    state.is_playing = true;
    state.tile_palette.focus = Some("TilePalettePing".into());
    let play_panel = panel(&state, &app, 720.0, 820.0);
    let label = play_panel.iter().find(|(_, node)| node.name == "TilePaletteReimport::label").unwrap().1;
    assert_eq!(label.style.text_color, pk::DIM);
    assert!(has_text(&play_panel, "Refresh Index"));
    click(&mut input, &play_panel, "TilePaletteReimport", &mut state, &mut app);
    assert_eq!(state.tile_palette.focus.as_deref(), Some("TilePalettePing"));
    // A queued command from a previously enabled control must also be harmless.
    assert!(command("TilePaletteReimport", &mut state, &mut app));
    assert_eq!(state.asset_index_revision, revision);
    assert_eq!(state.selected_asset.as_ref(), Some(&sprite));
    assert_eq!(state.focus_panel, FocusPanel::TilePalette);
    assert!(state.tile_palette.project_reveal().is_none());
    assert!(state.tile_palette.reported_errors.contains_key(&tile.tile_guid));

    state.is_playing = false;
    let edit_panel = panel(&state, &app, 720.0, 820.0);
    assert!(has_text(&edit_panel, "#7"));
    click(&mut input, &edit_panel, "TilePaletteReimport", &mut state, &mut app);
    assert!(state.asset_index_revision > revision);
    assert_eq!(state.selected_asset.as_ref(), Some(&tile_path));
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert!(!state.tile_palette.reported_errors.contains_key(&tile.tile_guid));
    assert_eq!(state.tile_palette.selected_tile(&state), Some(tile));
    let recovered = panel(&state, &app, 720.0, 820.0);
    assert!(has_text(&recovered, "Blue") && !has_text(&recovered, "Refresh Index"));
}
