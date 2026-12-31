use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, TileAsset, TileCollision, bake_sprite_atlases};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::SceneActive;
use me_ecs::tilemap::TileRef;
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsEventKind, PhysicsEvents2D, PhysicsPlugin, PhysicsSettings2D, PhysicsWorld2D, QueryFilter2D, RigidBody2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

mod variants;

#[test]
fn isometric_cross_chunk_slope_keeps_unique_outline_and_authored_mode() {
    let project = Project::new();
    let (mut app, grid, layer, tile) = fixture(&project, TileColliderGeometryMode::MergedRects, (-17..=17).map(|x| [x, 0]));
    *app.world.get_mut::<Grid2D>(grid).unwrap() = Grid2D { layout: GridLayout2D::Isometric, cell_size: [2.0, 1.0] };
    app.world.entity_mut(layer).insert(ShadowCaster2D { shape: me_render::ShadowShape2D::TilemapSolidCells, ..Default::default() });
    sync_bodies_and_colliders_2d(&mut app.world);

    let computed = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap();
    let expected = vec![vec![[-17.0, -8.5], [18.0, 9.0], [17.0, 9.5], [-18.0, -8.0]]];
    assert_eq!(computed.chunks.keys().copied().collect::<Vec<_>>(), [[-2, 0]]);
    assert_eq!(computed.chunks[&[-2, 0]].shape, TileChunkCollisionShape2D::Polylines(expected.clone()));
    let revision = computed.chunks[&[-2, 0]].revision;
    let outlines = solid_cell_outlines(&app.world, layer).unwrap();
    assert_eq!(outlines.chunks()[&[-2, 0]].rings, expected);
    assert!(app.world.get::<TilemapShadowOutlines2D>(layer).is_some());
    assert_eq!(app.world.get::<TilemapCollider2D>(layer).unwrap().geometry_mode, TileColliderGeometryMode::MergedRects);
    let hit = ray(&app, Vec2::new(0.0, 2.0), -Vec2::Y).unwrap();
    assert_eq!(hit.0, layer);
    assert!((hit.1.y - 1.0).abs() < 1.0e-4, "ray encountered an internal edge: {hit:?}");

    // This tile only touches the slope at a shared vertex, across a negative chunk seam.
    edit(&mut app, layer, [-18, 1], Some(tile));
    sync_bodies_and_colliders_2d(&mut app.world);
    let computed = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap();
    let TileChunkCollisionShape2D::Polylines(rings) = &computed.chunks[&[-2, 0]].shape else { panic!("expected two rings") };
    assert_eq!(rings.len(), 2);
    assert!(rings.iter().all(|ring| ring.len() == 4 && signed_area(ring) > 0.0));
    assert!(computed.chunks[&[-2, 0]].revision > revision);
    let revision = computed.chunks[&[-2, 0]].revision;
    app.world.get_mut::<TilemapCollider2D>(layer).unwrap().geometry_mode = TileColliderGeometryMode::OutlinePolylines;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap().chunks[&[-2, 0]].revision, revision);

    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [0.0, 1.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(app.world.get::<ComputedTileColliderChunks2D>(layer).is_none());
    assert!(solid_cell_outlines(&app.world, layer).is_none());
    assert!(app.world.get::<TilemapShadowOutlines2D>(layer).is_none());
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().occupied_count(), 36);
}

#[cfg(feature = "physics-2d")]
mod navigation;

const RULE_TILE_PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 66, 255, 1, 15, 249, 3, 253, 133, 17, 153, 118, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("me-tile-physics-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn tile(&self, name: &str, collision: TileCollision) -> TileRef {
        let tile_path = format!("assets/{name}.tile.ron");
        let meta = AssetMeta::for_path(&tile_path, ImporterKind::Tile);
        self.write_tile(&tile_path, collision);
        meta.write(&self.0.join(&tile_path)).unwrap();
        TileRef { tile_guid: meta.guid, tile_path }
    }

    fn write_tile(&self, path: &str, collision: TileCollision) {
        let sprite_path = "assets/missing.png";
        let guid = AssetMeta::for_path(sprite_path, ImporterKind::Sprite).guid;
        let mut tile = TileAsset::new(SpriteKey { guid, slice_id: 7 }, sprite_path);
        tile.collision = collision;
        fs::write(self.0.join(path), ron::to_string(&tile).unwrap()).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn fixture(project: &Project, mode: TileColliderGeometryMode, cells: impl IntoIterator<Item = [i32; 2]>) -> (App, Entity, Entity, TileRef) {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(TilemapPhysicsPlugin);
    set_tilemap_physics_project(&mut app.world, &project.0, 0);
    let tile = project.tile("solid", TileCollision::SolidCell);
    let mut map = Tilemap::default();
    for [x, y] in cells { map.set_tile(CellCoord::new(x, y), Some(tile.clone())).unwrap(); }
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY)).id();
    let layer = app.world.spawn((map, ParentEntity(grid), TilemapCollider2D { geometry_mode: mode, friction: 0.0, ..Default::default() })).id();
    (app, grid, layer, tile)
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource::<PhysicsWorld2D>() }

fn ray(app: &App, origin: Vec2, direction: Vec2) -> Option<(Entity, Vec2)> {
    physics(app).raycast(origin, direction, 30.0, false, QueryFilter2D { include_sensors: true, ..Default::default() })
        .map(|hit| (hit.entity, hit.point))
}

fn edit(app: &mut App, layer: Entity, [x, y]: [i32; 2], tile: Option<TileRef>) {
    assert!(app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(CellCoord::new(x, y), tile).unwrap());
}

#[test]
fn merges_width_before_height_in_a_negative_chunk() {
    let project = Project::new();
    let (mut app, _, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[-16, -16], [-15, -16], [-16, -15], [-16, -14]]);
    sync_bodies_and_colliders_2d(&mut app.world);
    let computed = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap();
    assert_eq!(computed.chunks[&[-1, -1]].shape, TileChunkCollisionShape2D::Rectangles(vec![
        ([-15.0, -15.5], [1.0, 0.5]), ([-15.5, -14.0], [0.5, 1.0]),
    ]));
    assert_eq!(ray(&app, Vec2::new(-15.5, -12.0), Vec2::NEG_Y), Some((layer, Vec2::new(-15.5, -13.0))));
    assert!(physics(&app).intersect_point(Vec2::new(-14.5, -14.5), QueryFilter2D::default()).is_empty());
}

#[test]
fn refreshes_only_chunks_whose_tile_collision_changes() {
    let project = Project::new();
    let (mut app, _, layer, solid) = fixture(&project, TileColliderGeometryMode::MergedRects, [[-1, 0], [0, 0]]);
    let other = project.tile("other", TileCollision::SolidCell);
    let decorative = project.tile("decorative", TileCollision::None);
    edit(&mut app, layer, [16, 0], Some(other.clone()));
    edit(&mut app, layer, [1, 0], Some(decorative));
    edit(&mut app, layer, [-1, 0], Some(TileRef { tile_path: "assets/stale.tile.ron".into(), ..solid.clone() }));
    // A missing GUID must not resolve a different valid Tile at its path hint.
    let missing = AssetMeta::for_path("assets/missing.tile.ron", ImporterKind::Tile).guid;
    edit(&mut app, layer, [2, 0], Some(TileRef { tile_guid: missing, tile_path: other.tile_path.clone() }));
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = |app: &App, x| physics(app).chunk_collider_handle(layer, [x, 0]);
    let (left, right, far) = (handle(&app, -1).unwrap(), handle(&app, 0).unwrap(), handle(&app, 1).unwrap());
    assert_eq!(ray(&app, Vec2::new(-0.5, 2.0), Vec2::NEG_Y).unwrap().0, layer);
    for x in [1.5, 2.5] { assert!(ray(&app, Vec2::new(x, 2.0), Vec2::NEG_Y).is_none()); }

    edit(&mut app, layer, [-1, 0], Some(solid.clone()));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(handle(&app, -1), Some(left));

    edit(&mut app, layer, [1, 0], Some(solid.clone()));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(handle(&app, -1), Some(left));
    assert_ne!(handle(&app, 0), Some(right));
    assert_eq!(handle(&app, 1), Some(far));

    fs::remove_file(AssetMeta::sidecar_path(&project.0.join(&solid.tile_path))).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 1);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!((handle(&app, -1), handle(&app, 0), handle(&app, 1)), (None, None, Some(far)));
    assert!(ray(&app, Vec2::new(-0.5, 2.0), Vec2::NEG_Y).is_none());

    AssetMeta::for_path(&solid.tile_path, ImporterKind::Tile).write(&project.0.join(&solid.tile_path)).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 2);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(ray(&app, Vec2::new(1.5, 2.0), Vec2::NEG_Y).unwrap().0, layer);
    assert_eq!(handle(&app, 1), Some(far));
}

#[test]
fn solid_tiles_ignore_transparent_sprites_and_missing_atlas_pages() {
    let project = Project::new();
    let (mut app, _, layer, tile) = fixture(&project, TileColliderGeometryMode::MergedRects, [[0, 0]]);
    let sprite_path = "assets/transparent.png";
    let atlas_path = "assets/transparent.spriteatlas.ron";
    let sprite = AssetMeta::for_path(sprite_path, ImporterKind::Sprite);
    let key = SpriteKey { guid: sprite.guid, slice_id: 0 };
    // One transparent RGBA pixel.
    let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0bIDAT\x78\x9c\x63\x60\x00\x02\x00\x00\x05\x00\x01\x7a\x5e\xab\x3f\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    fs::write(project.0.join(sprite_path), png).unwrap();
    sprite.write(&project.0.join(sprite_path)).unwrap();
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: sprite.guid, path: sprite_path.into(), slice_id: 0 }], ..Default::default() }
        .write(&project.0.join(atlas_path)).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&project.0.join(atlas_path)).unwrap();
    let mut asset = TileAsset::new(key, sprite_path);
    asset.collision = TileCollision::SolidCell;
    asset.tint[3] = 0.0;
    let tile_path = project.0.join(&tile.tile_path);
    let tile_bytes = ron::to_string(&asset).unwrap();
    fs::write(&tile_path, &tile_bytes).unwrap();
    bake_sprite_atlases(&project.0, false).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let atlas = SpriteAtlasCatalog::open(&project.0, &sprites).unwrap();
    let (manifest, region) = atlas.lookup(key).unwrap();
    let page = region.page_index;
    assert!(atlas.load_page(manifest, page).is_ok());

    app.world.entity_mut(layer).insert(TrackSolidCellOutlines2D);
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).chunk_collider_handle(layer, [0, 0]).unwrap();
    let revision = solid_cell_outlines(&app.world, layer).unwrap().chunks()[&[0, 0]].revision;
    fs::remove_file(atlas.page_path(manifest, page).unwrap()).unwrap();
    assert!(atlas.load_page(manifest, page).is_err());
    set_tilemap_physics_project(&mut app.world, &project.0, 1);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).chunk_collider_handle(layer, [0, 0]), Some(handle));

    fs::remove_file(project.0.join(sprite_path)).unwrap();
    assert!(asset.resolve_sprite(&SpriteAssetIndex::scan(&project.0).unwrap()).is_err());
    set_tilemap_physics_project(&mut app.world, &project.0, 2);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).chunk_collider_handle(layer, [0, 0]), Some(handle));
    assert_eq!(solid_cell_outlines(&app.world, layer).unwrap().chunks()[&[0, 0]].revision, revision);

    fs::remove_file(&tile_path).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 3);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(physics(&app).chunk_collider_handle(layer, [0, 0]).is_none());
    assert!(solid_cell_outlines(&app.world, layer).is_none());
    fs::write(&tile_path, tile_bytes).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 4);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(ray(&app, Vec2::new(0.5, 2.0), Vec2::NEG_Y).unwrap().0, layer);
    assert!(solid_cell_outlines(&app.world, layer).unwrap().chunks()[&[0, 0]].revision > revision);
}

#[test]
fn outlines_keep_holes_and_reassign_owners_on_split_and_merge() {
    let project = Project::new();
    let ring = (-2..=1).flat_map(|y| (-2..=1).map(move |x| [x, y])).filter(|[x, y]| [-2, 1].contains(x) || [-2, 1].contains(y));
    let (mut app, _, layer, tile) = fixture(&project, TileColliderGeometryMode::OutlinePolylines, ring.chain([[64, 0]]));
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = |app: &App, coords| physics(app).chunk_collider_handle(layer, coords);
    let far = handle(&app, [4, 0]).unwrap();
    let first = handle(&app, [-1, -1]).unwrap();
    assert_eq!(physics(&app).collider_handles(layer).count(), 2);
    let computed = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap();
    let TileChunkCollisionShape2D::Polylines(rings) = &computed.chunks[&[-1, -1]].shape else { panic!("expected polylines") };
    assert_eq!(rings.iter().map(Vec::len).collect::<Vec<_>>(), [4, 4]);
    // Inside the bottom strip, ray passes across X=0 with no shared edge.
    assert_eq!(ray(&app, Vec2::new(-1.5, -1.5), Vec2::X), Some((layer, Vec2::new(2.0, -1.5))));
    assert_eq!(ray(&app, Vec2::new(-0.5, -0.5), Vec2::NEG_Y), Some((layer, Vec2::new(-0.5, -1.0))));

    for y in [-2, 1] { edit(&mut app, layer, [-1, y], None); }
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_ne!(handle(&app, [-1, -1]), Some(first));
    assert!(handle(&app, [0, -1]).is_some());
    assert_eq!(handle(&app, [4, 0]), Some(far));
    assert_eq!(physics(&app).collider_handles(layer).count(), 3);

    for y in [-2, 1] { edit(&mut app, layer, [-1, y], Some(tile.clone())); }
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, [0, -1]).is_none());
    assert_eq!(handle(&app, [4, 0]), Some(far));
    assert_eq!(physics(&app).collider_handles(layer).count(), 2);
}

#[test]
fn each_ring_uses_its_own_lowest_boundary_chunk() {
    let project = Project::new();
    let cells = (0..20).flat_map(|y| (-1..20).map(move |x| [x, y])).filter(|&cell| cell != [18, 18]);
    let (mut app, _, layer, solid) = fixture(&project, TileColliderGeometryMode::OutlinePolylines, cells);
    sync_bodies_and_colliders_2d(&mut app.world);
    let outlines = solid_cell_outlines(&app.world, layer).unwrap();
    assert_eq!(outlines.chunks().keys().copied().collect::<Vec<_>>(), [[-1, 0], [1, 1]]);
    assert!(signed_area(&outlines.chunks()[&[-1, 0]].rings[0]) > 0.0);
    assert!(signed_area(&outlines.chunks()[&[1, 1]].rings[0]) < 0.0);
    let outer = physics(&app).chunk_collider_handle(layer, [-1, 0]).unwrap();
    assert!(physics(&app).chunk_collider_handle(layer, [1, 1]).is_some());

    edit(&mut app, layer, [18, 18], Some(solid));
    app.tick(1.0 / 60.0);
    assert_eq!(physics(&app).chunk_collider_handle(layer, [-1, 0]), Some(outer));
    assert!(physics(&app).chunk_collider_handle(layer, [1, 1]).is_none());
    assert_eq!(solid_cell_outlines(&app.world, layer).unwrap().chunks().len(), 1);
}

fn signed_area(ring: &[[f32; 2]]) -> f32 {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f32>() * 0.5
}

#[test]
fn lighting_can_read_versioned_world_rings_without_a_collider() {
    let project = Project::new();
    let (mut app, grid, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[-1, 0], [0, 0]]);
    app.world.entity_mut(layer).remove::<TilemapCollider2D>().insert(TrackSolidCellOutlines2D);
    refresh_tilemap_geometry(&mut app.world);
    let outlines = solid_cell_outlines(&app.world, layer).unwrap();
    let chunk = &outlines.chunks()[&[-1, 0]];
    assert_eq!(outlines.chunks().len(), 1);
    assert_eq!(chunk.rings[0].len(), 4);
    assert_eq!(signed_area(&outlines.world_ring(&chunk.rings[0])), 2.0);
    let original = chunk.revision;
    assert!(app.world.get::<ComputedTileColliderChunks2D>(layer).is_none());

    refresh_tilemap_geometry(&mut app.world);
    assert_eq!(solid_cell_outlines(&app.world, layer).unwrap().chunks()[&[-1, 0]].revision, original);
    app.world.entity_mut(grid).insert(LocalTransform::from_trs(Vec3::X, Quat::IDENTITY, Vec3::new(-2.0, 3.0, 1.0)));
    refresh_tilemap_geometry(&mut app.world);
    let outlines = solid_cell_outlines(&app.world, layer).unwrap();
    let chunk = &outlines.chunks()[&[-1, 0]];
    assert!(chunk.revision > original);
    assert_eq!(signed_area(&outlines.world_ring(&chunk.rings[0])), 12.0);

    app.world.entity_mut(layer).remove::<TrackSolidCellOutlines2D>();
    refresh_tilemap_geometry(&mut app.world);
    assert!(solid_cell_outlines(&app.world, layer).is_none());
}

#[test]
fn replacing_a_tilemap_rechecks_equal_chunk_revisions() {
    let project = Project::new();
    let (mut app, _, layer, solid) = fixture(&project, TileColliderGeometryMode::MergedRects, [[0, 0], [16, 0]]);
    sync_bodies_and_colliders_2d(&mut app.world);
    let far = physics(&app).chunk_collider_handle(layer, [1, 0]);
    let mut replacement = Tilemap::default();
    replacement.set_tile(CellCoord::new(1, 0), Some(solid.clone())).unwrap();
    replacement.set_tile(CellCoord::new(16, 0), Some(solid)).unwrap();
    assert_eq!(replacement.chunk([0, 0]).unwrap().revision(), app.world.get::<Tilemap>(layer).unwrap().chunk([0, 0]).unwrap().revision());
    app.world.entity_mut(layer).insert(replacement);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(ray(&app, Vec2::new(0.5, 2.0), Vec2::NEG_Y).is_none());
    assert_eq!(ray(&app, Vec2::new(1.5, 2.0), Vec2::NEG_Y).unwrap().0, layer);
    assert!(far.is_some());
    assert_eq!(physics(&app).chunk_collider_handle(layer, [1, 0]), far);
}

#[test]
fn isometric_and_rectangular_outlines_keep_exactly_the_exposed_edges() {
    for layout in [GridLayout2D::Rectangular, GridLayout2D::Isometric] { check_three_by_three_outlines(layout); }
}

fn check_three_by_three_outlines(layout: GridLayout2D) {
    for pattern in 1u16..(1 << 9) {
        let cells: Vec<_> = (0..9).filter(|&index| pattern & (1 << index) != 0)
            .map(|index| CellCoord::new(index % 3, index / 3)).collect();
        let mut outlines = Outlines::default();
        outlines.update(&cells, layout, |cell| cells.contains(&cell));
        let Some(rings) = outlines.lattice_rings([0, 0]) else { panic!("pattern {pattern}") };
        type Edge = ([i32; 2], [i32; 2]);
        let mut actual: HashSet<Edge> = HashSet::new();
        for ring in rings {
            assert!(ring.len() >= 4);
            if layout == GridLayout2D::Isometric { assert_eq!(ring.iter().collect::<HashSet<_>>().len(), ring.len(), "pattern {pattern}"); }
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let [mut x, mut y] = *a;
                let [end_x, end_y] = *b;
                let [dx, dy] = [(end_x - x).signum(), (end_y - y).signum()];
                assert_eq!(dx.abs() + dy.abs(), 1);
                while [x, y] != [end_x, end_y] {
                    assert!(actual.insert(([x, y], [x + dx, y + dy])), "pattern {pattern}");
                    x += dx;
                    y += dy;
                }
            }
        }
        let mut expected = HashSet::new();
        for &cell in &cells {
            let CellCoord { x, y } = cell;
            let corners = [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]];
            for (edge, offset) in [[0, -1], [1, 0], [0, 1], [-1, 0]].into_iter().enumerate() {
                if !cells.contains(&cell.offset(offset).unwrap()) { expected.insert((corners[edge], corners[(edge + 1) % 4])); }
            }
        }
        assert_eq!(actual, expected, "pattern {pattern}");
    }
}

#[test]
fn live_grid_transform_and_invalidation_are_visible_at_zero_steps() {
    for mode in [TileColliderGeometryMode::MergedRects, TileColliderGeometryMode::OutlinePolylines] {
        check_live_grid_transform(mode);
    }
}

fn check_live_grid_transform(mode: TileColliderGeometryMode) {
    let project = Project::new();
    let (mut app, grid, layer, _) = fixture(&project, mode, [[-1, 0]]);
    let ancestor = app.world.spawn(LocalTransform::from_trs(Vec3::new(3.0, 5.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 1.0))).id();
    app.world.entity_mut(grid).insert(ParentEntity(ancestor));
    app.world.get_mut::<TilemapCollider2D>(layer).unwrap().offset = [0.25, 0.25];
    let cast = |app: &App| ray(app, Vec2::new(1.0, 7.0), Vec2::NEG_Y);
    sync_edit_tilemap_physics(&mut app.world);
    let (entity, point) = cast(&app).unwrap();
    assert_eq!(entity, layer);
    assert!(point.abs_diff_eq(Vec2::new(1.0, 6.5), 0.0001), "{point}");
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [2.0, 1.0];
    sync_edit_tilemap_physics(&mut app.world);
    let (entity, point) = ray(&app, Vec2::new(1.0, 9.0), Vec2::NEG_Y).unwrap();
    assert_eq!(entity, layer);
    assert!(point.abs_diff_eq(Vec2::new(1.0, 8.5), 0.0001), "{point}");
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [1.0; 2];
    sync_edit_tilemap_physics(&mut app.world);
    let first = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap().chunks[&[-1, 0]].revision;

    app.world.get_mut::<LocalTransform>(grid).unwrap().rotation = Quat::from_rotation_z(0.2).to_array();
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_none());
    app.world.get_mut::<LocalTransform>(grid).unwrap().rotation = Quat::IDENTITY.to_array();
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_some());

    app.world.entity_mut(ancestor).insert(SceneActive(false));
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_none());
    assert!(app.world.get::<ComputedTileColliderChunks2D>(layer).is_none());
    app.world.entity_mut(ancestor).insert(SceneActive(true));
    sync_edit_tilemap_physics(&mut app.world);
    assert_eq!(cast(&app).unwrap().0, layer);
    assert!(app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap().chunks[&[-1, 0]].revision > first);

    app.world.entity_mut(layer).insert(LocalTransform::from_translation(Vec3::X));
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_none());
    app.world.entity_mut(layer).insert(LocalTransform::IDENTITY);
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_some());

    app.world.get_mut::<Tilemap>(layer).unwrap().enabled = false;
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_none());
    app.world.get_mut::<Tilemap>(layer).unwrap().enabled = true;
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_some());
    app.world.entity_mut(layer).remove::<TilemapCollider2D>();
    sync_edit_tilemap_physics(&mut app.world);
    assert!(cast(&app).is_none());
    assert!(app.world.get::<ComputedTileColliderChunks2D>(layer).is_none());

    app.world.entity_mut(layer).insert(TilemapCollider2D { geometry_mode: mode, ..Default::default() });
    sync_edit_tilemap_physics(&mut app.world);
    assert_eq!(physics(&app).collider_handles(layer).count(), 1);
    let empty = crate::capture_scene_snapshot(&mut World::new(), "Empty");
    crate::restore_scene_snapshot(&mut app.world, &empty);
    sync_edit_tilemap_physics(&mut app.world);
    assert_eq!(physics(&app).collider_count(), 0);
    assert!(app.world.resource::<TilePhysicsAssets>().layers.is_empty());
}

#[test]
fn snapshot_reentry_rebuilds_geometry_on_the_restored_entity() {
    let project = Project::new();
    let (mut app, grid, layer, _) = fixture(&project, TileColliderGeometryMode::OutlinePolylines, [[-1, 0], [0, 0]]);
    sync_bodies_and_colliders_2d(&mut app.world);
    let previous = app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap().chunks[&[-1, 0]].revision;
    let grid_authoring = *app.world.get::<Grid2D>(grid).unwrap();
    let tile_authoring = app.world.get::<Tilemap>(layer).unwrap().clone();
    let snapshot = crate::capture_scene_snapshot(&mut app.world, "Tilemap reentry");
    edit(&mut app, layer, [-1, 0], None);
    app.tick(1.0 / 60.0);

    let restored = crate::restore_scene_snapshot(&mut app.world, &snapshot);
    let restored_grid = restored[&grid.to_bits()];
    let restored_layer = restored[&layer.to_bits()];
    // Supply the Tilemap authoring records through the grid/scene integration boundary.
    app.world.entity_mut(restored_grid).insert(grid_authoring);
    app.world.entity_mut(restored_layer).insert(tile_authoring);
    assert_ne!(restored_layer, layer);
    assert!(app.world.get::<ComputedTileColliderChunks2D>(restored_layer).is_none());
    app.tick(1.0 / 60.0);
    assert_eq!(ray(&app, Vec2::new(-0.5, 2.0), Vec2::NEG_Y).unwrap().0, restored_layer);
    assert!(app.world.get::<ComputedTileColliderChunks2D>(restored_layer).unwrap().chunks[&[-1, 0]].revision > previous);
    assert_eq!(app.world.resource::<TilePhysicsAssets>().layers.len(), 1);
}

#[test]
fn crossing_generated_seams_keeps_one_collision_for_both_modes() {
    for mode in [TileColliderGeometryMode::MergedRects, TileColliderGeometryMode::OutlinePolylines] {
        let project = Project::new();
        let (mut app, _, layer, _) = fixture(&project, mode, (-5..=5).map(|x| [x, -1]));
        let slider = app.world.spawn((LocalTransform::from_translation(Vec3::new(-2.0, 0.5, 0.0)),
            RigidBody2D { linear_velocity: [2.0, 0.0], lock_rotation: true, ..Default::default() },
            Collider2D { shape: ColliderShape2D::Ball { radius: 0.5 }, friction: 0.0, restitution: 0.0, ..Default::default() })).id();

        let (mut enters, mut exits) = (0, 0);
        for step in 0..110 {
            if step == 5 { edit(&mut app, layer, [-5, -1], None); }
            app.tick(1.0 / 60.0);
            for event in &app.world.resource::<PhysicsEvents2D>().collisions {
                assert!([event.entity_a, event.entity_b].contains(&layer));
                assert!([event.entity_a, event.entity_b].contains(&slider));
                match event.kind {
                    PhysicsEventKind::Enter => enters += 1,
                    PhysicsEventKind::Exit => exits += 1,
                }
            }
        }
        let [x, y, _] = app.world.get::<LocalTransform>(slider).unwrap().translation;
        assert!(x > 1.5 && (y - 0.5).abs() < 0.05, "{mode:?}: ({x}, {y})");
        assert_eq!((enters, exits), (1, 0), "{mode:?}");
    }
}

#[test]
fn overlapping_two_chunk_sensors_keeps_one_entity_pair_until_the_last_exit() {
    let project = Project::new();
    let (mut app, _, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[-1, 0], [0, 0]]);
    app.world.get_mut::<TilemapCollider2D>(layer).unwrap().is_sensor = true;
    let other = app.world.spawn((LocalTransform::from_translation(Vec3::new(-0.5, 0.5, 0.0)),
        RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() })).id();
    for (x, expected) in [(-0.5, Some(PhysicsEventKind::Enter)), (0.0, None), (0.5, None), (2.0, Some(PhysicsEventKind::Exit))] {
        app.world.get_mut::<LocalTransform>(other).unwrap().translation[0] = x;
        let mut events = Vec::new();
        for _ in 0..2 {
            app.tick(1.0 / 60.0);
            events.extend_from_slice(&app.world.resource::<PhysicsEvents2D>().triggers);
        }
        assert_eq!(events.len(), usize::from(expected.is_some()), "x={x}");
        if let Some(kind) = expected { assert_eq!(events[0], me_physics::TriggerEvent2D { kind, sensor: layer, other }); }
    }
}

#[test]
fn outline_owner_transfer_keeps_trigger_contact_and_disable_emits_one_exit() {
    let project = Project::new();
    let (mut app, _, layer, _) = fixture(&project, TileColliderGeometryMode::OutlinePolylines, [[-1, 0], [0, 0], [1, 0]]);
    app.world.get_mut::<TilemapCollider2D>(layer).unwrap().is_sensor = true;
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let other = app.world.spawn((LocalTransform::from_translation(Vec3::new(1.5, 0.1, 0.0)),
        RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() })).id();
    app.tick(1.0 / 60.0);
    let events = |app: &App| app.world.resource::<PhysicsEvents2D>().triggers.clone();
    assert_eq!(events(&app), [me_physics::TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: layer, other }]);
    edit(&mut app, layer, [-1, 0], None);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(physics(&app).chunk_collider_handle(layer, [0, 0]).is_some());
    assert!(physics(&app).chunk_collider_handle(layer, [-1, 0]).is_none());
    assert_eq!(events(&app).len(), 1);
    app.tick(1.0 / 60.0);
    assert!(events(&app).is_empty());
    app.world.get_mut::<TilemapCollider2D>(layer).unwrap().enabled = false;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(events(&app), [me_physics::TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor: layer, other }]);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(events(&app).len(), 1);
}

#[test]
fn rule_tile_collision_tracks_cross_chunk_neighbors_and_damaged_output() {
    use me_asset::{NeighborCondition, RuleTileAsset, SpriteMode};
    let project = Project::new();
    let (mut app, _, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[16, 0]]);
    app.world.entity_mut(layer).insert(TrackSolidCellOutlines2D);
    let sprite_path = "assets/ground.png";
    let source = project.0.join(sprite_path);
    fs::write(&source, RULE_TILE_PNG).unwrap();
    let mut sprite = AssetMeta::for_path(sprite_path, ImporterKind::Sprite);
    sprite.sprite.mode = SpriteMode::Multiple;
    let empty = sprite.sprite.add_slice("Empty".into(), [0, 0, 1, 1]).unwrap();
    let solid = sprite.sprite.add_slice("Solid".into(), [1, 0, 1, 1]).unwrap();
    sprite.write(&source).unwrap();
    let mut rule = RuleTileAsset::new(SpriteKey { guid: sprite.guid, slice_id: empty }, sprite_path);
    rule.add_rule().unwrap();
    rule.rules[0].neighbors[4] = NeighborCondition::MatchGroup("ground".into());
    rule.rules[0].sprite_slice_id = solid;
    rule.rules[0].collision_override = Some(TileCollision::SolidCell);
    let rule = rule.create(&project.0, "assets/ground.ruletile.ron").unwrap();
    let tile = TileRef { tile_guid: rule.meta.guid, tile_path: rule.relative };
    let mut support = RuleTileAsset::new(SpriteKey { guid: sprite.guid, slice_id: empty }, sprite_path);
    support.match_group = "ground".into();
    let support_asset = support.create(&project.0, "assets/support.ruletile.ron").unwrap();
    let neighbor = TileRef { tile_guid: support_asset.meta.guid, tile_path: support_asset.relative };
    edit(&mut app, layer, [-1, 0], Some(tile));
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = |app: &App, x| physics(app).chunk_collider_handle(layer, [x, 0]);
    let far = handle(&app, 1).unwrap();
    assert!(handle(&app, -1).is_none());
    edit(&mut app, layer, [0, 0], Some(neighbor.clone()));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_some());
    assert!(solid_cell_outlines(&app.world, layer).unwrap().chunks().contains_key(&[-1, 0]));
    assert!(handle(&app, 0).is_none());
    edit(&mut app, layer, [0, 0], None);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_none());
    edit(&mut app, layer, [0, 0], Some(neighbor.clone()));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_some());

    support.match_group.clear();
    support.update(&project.0, &neighbor.tile_path, neighbor.tile_guid).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 1);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_none());
    assert_eq!(handle(&app, 1), Some(far));
    support.match_group = "ground".into();
    support.update(&project.0, &neighbor.tile_path, neighbor.tile_guid).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 2);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_some());

    sprite.sprite.slices.retain(|slice| slice.id != solid);
    sprite.write(&source).unwrap();
    set_tilemap_physics_project(&mut app.world, &project.0, 3);
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(handle(&app, -1).is_none());
    assert!(!solid_cell_outlines(&app.world, layer).unwrap().chunks().contains_key(&[-1, 0]));
    assert_eq!(handle(&app, 1), Some(far));
}
