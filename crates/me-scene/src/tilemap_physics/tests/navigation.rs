use super::*;

#[test]
fn tilemap_navigation_rejects_points_inside_outline_solids() {
    use me_script::{ScriptNavPathQuery2D, ScriptNavPathStatus2D::*};
    let project = Project::new();
    let (mut app, grid, overlay, _) = fixture(&project, TileColliderGeometryMode::OutlinePolylines, [[-1, 0]]);
    let settings = Grid2D::preset(GridLayout2D::Isometric);
    *app.world.get_mut::<Grid2D>(grid).unwrap() = settings;
    app.world.entity_mut(grid).insert(me_ecs::WorldTransform::IDENTITY);
    let tile = project.tile("floor", TileCollision::None);
    let mut map = Tilemap::default();
    map.set_tile(CellCoord::new(-1, 0), Some(tile)).unwrap();
    let floor = app.world.spawn((map, ParentEntity(grid), LocalTransform::IDENTITY)).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let center = settings.geometry(Mat4::IDENTITY).unwrap().cell_world_center(CellCoord::new(-1, 0)).unwrap().truncate().to_array();
    let query = ScriptNavPathQuery2D { tilemap: floor, start: center, goal: center, min_cell: [-1, 0], max_cell: [-1, 0], radius: 0.0, obstacle_layer_mask: u32::MAX, max_expansions: 1, exclude_entity: None };
    let status = |app: &App| crate::tilemap_navigation::find_path_2d(&app.world, query).status;
    assert_eq!(status(&app), InvalidStart);
    app.world.get_mut::<TilemapCollider2D>(overlay).unwrap().is_sensor = true;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(status(&app), Found);
}
