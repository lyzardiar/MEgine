use std::collections::BTreeMap;

use super::*;
use crate::{NavBakeSettings3D, NavTriangle3D};

#[path = "../tests/support/workstations_geometry.rs"]
mod workstations_geometry;

fn mesh(cells: impl IntoIterator<Item = (u32, u32, [f32; 2])>) -> NavMesh3D {
    let mut baked = BakedNavMesh3D::empty(NavBakeSettings3D::default());
    baked.bounds_max = [4.0, 2.0, 3.0];
    let mut ids = BTreeMap::new();
    let mut edges = BTreeMap::<_, (usize, usize)>::new();
    for (x, z, [low, high]) in cells {
        let (x, z) = (x as f32, z as f32);
        let points = [[x, low, z], [x, low, z + 1.0], [x + 1.0, high, z + 1.0], [x + 1.0, high, z]];
        let indices = points.map(|point| *ids.entry(point.map(f32::to_bits)).or_insert_with(|| {
            let id = baked.vertices.len() as u32;
            baked.vertices.push(point);
            id
        }));
        let id = baked.polygons.len();
        let mut poly = NavPoly3D {
            vertex_indices: indices.to_vec(), neighbors: vec![None; 4], island_id: 0, area_m2: 1.0,
            aabb_min: [x, low.min(high), z], aabb_max: [x + 1.0, low.max(high), z + 1.0],
        };
        for i in 0..4 {
            let (a, b) = (indices[i], indices[(i + 1) % 4]);
            if let Some((other, edge)) = edges.remove(&(b, a)) {
                poly.neighbors[i] = Some(other as u32);
                baked.polygons[other].neighbors[edge] = Some(id as u32);
            } else {
                edges.insert((a, b), (id, i));
            }
        }
        baked.polygons.push(poly);
    }
    baked.island_count = 1;
    NavMesh3D::from_baked(baked)
}

#[test]
fn projection_tie_uses_lowest_poly_id_across_bvh_branches() {
    let mesh = mesh((0..12).rev().map(|i| (0, 0, [i as f32; 2])));
    let point = Vec3::new(0.5, 5.5, 0.5);
    let path = mesh.find_path(point, point, NavQueryOptions3D { query_extents: [0.0, 0.5, 0.0], allow_partial: false });
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert_eq!(path.start_poly, Some(5));
    assert_eq!(path.waypoints, vec![point.with_y(6.0); 2]);
}

#[test]
fn portal_astar_tie_uses_northern_corridor() {
    let mesh = mesh((0..3).flat_map(|z| (0..3).filter(move |&x| (x, z) != (1, 1)).map(move |x| (x, z, [0.0; 2]))));
    let start = Vec3::new(0.25, 0.0, 1.5);
    let end = Vec3::new(2.75, 0.0, 1.5);
    let portals = route::search(&mesh, SurfacePoint { poly: 3, position: start }, SurfacePoint { poly: 4, position: end }).unwrap();
    let sequence: Vec<_> = portals.iter().map(|portal| portal.next_poly).collect();
    assert_eq!(sequence, [0, 1, 2, 4]);
    let path = mesh.find_path(start, end, NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert_eq!(path.waypoints, vec![start, Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 1.0), end]);
    println!("equal-cost portals from 3: {sequence:?}; waypoints: {:?}", path.waypoints);
}

#[test]
fn area_filter_prefers_a_cheaper_corridor_and_excludes_masked_ground() {
    let mut mesh = mesh((0..2).flat_map(|z| (0..3).map(move |x| (x, z, [0.0; 2]))));
    assert!(mesh.set_polygon_area(1, 7));
    assert!(!mesh.set_polygon_area(1, 32));
    assert!(!mesh.set_polygon_area(99, 7));
    let start = Vec3::new(0.25, 0.0, 0.5);
    let end = Vec3::new(2.75, 0.0, 0.5);
    let options = NavQueryOptions3D { query_extents: [0.0; 3], ..Default::default() };
    assert_eq!(mesh.find_path(start, end, options).waypoints, [start, end]);

    let mut filter = NavAreaFilter3D::default();
    assert!(filter.set_area_cost(7, 10.0));
    assert!(!filter.set_area_cost(7, 0.0));
    assert!(!filter.set_area_cost(7, f32::NAN));
    assert_eq!(filter.area_cost(7), Some(10.0));
    for mask in [u32::MAX, 1] {
        filter.set_area_mask(mask);
        let path = mesh.find_path_filtered(start, end, options, &filter);
        assert_eq!(path.status, NavPathStatus3D::Complete);
        assert!(path.waypoints.iter().any(|point| point.z >= 1.0));
    }
    let excluded = Vec3::new(1.5, 0.0, 0.5);
    assert!(mesh.project_point_filtered(excluded, options.query_extents, &filter).is_none());
    assert_eq!(mesh.find_path_filtered(start, excluded, options, &filter).status, NavPathStatus3D::InvalidTarget);
    assert!(mesh.sample_surface_step_filtered(start, end, Some(0), &filter).is_none());
}

#[test]
fn area_filter_partial_stays_in_reachable_ground() {
    let mut mesh = mesh((0..3).map(|x| (x, 0, [0.0; 2])));
    assert!(mesh.set_polygon_area(1, 31));
    let options = NavQueryOptions3D { query_extents: [0.0; 3], allow_partial: true };
    let start = Vec3::new(0.25, 0.0, 0.5);
    let goal = Vec3::new(2.75, 0.0, 0.5);
    let filter = NavAreaFilter3D::new(1);
    let path = mesh.find_path_filtered(start, goal, options, &filter);
    assert_eq!((path.status, path.end_poly), (NavPathStatus3D::Partial, Some(0)));
    assert_eq!(path.waypoints.last(), Some(&Vec3::new(1.0, 0.0, 0.5)));
    assert_eq!(mesh.find_path_filtered(start, goal, options, &NavAreaFilter3D::new(0)).status, NavPathStatus3D::InvalidStart);
}

#[test]
fn three_dimensional_funnel_retains_slope_foot_and_crest() {
    let mesh = mesh((0u32..4).map(|x| (x, 0, [x.saturating_sub(1).min(2) as f32, x.min(2) as f32])));
    let start = Vec3::new(0.25, 0.0, 0.5);
    let end = Vec3::new(3.75, 2.0, 0.5);
    let path = mesh.find_path(start, end, NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert_eq!(path.waypoints, vec![start, Vec3::new(1.0, 0.0, 0.5), Vec3::new(3.0, 2.0, 0.5), end]);
    assert_eq!(mesh.sample_surface_height(Vec3::new(1.5, 0.0, 0.5), Some(0)), Some((1, 0.5)));
}

#[test]
fn runtime_obstacle_detours_inside_one_polygon_and_ignores_an_upper_floor() {
    let mut baked = mesh([(0, 0, [0.0; 2])]).baked().clone();
    baked.settings.agent_radius = 0.05;
    let mesh = NavMesh3D::from_baked(baked);
    let from = Vec3::new(0.1, 0.0, 0.5);
    let to = Vec3::new(0.9, 0.0, 0.5);
    let obstacle = NavObstacle3D { min: Vec3::new(0.4, 0.0, 0.35), max: Vec3::new(0.6, 1.0, 0.65) };
    let query = |obstacles: &[NavObstacle3D]| mesh.find_path_with_obstacles(from, to, NavQueryOptions3D::default(), &[], obstacles);
    let blocked = query(&[obstacle]);
    assert_eq!(blocked.status, NavPathStatus3D::Complete);
    assert_eq!((blocked.start_poly, blocked.end_poly), (Some(0), Some(0)));
    assert!(blocked.waypoints.len() > 2);
    assert!(blocked.waypoints.windows(2).all(|p| !obstacle.blocks_segment(p[0], p[1], mesh.baked().settings)));
    assert_eq!(query(&[NavObstacle3D { min: obstacle.min + 5.0 * Vec3::Y, max: obstacle.max + 5.0 * Vec3::Y }]).waypoints, [from, to]);
    assert_eq!(query(&[]).waypoints, [from, to]);
}

#[test]
fn dynamic_wall_splits_portals_and_partial_path_stops_before_wall() {
    let mesh = mesh((0..4).map(|x| (x, 0, [0.0; 2])));
    let from = Vec3::new(0.25, 0.0, 0.5);
    let to = Vec3::new(3.75, 0.0, 0.5);
    let wall = NavObstacle3D { min: Vec3::new(1.9, 0.0, -0.1), max: Vec3::new(2.1, 1.0, 1.1) };
    let run = |allow_partial| mesh.find_path_with_obstacles(from, to, NavQueryOptions3D { allow_partial, ..Default::default() }, &[], &[wall]);
    assert_eq!(run(false).status, NavPathStatus3D::Unreachable);
    let path = run(true);
    assert_eq!(path.status, NavPathStatus3D::Partial);
    assert!(path.waypoints.last().is_some_and(|point| (point.x - 1.4).abs() < 0.01));
    assert!(path.waypoints.windows(2).all(|p| !wall.blocks_segment(p[0], p[1], mesh.baked().settings)));
}

#[test]
fn n3_paths_follow_the_astar_portals_before_and_after_reload() {
    let baked = crate::bake_navmesh_3d(&workstations_geometry::geometry(false), NavBakeSettings3D::default()).unwrap();
    let archive = NavMeshArchiveV1::from_baked(baked.clone(), [7; 32]);
    let bytes = crate::encode_navmesh(&archive).unwrap();
    let meshes = [NavMesh3D::from_baked(baked), NavMesh3D::from_archive(crate::decode_navmesh(&bytes).unwrap())];
    for (case, x) in [("N3-A1", -45.8), ("N3-A2", -34.2)] {
        let trace = |mesh: &NavMesh3D| {
            let from = Vec3::new(x, 0.0, 4.0);
            let to = Vec3::new(x, 2.0, -3.0);
            let extent = Vec3::from_array(DEFAULT_NAV_QUERY_EXTENTS);
            let start = mesh.project(from, extent).unwrap();
            let end = mesh.project(to, extent).unwrap();
            let portals = route::search(mesh, start, end).unwrap();
            let path = mesh.find_path(from, to, NavQueryOptions3D::default());
            let point_bits = |p: Vec3| p.to_array().map(f32::to_bits);
            let pulled: Vec<_> = funnel::pull(&portals, start, end).iter().map(|p| point_bits(p.position)).collect();
            assert_eq!(path.status, NavPathStatus3D::Complete);
            assert_eq!((path.start_poly, path.end_poly), (Some(start.poly), Some(end.poly)));
            assert_eq!(path.waypoints.iter().copied().map(point_bits).collect::<Vec<_>>(), pulled);
            let sequence: Vec<_> = std::iter::once(start.poly).chain(portals.iter().map(|p| p.next_poly)).collect();
            (sequence, pulled, path.waypoints)
        };
        let (sequence, bits, points) = trace(&meshes[0]);
        let (loaded_sequence, loaded_bits, _) = trace(&meshes[1]);
        assert_eq!((sequence.as_slice(), bits), (loaded_sequence.as_slice(), loaded_bits));
        println!("{case} A* polygon sequence: {sequence:?}; waypoints: {points:?}");
    }
}

#[test]
fn route_scratch_reuse_matches_repeated_queries_deterministically() {
    let cells = (0..6).flat_map(|z| (0..6).filter(move |&x| (x, z) != (2, 2) && (x, z) != (2, 3)).map(move |x| (x, z, [0.0; 2])));
    let nav = mesh(cells);
    let queries = [
        (Vec3::new(0.5, 0.0, 0.5), Vec3::new(5.5, 0.0, 5.5)),
        (Vec3::new(0.5, 0.0, 5.5), Vec3::new(5.5, 0.0, 0.5)),
        (Vec3::new(1.5, 0.0, 2.5), Vec3::new(4.5, 0.0, 2.5)),
        (Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.5)),
    ];
    let extent = Vec3::splat(0.5);
    let baseline: Vec<Option<Vec<u32>>> = queries
        .iter()
        .map(|&(from, to)| {
            let s = nav.project(from, extent).unwrap();
            let e = nav.project(to, extent).unwrap();
            route::search(&nav, s, e).map(|p| p.into_iter().map(|portal| portal.next_poly).collect())
        })
        .collect();
    for _ in 0..8 {
        for (idx, &(from, to)) in queries.iter().enumerate() {
            let s = nav.project(from, extent).unwrap();
            let e = nav.project(to, extent).unwrap();
            let got = route::search(&nav, s, e).map(|p| p.into_iter().map(|portal| portal.next_poly).collect());
            assert_eq!(got, baseline[idx], "route query {idx} drifted after scratch reuse");
        }
    }
}
