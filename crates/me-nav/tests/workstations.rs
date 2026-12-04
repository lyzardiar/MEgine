use me_base::{Quat, Vec3};
use me_nav::{
    BakedNavMesh3D, NavBakeSettings3D, NavMesh3D, NavMeshArchiveV1, NavPathResult3D, NavPathStatus3D,
    NavQueryOptions3D, NavTriangle3D, bake_navmesh_3d, decode_navmesh, encode_navmesh,
};

fn quad(out: &mut Vec<NavTriangle3D>, [a, b, c, d]: [[f32; 3]; 4]) {
    out.extend([[a, b, c], [a, c, d]]);
}

fn floor(out: &mut Vec<NavTriangle3D>, x: [f32; 2], z: [f32; 2]) {
    quad(out, [[x[0], 0.0, z[0]], [x[0], 0.0, z[1]], [x[1], 0.0, z[1]], [x[1], 0.0, z[0]]]);
}

fn prism(out: &mut Vec<NavTriangle3D>, points: [[f32; 3]; 8]) {
    for face in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2]] {
        quad(out, face.map(|i| points[i]));
    }
}

fn corners(min: [f32; 3], max: [f32; 3]) -> [[f32; 3]; 8] {
    let [x, y, z] = min;
    let [u, v, w] = max;
    [[x, y, z], [x, y, w], [u, y, w], [u, y, z], [x, v, z], [x, v, w], [u, v, w], [u, v, z]]
}

fn cube(out: &mut Vec<NavTriangle3D>, min: [f32; 3], max: [f32; 3]) {
    prism(out, corners(min, max));
}

fn ramp(out: &mut Vec<NavTriangle3D>, center: [f32; 3], degrees: f32, depth: f32) {
    let q = Quat::from_rotation_x(degrees.to_radians());
    prism(out, corners([-2.2, -0.2, -depth / 2.0], [2.2, 0.2, depth / 2.0])
        .map(|p| (Vec3::from_array(center) + q * Vec3::from_array(p)).to_array()));
}

fn geometry(plug: bool) -> Vec<NavTriangle3D> {
    let mut out = Vec::new();
    for x in [[-50.0, -30.0], [-30.0, -10.0], [-10.0, 10.0]] {
        floor(&mut out, x, [-10.0, 10.0]);
    }
    floor(&mut out, [13.0, 19.0], [-3.0, 3.0]);
    cube(&mut out, [-1.0, -1.0, -1.0], [1.0, 0.0, 1.0]);
    cube(&mut out, [-0.5, 0.0, -3.0], [0.5, 2.5, 3.0]);
    for z in [[-10.0, -4.35], [-3.65, 3.10], [4.90, 10.0]] {
        cube(&mut out, [-18.4, 0.0, z[0]], [-17.6, 2.5, z[1]]);
    }
    if plug { cube(&mut out, [-18.4, 0.0, 3.10], [-17.6, 2.5, 4.90]); }
    cube(&mut out, [-50.0, -1.0, -5.0], [-41.2, 2.0, -1.0]);
    cube(&mut out, [-41.2, 1.2, -5.0], [-38.8, 2.0, -1.0]);
    cube(&mut out, [-38.8, -1.0, -5.0], [-30.0, 2.0, -1.0]);
    cube(&mut out, [-30.4, 0.0, -10.0], [-29.6, 2.5, -5.0]);
    ramp(&mut out, [-45.8, 0.7267949, 0.8052559], 30.0, 4.4);
    ramp(&mut out, [-34.2, 0.774167, -0.5232051], 60.0, 2.6);
    out
}

fn bake(triangles: &[NavTriangle3D]) -> BakedNavMesh3D {
    bake_navmesh_3d(triangles, NavBakeSettings3D::default()).unwrap()
}

fn query(mesh: &NavMesh3D, start: [f32; 3], goal: [f32; 3], allow_partial: bool) -> NavPathResult3D {
    mesh.find_path(Vec3::from_array(start), Vec3::from_array(goal), NavQueryOptions3D { allow_partial, ..Default::default() })
}

fn length(path: &NavPathResult3D) -> f32 {
    path.waypoints.windows(2).map(|p| p[0].distance(p[1])).sum()
}

fn bits(path: &NavPathResult3D) -> Vec<[u32; 3]> {
    path.waypoints.iter().map(|p| p.to_array().map(f32::to_bits)).collect()
}

fn islands(baked: &BakedNavMesh3D) -> Vec<([f32; 3], [f32; 3], f32)> {
    let mut islands = vec![([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0.0); baked.island_count as usize];
    for poly in &baked.polygons {
        let (min, max, area) = &mut islands[poly.island_id as usize];
        for axis in 0..3 {
            min[axis] = min[axis].min(poly.aabb_min[axis]);
            max[axis] = max[axis].max(poly.aabb_max[axis]);
        }
        *area += poly.area_m2;
    }
    islands
}

#[test]
fn n1_and_n4_paths_match_archive_reload_bit_for_bit() {
    let triangles = geometry(false);
    let baked = bake(&triangles);
    let islands = islands(&baked);
    let archive = NavMeshArchiveV1::from_baked(baked.clone(), [7; 32]);
    let bytes = encode_navmesh(&archive).unwrap();
    assert_eq!(bytes, encode_navmesh(&NavMeshArchiveV1::from_baked(bake(&triangles), [7; 32])).unwrap());
    let mut reverse = triangles;
    reverse.reverse();
    assert_eq!(bytes, encode_navmesh(&NavMeshArchiveV1::from_baked(bake(&reverse), [7; 32])).unwrap());
    let fresh = NavMesh3D::from_baked(baked);
    let loaded = NavMesh3D::from_archive(decode_navmesh(&bytes).unwrap());
    for (start, goal, partial) in [
        ([-4.0, 0.0, 0.0], [4.0, 0.0, 0.0], false),
        ([-15.0, 0.0, -4.0], [-21.0, 0.0, -4.0], false),
        ([-45.8, 0.0, 4.0], [-45.8, 2.0, -3.0], false),
        ([-4.0, 0.0, 0.0], [16.0, 0.0, 0.0], false),
        ([4.0, 0.0, 0.0], [16.0, 0.0, 0.0], true),
    ] {
        let a = query(&fresh, start, goal, partial);
        let b = query(&loaded, start, goal, partial);
        assert_eq!((a.status, a.start_poly, a.end_poly, bits(&a)), (b.status, b.start_poly, b.end_poly, bits(&b)));
    }
    let path = query(&fresh, [-4.0, 0.0, 0.0], [4.0, 0.0, 0.0], false);
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!((4..=6).contains(&path.waypoints.len()), "{path:?}");
    assert!((11.10..=11.60).contains(&length(&path)), "{path:?}");
    assert!(path.waypoints.iter().any(|p| p.z.abs() >= 3.50));
    let strict = query(&fresh, [-4.0, 0.0, 0.0], [16.0, 0.0, 0.0], false);
    assert_eq!(strict.status, NavPathStatus3D::Unreachable);
    assert!(strict.waypoints.is_empty() && strict.end_poly.is_none());
    let partial = query(&fresh, [4.0, 0.0, 0.0], [16.0, 0.0, 0.0], true);
    assert_eq!(partial.status, NavPathStatus3D::Partial);
    assert_eq!(partial.waypoints.len(), 2);
    assert!(partial.waypoints[1].distance(Vec3::new(9.4, 0.0, 0.0)) < 1e-5, "{partial:?}");
    assert_eq!(islands.len(), 3, "{islands:?}");
}

#[test]
fn n2_routes_through_wide_door_until_plugged() {
    let start = [-15.0, 0.0, -4.0];
    let goal = [-21.0, 0.0, -4.0];
    let open = NavMesh3D::from_baked(bake(&geometry(false)));
    let path = query(&open, start, goal, false);
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!((17.5..18.0).contains(&length(&path)), "{path:?}");
    assert!(path.waypoints.iter().any(|p| (3.79..=4.21).contains(&p.z)), "{path:?}");
    let plugged = bake(&geometry(true));
    assert_eq!(plugged.island_count, 4, "{:?}", islands(&plugged));
    assert_eq!(query(&NavMesh3D::from_baked(plugged), start, goal, false).status, NavPathStatus3D::Unreachable);
}

#[test]
fn n3_gentle_ramp_retains_surface_height() {
    let mesh = NavMesh3D::from_baked(bake(&geometry(false)));
    let path = query(&mesh, [-45.8, 0.0, 4.0], [-45.8, 2.0, -3.0], false);
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!(path.waypoints.iter().all(|p| (p.x + 45.8).abs() <= 1e-4), "{path:?}");
    let segment = path.waypoints.windows(2).find(|p| p[0].z >= 1.0 && p[1].z <= 1.0).unwrap();
    let y = segment[0].lerp(segment[1], (1.0 - segment[0].z) / (segment[1].z - segment[0].z)).y;
    assert!((0.85..=1.15).contains(&y), "{path:?}");
    assert!(path.waypoints.iter().any(|p| (2.59999..=2.80001).contains(&p.z) && (0.0..=0.10001).contains(&p.y)), "{path:?}");
    assert!(path.waypoints.iter().any(|p| (-1.00001..=-0.79999).contains(&p.z) && p.y == 2.0), "{path:?}");
    assert!(path.waypoints.windows(2).all(|p| p[0].y <= p[1].y), "{path:?}");
    let middle = path.waypoints.windows(2).find(|p| p[0].z >= 1.0 && p[1].z <= 1.0).unwrap();
    let t = (1.0 - middle[0].z) / (middle[1].z - middle[0].z);
    assert!((0.85..=1.15).contains(&middle[0].lerp(middle[1], t).y), "{path:?}");
}

#[test]
fn n3_steep_ramp_requires_the_western_detour() {
    let mesh = NavMesh3D::from_baked(bake(&geometry(false)));
    let steep = query(&mesh, [-34.2, 0.0, 4.0], [-34.2, 2.0, -3.0], false);
    assert_eq!(steep.status, NavPathStatus3D::Complete);
    assert!(steep.waypoints.iter().any(|p| p.x <= -44.2) && length(&steep) >= 24.5, "{steep:?}");
}

#[test]
fn n3_low_beam_blocks_ground() {
    let mesh = NavMesh3D::from_baked(bake(&geometry(false)));
    let under = mesh.find_path(Vec3::new(-40.0, 0.0, 4.0), Vec3::new(-40.0, 0.0, -3.0),
        NavQueryOptions3D { query_extents: [0.4, 0.5, 0.4], allow_partial: false });
    assert_eq!(under.status, NavPathStatus3D::InvalidTarget);
    assert_eq!(query(&mesh, [-40.0, 0.0, 4.0], [-40.0, 0.0, -7.5], false).status, NavPathStatus3D::Unreachable);
}
