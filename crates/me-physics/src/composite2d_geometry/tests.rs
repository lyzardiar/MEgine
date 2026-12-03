use super::*;
use crate::{Collider2D, effective_collider_2d};
use me_base::{Mat4, Vec3};
use me_ecs::{LocalTransform, WorldTransform};

fn source(shape: ColliderShape2D, center: [f32; 2]) -> EffectiveCollider2D {
    EffectiveCollider2D { shape, center: Vec2::from_array(center), angle: 0.0 }
}

fn rect(x: [f32; 2], y: [f32; 2]) -> EffectiveCollider2D {
    source(ColliderShape2D::Cuboid { half_extents: [(x[1] - x[0]) * 0.5, (y[1] - y[0]) * 0.5] }, [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5])
}

fn ray(geometry: &CompositeGeometry2D, origin: [f32; 2], direction: Vec2, distance: f32, normal: Vec2) {
    let (toi, actual) = geometry.cast_ray(Vec2::from_array(origin), direction, 10.0, false).unwrap();
    assert!((toi - distance).abs() <= 1e-4, "expected {distance}, found {toi}");
    assert!(actual.dot(normal) >= 0.99, "expected {normal}, found {actual}");
}

#[test]
fn shared_edge_and_full_overlap_resolve_to_one_solve_piece() {
    let a = rect([0.0, 2.0], [-1.0, 0.0]);
    let b = rect([2.0, 4.0], [-1.0, 0.0]);
    let union = CompositeGeometry2D::build(&[a.clone(), b, a]).unwrap();
    assert_eq!(union.area(), 4.0);
    assert_eq!(union.rings(), &[CompositeRing2D { vertices: vec![[0.0, -1.0], [4.0, -1.0], [4.0, 0.0], [0.0, 0.0]], is_hole: false, island: 0 }]);
    assert!(!union.needs_contact_filter());
    assert_eq!(union.contact_normal(0, Vec2::new(2.0, 0.0), Vec2::Y), Some(Vec2::Y));
    ray(&union, [2.0, -0.5], Vec2::X, 2.0, Vec2::X);
}

#[test]
fn concave_domain_exposes_only_the_final_edges_and_suppresses_piece_support() {
    let geometry = CompositeGeometry2D::build(&[rect([0.0, 4.0], [0.0, 1.0]), rect([0.0, 1.0], [1.0, 4.0]), rect([3.0, 4.0], [1.0, 4.0])]).unwrap();
    assert_eq!(geometry.area(), 10.0);
    assert_eq!(geometry.rings().len(), 1);
    assert!(!geometry.rings()[0].is_hole);
    assert!(geometry.cast_ray(Vec2::new(2.0, 5.0), -Vec2::Y, 3.9, true).is_none());
    ray(&geometry, [2.0, 5.0], -Vec2::Y, 4.0, Vec2::Y);
    ray(&geometry, [0.5, 5.0], -Vec2::Y, 1.0, Vec2::Y);
    assert!(geometry.pieces.len() > 1);
    let solve = geometry.shape().as_compound().unwrap();
    assert_eq!(solve.shapes().len(), geometry.pieces.len());
    for (i, (edges, (_, shape))) in geometry.pieces.iter().zip(solve.shapes()).enumerate() {
        let vertices = shape.as_convex_polygon().unwrap().points();
        for (edge, &vertex) in edges.iter().zip(vertices) {
            assert_eq!(edge.edge.start.as_vec2(), vertex);
            let point = ((edge.edge.start + edge.edge.end) * 0.5).as_vec2();
            let normal = edge.edge.normal.as_vec2();
            let corrected = geometry.contact_normal(i as u32, point, normal);
            assert_eq!(corrected, edge.boundary.map(|_| normal));
        }
    }
}

#[test]
fn hole_is_empty_and_its_normals_face_into_the_hole() {
    let geometry = CompositeGeometry2D::build(&[rect([0.0, 4.0], [0.0, 1.0]), rect([0.0, 4.0], [3.0, 4.0]),
        rect([0.0, 1.0], [1.0, 3.0]), rect([3.0, 4.0], [1.0, 3.0])]).unwrap();
    assert_eq!(geometry.area(), 12.0);
    assert_eq!(geometry.rings().iter().map(|r| (r.is_hole, r.island)).collect::<Vec<_>>(), [(false, 0), (true, 0)]);
    assert!(!geometry.contains_point(Vec2::splat(2.0)));
    assert!(geometry.contains_point(Vec2::new(1.0, 2.0)));
    ray(&geometry, [2.0, 2.0], Vec2::X, 1.0, -Vec2::X);
    ray(&geometry, [0.5, 2.0], Vec2::X, 0.5, Vec2::X);
    assert_eq!(geometry.cast_ray(Vec2::new(0.5, 2.0), Vec2::X, 5.0, true), Some((0.0, -Vec2::X)));
    assert!(geometry.pieces.iter().enumerate().any(|(i, _)| geometry.contact_normal(i as u32, Vec2::new(3.0, 2.0), -Vec2::X) == Some(-Vec2::X)));
}

#[test]
fn separated_and_point_touching_islands_keep_canonical_rings() {
    let a = rect([0.0, 1.0], [0.0, 1.0]);
    let separated = CompositeGeometry2D::build(&[a.clone(), rect([3.0, 4.0], [0.0, 1.0])]).unwrap();
    assert_eq!(separated.area(), 2.0);
    ray(&separated, [-1.0, 0.5], Vec2::X, 1.0, -Vec2::X);
    assert!(separated.cast_ray(Vec2::splat(2.0), -Vec2::Y, 5.0, false).is_none());

    let b = rect([1.0, 2.0], [1.0, 2.0]);
    let touch = CompositeGeometry2D::build(&[a.clone(), b.clone()]).unwrap();
    let reversed = CompositeGeometry2D::build(&[b, a]).unwrap();
    assert_eq!(touch.rings(), reversed.rings());
    assert_eq!(touch.area(), 2.0);
    assert_eq!(touch.rings().iter().map(|r| (r.vertices[0], r.island)).collect::<Vec<_>>(), [([0.0, 0.0], 0), ([1.0, 1.0], 1)]);
    assert!(touch.contains_point(Vec2::ONE));
    ray(&touch, [0.5, 0.5], Vec2::ONE.normalize(), (2.0f32).sqrt() * 1.5, Vec2::Y);
}

#[test]
fn a_topological_vertex_on_a_flat_face_keeps_the_face_normal() {
    let floor = rect([0.0, 2.0], [0.0, 1.0]);
    let tip = source(ColliderShape2D::Polygon { vertices: vec![[1.0, 1.0], [1.5, 2.0], [0.5, 2.0]] }, [0.0; 2]);
    let geometry = CompositeGeometry2D::build(&[floor, tip]).unwrap();
    assert_eq!(geometry.rings().len(), 2);
    assert!(geometry.rings()[0].vertices.contains(&[1.0, 1.0]));
    let flat: Vec<_> = geometry.pieces.iter().enumerate().filter(|(_, edges)| edges.iter().any(|edge| {
        edge.boundary.is_some() && edge.edge.normal == DVec2::Y && edge.edge.start.y == 1.0
    })).collect();
    assert_eq!(flat.len(), 2);
    for (piece, _) in flat {
        assert_eq!(geometry.contact_normal(piece as u32, Vec2::ONE, Vec2::new(0.05, 1.0)), Some(Vec2::Y));
        assert_eq!(geometry.contact_normal(piece as u32, Vec2::ONE, Vec2::X), None);
    }
}

#[test]
fn overlap_intersections_remain_rational_until_runtime_conversion() {
    let a = source(ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 3.0]] }, [0.0; 2]);
    let b = rect([1.0, 3.0], [1.0, 2.0]);
    let geometry = CompositeGeometry2D::build(&[a.clone(), b.clone()]).unwrap();
    assert!((geometry.area() - (5.0 - 1.0 / 12.0)).abs() < 1e-6);
    assert!(geometry.rings()[0].vertices.contains(&[4.0 / 3.0, 1.0]));
    assert_eq!(geometry.rings(), CompositeGeometry2D::build(&[b, a]).unwrap().rings());
}

#[test]
fn accepts_inherited_polygon_reflection_and_reverse_author_winding() {
    let mut vertices = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 0.0], [0.0, 0.0], [0.0, 2.0], [-1.0, 2.0]];
    let config = |vertices| Collider2D { shape: ColliderShape2D::Polygon { vertices }, offset: [0.25, 0.5], ..Default::default() };
    let base = effective_collider_2d(&config(vertices.clone()), &LocalTransform::IDENTITY, &WorldTransform::IDENTITY).unwrap();
    vertices.reverse();
    let reflected = WorldTransform { matrix: Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)).to_cols_array() };
    let mirror = effective_collider_2d(&config(vertices), &LocalTransform::IDENTITY, &reflected).unwrap();
    let normal = CompositeGeometry2D::build(&[base]).unwrap();
    let mirror = CompositeGeometry2D::build(&[mirror]).unwrap();
    assert_eq!(normal.area(), 4.0);
    assert_eq!(normal.area(), mirror.area());
    assert!(normal.contains_point(Vec2::new(-0.25, 2.0)));
    assert!(mirror.contains_point(Vec2::new(-0.25, -2.0)));
    assert!(!mirror.contains_point(Vec2::new(-0.25, 2.0)));
}

#[test]
fn arcs_use_the_minimal_admissible_segment_count_and_keep_axial_extents() {
    let [ball, x, y] = [source(ColliderShape2D::Ball { radius: 0.5 }, [0.0; 2]),
        source(ColliderShape2D::CapsuleX { half_height: 1.0, radius: 0.5 }, [4.0, 0.0]),
        source(ColliderShape2D::CapsuleY { half_height: 1.0, radius: 0.5 }, [8.0, 0.0])];
    let geometry = CompositeGeometry2D::build(&[ball, x, y]).unwrap();
    let n = curve_segments(0.5).unwrap();
    assert_eq!(n, 52);
    assert_eq!(geometry.rings().iter().map(|ring| ring.vertices.len()).collect::<Vec<_>>(), [n, n + 2, n + 2]);
    for (ring, (start, end)) in geometry.rings().iter().zip([(DVec2::ZERO, DVec2::ZERO), (DVec2::new(3.0, 0.0), DVec2::new(5.0, 0.0)),
        (DVec2::new(8.0, -1.0), DVec2::new(8.0, 1.0))]) {
        let axis = end - start;
        for (a, b) in pairs(&ring.vertices) {
            let point = (DVec2::from_array(a.map(f64::from)) + DVec2::from_array(b.map(f64::from))) * 0.5;
            let anchor = if axis == DVec2::ZERO { start } else { start + axis * ((point - start).dot(axis) / axis.length_squared()).clamp(0.0, 1.0) };
            assert!((0.5 - point.distance(anchor)).abs() <= 0.00101);
        }
    }
    ray(&geometry, [-2.0, 0.0], Vec2::X, 1.5, -Vec2::X);
    ray(&geometry, [4.0, 3.0], -Vec2::Y, 2.5, Vec2::Y);
    ray(&geometry, [8.0, 3.0], -Vec2::Y, 1.5, Vec2::Y);
}

#[test]
fn rejects_budget_overflow_and_precision_collapse_with_explicit_reasons() {
    assert_eq!(union::quantize([0.5e-5, -0.5e-5]), Some([0, 0]));
    assert_eq!(union::quantize([1.5e-5, -2.5e-5]), Some([2, -2]));
    let ball = |radius| source(ColliderShape2D::Ball { radius }, [0.0; 2]);
    assert!(matches!(CompositeGeometry2D::build(&vec![ball(0.5); 65]), Err(Error::SourceLimit { count: 65 })));
    assert!(matches!(CompositeGeometry2D::build(&vec![ball(10.0); 64]), Err(Error::EdgeLimit { .. })));
    assert!(matches!(CompositeGeometry2D::build(&[ball(50.0)]), Err(Error::CurveLimit { source: 0 })));
    let tiny = source(ColliderShape2D::Cuboid { half_extents: [1e-7, 1.0] }, [0.0; 2]);
    assert!(matches!(CompositeGeometry2D::build(&[tiny]), Err(Error::QuantizedSourceTopology { source: 0 })));
    let translated = source(ColliderShape2D::Cuboid { half_extents: [32_768.0, 1.0] }, [1e11, 0.0]);
    assert_eq!(CompositeGeometry2D::build(&[translated]).unwrap().area(), 131_072.0);
    let far = source(ColliderShape2D::Cuboid { half_extents: [0.25, 1.0] }, [16_777_216.0, 0.0]);
    assert!(matches!(CompositeGeometry2D::build(&[far]), Err(Error::RuntimeTopology)));
}
