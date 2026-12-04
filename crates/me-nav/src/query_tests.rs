use std::collections::BTreeMap;

use super::*;
use crate::NavBakeSettings3D;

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
    let path = mesh.find_path(start, end, NavQueryOptions3D::default());
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert_eq!(path.waypoints, vec![start, Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 1.0), end]);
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
