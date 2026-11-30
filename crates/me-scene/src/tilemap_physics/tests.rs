use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteKey, TileAsset};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::SceneActive;
use me_ecs::tilemap::TileRef;
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsEventKind, PhysicsEvents2D, PhysicsPlugin, PhysicsSettings2D, PhysicsWorld2D, QueryFilter2D, RigidBody2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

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
fn every_three_by_three_outline_keeps_exactly_the_exposed_edges() {
    for pattern in 1u16..(1 << 9) {
        let cells: Vec<_> = (0..9).filter(|&index| pattern & (1 << index) != 0)
            .map(|index| CellCoord::new(index % 3, index / 3)).collect();
        let mut outlines = Outlines::default();
        outlines.update(&cells, |cell| cells.contains(&cell));
        let Some(TileChunkCollisionShape2D::Polylines(rings)) = outlines.shape([0, 0], [1.0; 2]) else { panic!("pattern {pattern}") };
        type Edge = ([i32; 2], [i32; 2]);
        let mut actual: HashSet<Edge> = HashSet::new();
        for ring in rings {
            assert!(ring.len() >= 4);
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let [mut x, mut y] = a.map(|value| value as i32);
                let [end_x, end_y] = b.map(|value| value as i32);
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
    let project = Project::new();
    let (mut app, grid, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[-1, 0]]);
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

    app.world.entity_mut(layer).insert(TilemapCollider2D::default());
    sync_edit_tilemap_physics(&mut app.world);
    assert_eq!(physics(&app).collider_handles(layer).count(), 1);
    let empty = crate::capture_scene_snapshot(&mut World::new(), "Empty");
    crate::restore_scene_snapshot(&mut app.world, &empty);
    sync_edit_tilemap_physics(&mut app.world);
    assert_eq!(physics(&app).collider_count(), 0);
    assert!(app.world.resource::<TilePhysicsAssets>().layers.is_empty());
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
