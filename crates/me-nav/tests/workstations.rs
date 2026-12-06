use me_base::Vec3;
use me_nav::{
    AgentState, BakedNavMesh3D, NavAgentMotionSettings3D, NavAgentStep3D, NavBakeSettings3D, NavMesh3D,
    NavMeshArchiveV1, NavPathResult3D, NavPathStatus3D, NavQueryOptions3D, NavTriangle3D, bake_navmesh_3d,
    decode_navmesh, encode_navmesh, step_nav_agent_3d,
};

#[path = "support/workstations_geometry.rs"]
mod workstations_geometry;
use workstations_geometry::geometry;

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
        ([-4.0, 0.0, 0.0], [16.0, 0.0, 0.0], true),
    ] {
        let a = query(&fresh, start, goal, partial);
        let b = query(&loaded, start, goal, partial);
        assert_eq!((a.status, a.start_poly, a.end_poly, bits(&a)), (b.status, b.start_poly, b.end_poly, bits(&b)));
    }
    let path = query(&fresh, [-4.0, 0.0, 0.0], [4.0, 0.0, 0.0], false);
    println!("N1 fresh {path:?}, length {:.6} m", length(&path));
    assert_eq!(path.status, NavPathStatus3D::Complete);
    assert!((4..=6).contains(&path.waypoints.len()), "{path:?}");
    assert!((11.10..=11.60).contains(&length(&path)), "{path:?}");
    assert!(path.waypoints.iter().any(|p| p.z.abs() >= 3.50));
    let strict = query(&fresh, [-4.0, 0.0, 0.0], [16.0, 0.0, 0.0], false);
    assert_eq!(strict.status, NavPathStatus3D::Unreachable);
    assert!(strict.waypoints.is_empty() && strict.end_poly.is_none());
    let strict_start = Vec3::X * -4.0;
    let (frame, step) = follow(&fresh, &strict, strict_start);
    println!("N4-A fresh {:?}, F360 {:?} {:?} velocity {:?}", strict.status, step.state, step.position, step.velocity);
    assert_eq!((frame, step.state, step.position, step.velocity), (None, AgentState::Stopped, strict_start, Vec3::ZERO));
    let partial = query(&fresh, [4.0, 0.0, 0.0], [16.0, 0.0, 0.0], true);
    assert_eq!(partial.status, NavPathStatus3D::Partial);
    assert_eq!(partial.waypoints.len(), 2);
    assert!(partial.waypoints[1].distance(Vec3::new(9.4, 0.0, 0.0)) < 1e-5, "{partial:?}");
    let (frame, step) = follow(&fresh, &partial, Vec3::X * 4.0);
    println!("N4-B1 fresh {partial:?}, length {:.6} m, first Arrived {frame:?}, F360 {:?} {:?} velocity {:?}", length(&partial), step.state, step.position, step.velocity);
    assert!(matches!(frame, Some(95 | 96)), "{frame:?}");
    assert_eq!((step.state, step.velocity), (AgentState::Arrived, Vec3::ZERO));
    assert!(step.position.distance(Vec3::X * 9.3) <= 1e-5);
    assert_eq!(islands.len(), 3, "{islands:?}");
    assert_n4_b2_north_detour_and_fixed_step_stop(&fresh, &loaded);
}

fn follow(mesh: &NavMesh3D, path: &NavPathResult3D, start: Vec3) -> (Option<u32>, NavAgentStep3D) {
    let state = if path.waypoints.len() >= 2 { AgentState::Moving } else { AgentState::Stopped };
    let mut step = NavAgentStep3D { state, position: start, current_poly: path.start_poly, ..Default::default() };
    let settings = NavAgentMotionSettings3D { speed: 4.0, ..Default::default() };
    let mut arrived = None;
    for frame in 1..=360 {
        let next = step_nav_agent_3d(settings, step, &path.waypoints, 1.0 / 60.0, |foot, poly| mesh.sample_surface_height(foot, poly));
        if arrived.is_some() { assert_eq!(step, next); }
        if next.state == AgentState::Arrived { arrived.get_or_insert(frame); }
        step = next;
    }
    (arrived, step)
}

fn assert_n4_b2_north_detour_and_fixed_step_stop(fresh: &NavMesh3D, loaded: &NavMesh3D) {
    let asset = include_bytes!("../../../assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin");
    let fixture = NavMesh3D::from_archive(decode_navmesh(asset).unwrap());
    let start = Vec3::new(-4.0, 0.0, 0.0);
    // Static NavMesh 3D §4.2.3, including the 147 → 148 entry at X=7.2.
    let expected = [start, Vec3::new(-1.2, 0.0, -3.2), Vec3::new(-0.8, 0.0, -3.6), Vec3::new(0.8, 0.0, -3.6), Vec3::X * 7.2, Vec3::X * 9.4];
    for (source, mesh) in [("fresh", fresh), ("reload", loaded), ("fixture", &fixture)] {
        let path = query(mesh, start.to_array(), [16.0, 0.0, 0.0], true);
        let (frame, step) = follow(mesh, &path, start);
        let arc = length(&path);
        println!("N4-B2 {source}: {path:?}, length {arc:.6} m, first Arrived {frame:?}, F360 {:?} {:?} velocity {:?}", step.state, step.position, step.velocity);
        assert_eq!(path.status, NavPathStatus3D::Partial);
        assert_eq!(path.waypoints.len(), expected.len(), "{source}: {path:?}");
        for (actual, expected) in path.waypoints.iter().zip(expected) {
            assert!(actual.distance(expected) <= 1e-5, "{source}: expected {expected:?}, got {actual:?}");
        }
        assert!((arc - 15.960768).abs() <= 0.0001, "{source}: expected 15.960768 m ± 0.0001 m, got {arc:.6} m");
        assert_eq!(frame, Some(254), "{source}");
        assert_eq!((step.state, step.velocity), (AgentState::Arrived, Vec3::ZERO));
        assert!(step.position.distance(Vec3::X * 9.3) <= 1e-5);
    }
}

#[test]
fn n2_routes_through_wide_door_until_plugged() {
    let start = [-15.0, 0.0, -4.0];
    let goal = [-21.0, 0.0, -4.0];
    let open = NavMesh3D::from_baked(bake(&geometry(false)));
    let path = query(&open, start, goal, false);
    assert_eq!(path.status, NavPathStatus3D::Complete);
    let expected = [start, [-17.0, 0.0, 3.4], [-17.4, 0.0, 3.8], [-18.6, 0.0, 3.8], [-19.0, 0.0, 3.4], goal];
    assert_eq!(path.waypoints.len(), expected.len(), "{path:?}");
    assert!(path.waypoints.iter().zip(expected).all(|(a, b)| a.abs_diff_eq(Vec3::from_array(b), 1e-4)), "{path:?}");
    assert!((length(&path) - 17.662385).abs() < 0.001, "{path:?}");
    let north = open.find_path(Vec3::new(-18.0, 0.0, -4.0), Vec3::from_array(goal), NavQueryOptions3D {
        query_extents: [0.03, 0.05, 0.03], ..Default::default()
    });
    assert_eq!(north.status, NavPathStatus3D::InvalidStart);
    let plugged = bake(&geometry(true));
    assert_eq!(plugged.island_count, 4, "{:?}", islands(&plugged));
    let sealed = query(&NavMesh3D::from_baked(plugged), start, goal, false);
    assert_eq!(sealed.status, NavPathStatus3D::Unreachable);
    assert!(sealed.waypoints.is_empty());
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
    let ramp_bounds = [(0, -36.4, -32.0), (2, -1.347, 0.301)];
    assert!(!mesh.polygons().iter().any(|p| {
        p.aabb_max[1] > 0.001 && p.aabb_min[1] < 1.999 && ramp_bounds.iter().all(|&(axis, min, max)| p.aabb_min[axis] < max && p.aabb_max[axis] > min)
    }), "steep ramp footprint contains elevated walkable polygons");
    assert!(!steep.waypoints.windows(2).any(|p| {
        let mut enter = 0.0_f32;
        let mut exit = 1.0_f32;
        for (axis, min, max) in ramp_bounds {
            let delta = p[1][axis] - p[0][axis];
            if delta == 0.0 {
                if !(min..=max).contains(&p[0][axis]) { return false; }
                continue;
            }
            let t0 = (min - p[0][axis]) / delta;
            let t1 = (max - p[0][axis]) / delta;
            enter = enter.max(t0.min(t1));
            exit = exit.min(t0.max(t1));
        }
        enter <= exit
    }), "route intersects steep ramp footprint: {steep:?}");
    assert!(steep.waypoints.windows(2).any(|p| {
        p[0].x < -40.0 && p[1].x >= -40.0 && {
            let crossing = p[0].lerp(p[1], (-40.0 - p[0].x) / (p[1].x - p[0].x));
            crossing.y == 2.0 && (-5.0..=-1.0).contains(&crossing.z)
        }
    }), "route misses the lintel top: {steep:?}");
}

#[test]
fn n3_low_beam_blocks_ground() {
    let mesh = NavMesh3D::from_baked(bake(&geometry(false)));
    let under = mesh.find_path(Vec3::new(-40.0, 0.0, 4.0), Vec3::new(-40.0, 0.0, -3.0),
        NavQueryOptions3D { query_extents: [0.4, 0.5, 0.4], allow_partial: false });
    assert_eq!(under.status, NavPathStatus3D::InvalidTarget);
    assert_eq!(query(&mesh, [-40.0, 0.0, 4.0], [-40.0, 0.0, -7.5], false).status, NavPathStatus3D::Unreachable);
}
