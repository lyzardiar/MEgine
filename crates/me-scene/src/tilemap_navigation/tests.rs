use super::*;
use me_base::AssetGuid;
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform, tilemap::{CellCoord, Grid2D, GridLayout2D, TileRef, Tilemap, layer_grid_geometry}};
use me_physics::{Collider2D, ColliderShape2D, RigidBody2D, SceneLayer, sync_bodies_and_colliders_2d};
use me_script::ScriptNavPathStatus2D::*;

fn fixture(layout: GridLayout2D, cells: impl IntoIterator<Item = [i32; 2]>) -> (me_app::App, Entity) {
    let mut app = me_app::App::new();
    app.add_plugin(me_physics::PhysicsPlugin);
    let grid = app.world.spawn((Grid2D::preset(layout), LocalTransform::IDENTITY, WorldTransform::default())).id();
    let mut map = Tilemap::default();
    let tile = TileRef { tile_guid: AssetGuid::from_bytes([1; 16]), tile_path: "painted.tile.ron".into() };
    for [x, y] in cells { map.set_tile(CellCoord::new(x, y), Some(tile.clone())).unwrap(); }
    let layer = app.world.spawn((ParentEntity(grid), LocalTransform::IDENTITY, map)).id();
    (app, layer)
}

fn query(world: &World, tilemap: Entity, min_cell: [i32; 2], max_cell: [i32; 2]) -> ScriptNavPathQuery2D {
    let geometry = layer_grid_geometry(world, tilemap).unwrap();
    let center = |[x, y]: [i32; 2]| geometry.cell_world_center(CellCoord::new(x, y)).unwrap().truncate().to_array();
    ScriptNavPathQuery2D { tilemap, start: center(min_cell), goal: center(max_cell), min_cell, max_cell, radius: 0.0, obstacle_layer_mask: u32::MAX, max_expansions: ScriptNavPathQuery2D::DEFAULT_MAX_EXPANSIONS, exclude_entity: None }
}

#[test]
fn faces_only_across_negative_chunks_in_each_layout() {
    for layout in [GridLayout2D::Rectangular, GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
        let (app, tilemap) = fixture(layout, (-2..=1).flat_map(|y| (-17..=1).map(move |x| [x, y])));
        let query = query(&app.world, tilemap, [-17, -2], [1, 1]);
        let result = find_path_2d(&app.world, query);
        assert_eq!(result.status, Found, "{layout:?}");
        assert_eq!(result, find_path_2d(&app.world, query));
        assert_eq!(result.cells.first(), Some(&query.min_cell));
        assert_eq!(result.cells.last(), Some(&query.max_cell));
        assert_eq!(result.waypoints.first(), Some(&query.start));
        assert_eq!(result.waypoints.last(), Some(&query.goal));
        assert!(result.cells.windows(2).all(|pair| layout.face_neighbors(CellCoord::new(pair[0][0], pair[0][1])).any(|cell| [cell.x, cell.y] == pair[1])));
        assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { max_expansions: 1, ..query }).status, BudgetExceeded);
    }
}

#[test]
fn static_thin_wall_blocks_edges_while_dynamic_and_sensor_colliders_do_not() {
    let (mut app, tilemap) = fixture(GridLayout2D::Rectangular, [[0, 0], [1, 0], [2, 0]]);
    let query = query(&app.world, tilemap, [0, 0], [2, 0]);
    let pose = LocalTransform { translation: [1.0, 0.5, 0.0], ..LocalTransform::IDENTITY };
    let shape = ColliderShape2D::Cuboid { half_extents: [0.01, 0.45] };
    app.world.spawn((pose, Collider2D { shape: shape.clone(), is_sensor: true, ..Default::default() }));
    app.world.spawn((pose, Collider2D { shape: shape.clone(), ..Default::default() }, RigidBody2D::default()));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(find_path_2d(&app.world, query).status, Found);
    let wall = app.world.spawn((pose, Collider2D { shape, ..Default::default() }, SceneLayer(31))).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(find_path_2d(&app.world, query).status, Unreachable);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { obstacle_layer_mask: 1, ..query }).status, Found);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { exclude_entity: Some(wall), ..query }).status, Found);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { start: [1.005, 0.5], ..query }).status, InvalidStart);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { start: [0.9, 0.5], radius: 0.1, ..query }).status, InvalidStart);
}

#[test]
fn sparse_cells_and_invalid_bounds_return_explicit_statuses() {
    let (app, tilemap) = fixture(GridLayout2D::Rectangular, [[0, 0], [2, 0]]);
    let query = query(&app.world, tilemap, [0, 0], [2, 0]);
    assert_eq!(find_path_2d(&app.world, query).status, Unreachable);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { goal: [1.5, 0.5], ..query }).status, InvalidGoal);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { max_cell: [128, 0], ..query }).status, InvalidOptions);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { min_cell: [1, 0], ..query }).status, InvalidStart);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { radius: f32::NAN, ..query }).status, InvalidOptions);
    assert_eq!(find_path_2d(&app.world, ScriptNavPathQuery2D { start: [f32::INFINITY, 0.0], ..query }).status, InvalidStart);
    let point = [0.25, 0.25];
    let result = find_path_2d(&app.world, ScriptNavPathQuery2D { start: point, goal: point, ..query });
    assert_eq!(result.status, Found);
    assert_eq!(result.waypoints, [point]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn quickjs_ctx_returns_immutable_paths_from_the_production_host() {
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, end_play_session};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), content_blake3: [13; 32], source_map_v3: None, executable_js: r#"
                export default { onAwake(ctx) {
                    const options = {minCell: [0, 0], maxCell: [2, 0]};
                    const start = [0.25, 0.5], goal = [2.75, 0.5];
                    const path = ctx.findPath2D(ctx.entity, start, goal, options);
                    if (path.status !== 'found' || path.cells.map(p => p.join()).join(';') !== '0,0;1,0;2,0' ||
                        path.waypoints[0].join() !== start.join() || path.waypoints.at(-1).join() !== goal.join() ||
                        ![path, path.cells, path.waypoints, ...path.cells, ...path.waypoints].every(Object.isFrozen)) throw Error('path result');
                    if (ctx.findPath2D(ctx.entity, start, goal, {...options, maxExpansions: 1}).status !== 'budgetExceeded' ||
                        ctx.findPath2D(ctx.entity, [NaN, 0], goal, options).status !== 'invalidStart' ||
                        ctx.findPath2D(ctx.entity, start, goal, {...options, radius: -1}).status !== 'invalidOptions' ||
                        ctx.findPath2D({...ctx.entity, __meWorld: 'foreign'}, start, goal, options).status !== 'invalidTilemap') throw Error('path status');
                    ctx.log.info('path result verified');
                } };
            "#.into() })
        }
    }

    let (mut app, tilemap) = fixture(GridLayout2D::Rectangular, [[0, 0], [1, 0], [2, 0]]);
    app.add_plugin(ScriptPlugin);
    app.world.entity_mut(tilemap).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/path.js".into(), ..Default::default() }], 2));
    let mut options = ScriptSessionOptions::player(".", None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(std::sync::Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();
    let logs: Vec<_> = app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|entry| entry.message).collect();
    assert_eq!(logs, ["path result verified"]);
    end_play_session(&mut app.world);
}
