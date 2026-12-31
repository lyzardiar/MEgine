use std::{collections::BTreeMap, f32::consts::FRAC_PI_4};

use me_base::Vec3;

use super::*;
use crate::{
    MAX_VERTS_PER_POLY, NavAreaFilter3D, NavBakeSettings3D, NavMeshArchiveV1, NavPathStatus3D, NavQueryOptions3D,
    polymesh::add_face,
};

fn grid_baked(cols: u32, rows: u32, cell: f32, height: impl Fn(f32, f32) -> f32) -> BakedNavMesh3D {
    let settings = NavBakeSettings3D { agent_radius: 0.1, agent_height: 2.0, ..Default::default() };
    let mut baked = BakedNavMesh3D::empty(settings);
    baked.bounds_min = [0.0, -1.0, 0.0];
    baked.bounds_max = [cols as f32 * cell, 4.0, rows as f32 * cell];
    let mut ids = BTreeMap::new();
    let mut edges = BTreeMap::<(u32, u32), (usize, usize)>::new();
    for z in 0..rows {
        for x in 0..cols {
            let x0 = x as f32 * cell;
            let z0 = z as f32 * cell;
            let corners = [[x0, z0], [x0, z0 + cell], [x0 + cell, z0 + cell], [x0 + cell, z0]];
            let indices: Vec<u32> = corners
                .into_iter()
                .map(|[cx, cz]| {
                    let pt = [cx, height(cx, cz), cz];
                    *ids.entry(pt.map(f32::to_bits)).or_insert_with(|| {
                        let id = baked.vertices.len() as u32;
                        baked.vertices.push(pt);
                        id
                    })
                })
                .collect();
            let id = baked.polygons.len();
            add_face(&mut baked, indices.clone());
            for i in 0..4 {
                let (a, b) = (indices[i], indices[(i + 1) % 4]);
                if let Some((other, oe)) = edges.remove(&(b, a)) {
                    baked.polygons[id].neighbors[i] = Some(other as u32);
                    baked.polygons[other].neighbors[oe] = Some(id as u32);
                } else {
                    edges.insert((a, b), (id, i));
                }
            }
        }
    }
    crate::polymesh::label_islands(&mut baked);
    baked
}

fn assert_valid_mesh(baked: &BakedNavMesh3D) {
    for poly in &baked.polygons {
        assert!((3..=MAX_VERTS_PER_POLY).contains(&poly.vertex_indices.len()));
        assert_eq!(poly.neighbors.len(), poly.vertex_indices.len());
    }
    let archive = NavMeshArchiveV1::from_baked(baked.clone(), [1; 32]);
    archive.validate().expect("carved navmesh must satisfy archive invariants");
}

fn box_obs(id: u64, center: [f32; 3], half: [f32; 3], yaw: f32) -> NavCarveObstacle3D {
    NavCarveObstacle3D { id, carve: true, shape: NavCarveShape3D::Box { center, half_extents: half, yaw_radians: yaw } }
}

fn cyl_obs(id: u64, center: [f32; 3], radius: f32, half_height: f32, segments: u16) -> NavCarveObstacle3D {
    NavCarveObstacle3D { id, carve: true, shape: NavCarveShape3D::Cylinder { center, radius, half_height, segments } }
}

fn total_area(baked: &BakedNavMesh3D) -> f32 {
    baked.polygons.iter().map(|p| p.area_m2).sum()
}

#[test]
fn clip_box_inside_single_polygon_preserves_area_and_adjacency() {
    let base = grid_baked(1, 1, 10.0, |_, _| 0.0);
    let obs = box_obs(1, [5.0, 0.5, 5.0], [1.0, 0.5, 1.0], 0.0);
    let carved = carve_baked_navmesh_3d(&base, &[obs]);
    assert_valid_mesh(&carved);
    // Expanded half-extents = 1.1 => removed area = (2.2)^2 = 4.84.
    let expected = 100.0 - 2.2 * 2.2;
    assert!((total_area(&carved) - expected).abs() < 1e-3, "got {}", total_area(&carved));
    assert!(carved.polygons.len() >= 4);
    assert_eq!(carved.island_count, 1);
    let mesh = NavMesh3D::from_baked(carved);
    assert!(mesh.project_point(Vec3::new(5.0, 0.0, 5.0), [0.1, 1.0, 0.1]).is_none());
}

#[test]
fn area_filter_tracks_carved_fragments_and_updated_source_areas() {
    let mut base = NavMesh3D::from_baked(grid_baked(2, 1, 10.0, |_, _| 0.0));
    assert!(base.set_polygon_areas(&[7, 11]));
    let mut carver = NavMeshCarver3D::with_runtime_mesh(base, NavCarveSettings3D::default());
    let obstacle = box_obs(1, [9.5, 0.5, 5.0], [1.0, 0.5, 1.0], 0.0);
    assert!(carver.update(&[obstacle], 0.0));
    assert!(carver.mesh().polygons().len() > 2);
    for (poly, area) in carver.mesh().polygons().iter().zip(carver.mesh().polygon_areas()) {
        assert_eq!(*area, if poly.aabb_max[0] <= 10.0 { 7 } else { 11 });
    }
    assert!(carver.set_base_polygon_area(0, 31));
    let point = Vec3::new(5.0, 0.0, 5.0);
    assert!(carver.mesh().project_point_filtered(point, [0.01; 3], &NavAreaFilter3D::new(1 << 31)).is_some());
    assert!(carver.mesh().project_point_filtered(point, [0.01; 3], &NavAreaFilter3D::new(1 << 7)).is_none());
    assert!(carver.update(&[], 0.0));
    assert_eq!(carver.mesh().polygon_areas(), [31, 11]);
}

#[test]
fn clip_rotated_box_and_cylinder_route_around_hole_and_ignore_upper_floor() {
    let base = grid_baked(3, 3, 4.0, |_, _| 0.0);
    let rotated = box_obs(1, [6.0, 0.5, 6.0], [1.2, 0.5, 0.8], FRAC_PI_4);
    let carved = carve_baked_navmesh_3d(&base, &[rotated]);
    assert_valid_mesh(&carved);
    let expected_box = 144.0 - (2.6 * 1.8);
    assert!((total_area(&carved) - expected_box).abs() < 1e-2, "got {}", total_area(&carved));

    let mesh = NavMesh3D::from_baked(carved);
    let path = mesh.find_path(Vec3::new(1.0, 0.0, 6.0), Vec3::new(11.0, 0.0, 6.0), NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!(path.waypoints.len() > 2);
    assert!(path.waypoints.iter().all(|p| (p.x - 6.0).hypot(p.z - 6.0) > 0.7));

    let cyl = cyl_obs(2, [6.0, 0.5, 6.0], 1.0, 0.5, 12);
    let carved_cyl = carve_baked_navmesh_3d(&base, &[cyl]);
    assert_valid_mesh(&carved_cyl);
    let mesh_cyl = NavMesh3D::from_baked(carved_cyl);
    let cpath = mesh_cyl.find_path(Vec3::new(1.0, 0.0, 6.0), Vec3::new(11.0, 0.0, 6.0), NavQueryOptions3D::default());
    assert_eq!(cpath.status, NavPathStatus3D::Complete);
    assert!(cpath.waypoints.iter().all(|p| (p.x - 6.0).hypot(p.z - 6.0) > 1.05));

    let upper = box_obs(3, [6.0, 5.0, 6.0], [2.0, 0.5, 2.0], 0.0);
    assert_eq!(carve_baked_navmesh_3d(&base, &[upper]), base);
}

#[test]
fn path_routes_around_carved_box_and_wall_splits_islands() {
    let base = grid_baked(5, 3, 2.0, |_, _| 0.0);
    let box_mid = box_obs(10, [5.0, 0.5, 3.0], [1.0, 0.5, 1.0], 0.0);
    let carved = carve_baked_navmesh_3d(&base, &[box_mid]);
    assert_valid_mesh(&carved);
    let mesh = NavMesh3D::from_baked(carved);
    let path = mesh.find_path(Vec3::new(0.5, 0.0, 3.0), Vec3::new(9.5, 0.0, 3.0), NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!(path.waypoints.len() > 2);
    let min_x = 3.9;
    let max_x = 6.1;
    let min_z = 1.9;
    let max_z = 4.1;
    for w in &path.waypoints {
        assert!(!(w.x > min_x + 1e-3 && w.x < max_x - 1e-3 && w.z > min_z + 1e-3 && w.z < max_z - 1e-3));
    }

    let wall = box_obs(11, [5.0, 0.5, 3.0], [0.4, 0.5, 4.0], 0.0);
    let split = carve_baked_navmesh_3d(&base, &[wall]);
    assert_valid_mesh(&split);
    assert_eq!(split.island_count, 2);
    let split_mesh = NavMesh3D::from_baked(split);
    let blocked = split_mesh.find_path(Vec3::new(0.5, 0.0, 3.0), Vec3::new(9.5, 0.0, 3.0), NavQueryOptions3D::default());
    assert_eq!(blocked.status, NavPathStatus3D::Unreachable);
}

#[test]
fn removal_restores_original_mesh_exactly_and_slope_height_is_preserved() {
    let base = grid_baked(4, 2, 2.0, |x, _| x * 0.25);
    let mut carver = NavMeshCarver3D::from_base(base.clone());
    assert_eq!(carver.mesh().baked(), &base);

    let obs = box_obs(1, [4.0, 1.5, 2.0], [0.8, 2.0, 0.8], 0.0);
    assert!(carver.update(&[obs], 0.0));
    assert_ne!(carver.mesh().baked(), &base);
    assert_valid_mesh(carver.mesh().baked());
    assert_eq!(carver.mesh().sample_surface_height(Vec3::new(2.0, 0.5, 2.0), None).map(|(_, y)| y), Some(0.5));
    assert_eq!(carver.mesh().sample_surface_height(Vec3::new(6.0, 1.5, 2.0), None).map(|(_, y)| y), Some(1.5));

    assert!(carver.update(&[], 0.0));
    assert_eq!(carver.mesh().baked(), &base);
    assert_eq!(carver.active_count(), 0);
}

#[test]
fn overlapping_obstacles_are_order_independent_and_full_coverage_removes_polygon() {
    let base = grid_baked(3, 3, 2.0, |_, _| 0.0);
    let a = box_obs(1, [2.6, 0.5, 3.0], [0.9, 0.5, 0.9], 0.0);
    let b = box_obs(2, [3.4, 0.5, 3.0], [0.9, 0.5, 0.9], 0.35);
    let c = cyl_obs(3, [3.0, 0.5, 3.4], 0.7, 0.5, 10);

    let ab = carve_baked_navmesh_3d(&base, &[a, b, c]);
    let ba = carve_baked_navmesh_3d(&base, &[c, b, a]);
    assert_valid_mesh(&ab);
    assert_eq!(ab, ba);
    assert!(total_area(&ab) < total_area(&carve_baked_navmesh_3d(&base, &[a])));

    let single = grid_baked(1, 1, 2.0, |_, _| 0.0);
    let cover = box_obs(99, [1.0, 0.5, 1.0], [5.0, 1.0, 5.0], 0.0);
    let empty = carve_baked_navmesh_3d(&single, &[cover]);
    assert!(empty.polygons.is_empty());
    assert_eq!(empty.island_count, 0);
}

#[test]
fn throttle_waits_for_threshold_or_still_time() {
    let base = grid_baked(4, 4, 2.0, |_, _| 0.0);
    let settings = NavCarveSettings3D { move_threshold: 0.2, yaw_threshold_rad: 0.1, size_threshold: 0.1, still_time_secs: 0.3 };
    let mut carver = NavMeshCarver3D::with_settings(std::sync::Arc::new(base.clone()), settings);

    let start = box_obs(1, [4.0, 0.5, 4.0], [0.5, 0.5, 0.5], 0.0);
    assert!(carver.update(&[start], 0.0));
    let rev1 = carver.revision();

    // Small jitter below threshold does not trigger re-carving.
    let small_a = box_obs(1, [4.05, 0.5, 4.0], [0.5, 0.5, 0.5], 0.0);
    assert!(!carver.update(&[small_a], 0.1));
    assert_eq!(carver.revision(), rev1);

    // Staying still at `small_a` accumulates time and flushes at >= 0.3s.
    assert!(!carver.update(&[small_a], 0.2));
    assert!(carver.update(&[small_a], 0.15));
    let rev2 = carver.revision();
    assert_eq!(rev2, rev1 + 1);

    // Crossing move_threshold triggers immediate re-carve.
    let far = box_obs(1, [4.35, 0.5, 4.0], [0.5, 0.5, 0.5], 0.0);
    assert!(carver.update(&[far], 0.0));
    assert_eq!(carver.revision(), rev2 + 1);

    // Setting carve = false restores immediately.
    let disabled = NavCarveObstacle3D { carve: false, ..far };
    assert!(carver.update(&[disabled], 0.0));
    assert_eq!(carver.mesh().baked(), &base);
}

#[test]
fn non_carving_obstacle_is_ignored_and_neighbors_stay_consistent_on_split() {
    let base = grid_baked(2, 1, 4.0, |_, _| 0.0);
    let ghost = NavCarveObstacle3D { carve: false, ..box_obs(7, [2.0, 0.5, 2.0], [0.5, 0.5, 0.5], 0.0) };
    assert_eq!(carve_baked_navmesh_3d(&base, &[ghost]), base);

    // Carve right across the shared edge x = 4.0 so both neighbors split identically.
    let straddle = box_obs(8, [4.0, 0.5, 2.0], [0.5, 0.5, 0.5], 0.0);
    let carved = carve_baked_navmesh_3d(&base, &[straddle]);
    assert_valid_mesh(&carved);
    let mesh = NavMesh3D::from_baked(carved);
    let path = mesh.find_path(Vec3::new(1.0, 0.0, 2.0), Vec3::new(7.0, 0.0, 2.0), NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!(path.waypoints.len() > 2);
}
