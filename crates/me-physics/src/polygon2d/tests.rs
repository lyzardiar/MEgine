use super::*;
use crate::{ColliderShape2D, live_physics_transform_2d};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, World};

const U: [[f32; 2]; 8] = [[0., 0.], [4., 0.], [4., 4.], [3., 4.], [3., 1.], [1., 1.], [1., 4.], [0., 4.]];

#[test]
fn first_error_uses_category_priority_and_author_indices() {
    use PolygonError::*;
    let first_errors: &[(&[[f32; 2]], PolygonError, &str)] = &[
        (&[[f32::NAN, 0.]; 2], VertexCount { count: 2 }, "vertex_count"),
        (&[[0.; 2]; 65], VertexCount { count: 65 }, "vertex_count"),
        (&[[0., 0.], [0., 0.], [f32::NAN, 0.], [0., f32::INFINITY]], NonFiniteVertex { vertex: 2 }, "non_finite_vertex"),
        (&[[0., 0.], [2., 0.], [2., 2.], [0., 2.], [0., 0.]], ShortEdge { edge: 4 }, "short_edge"),
        (&[[0., 0.], [0., 0.], [2., 0.], [0., 0.], [0., 0.], [0., 2.]], ShortEdge { edge: 0 }, "short_edge"),
        (&[[0., 0.], [2., 0.], [0.00001, 0.], [2., 0.], [0., 2.]], DuplicateVertices { vertices: [0, 2] }, "duplicate_vertices"),
        (&[[0., 0.], [2., 2.], [0., 2.], [2., 0.]], IntersectingEdges { edges: [0, 2] }, "intersecting_edges"),
        (&[[0., 0.], [4., 0.], [4., 4.], [2., 0.], [0., 4.]], IntersectingEdges { edges: [0, 2] }, "intersecting_edges"),
        (&[[0., 0.], [2., 0.], [1., 0.], [1., 1.], [0., 1.]], IntersectingEdges { edges: [0, 1] }, "intersecting_edges"),
        (&[[0., 0.], [3., 0.], [3., 2.], [1., 0.], [2., 0.], [0., 2.]], IntersectingEdges { edges: [0, 2] }, "intersecting_edges"),
        (&[[0., 0.], [1., 0.], [0.5, 1e-9]], AreaTooSmall, "area_too_small"),
    ];
    for &(vertices, error, code) in first_errors {
        assert_eq!(validate_polygon(vertices), Err(error));
        assert_eq!(error.code(), code);
        assert!(!ColliderShape2D::Polygon { vertices: vertices.to_vec() }.is_valid());
    }
    assert_eq!(DecompositionFailed.code(), "decomposition_failed");
}

#[test]
fn point_limits_and_convex_collinear_author_edges() {
    let triangle = [[0., 0.], [MIN_COLLIDER_SIZE_2D, 0.], [0., 1.]];
    assert_eq!(validate_polygon(&triangle).unwrap().pieces()[0].vertex_indices, [0, 1, 2]);
    let large_triangle = [[1e6, 1e6], [1e6 + 1., 1e6], [1e6, 1e6 + 1.]];
    assert!(validate_polygon(&large_triangle).is_ok());
    let ring: Vec<_> = (0..64).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::TAU / 64.).to_array()).collect();
    assert_eq!(validate_polygon(&ring).unwrap().pieces()[0].vertex_indices.len(), 64);

    let outline = [[2., 0.], [1., 0.], [0., 0.], [0., 2.], [2., 2.]];
    let polygon = validate_polygon(&outline).unwrap();
    assert_eq!(polygon.vertices(), &[[0., 0.], [1., 0.], [2., 0.], [2., 2.], [0., 2.]]);
    assert_eq!(polygon.author_vertices(), &[2, 1, 0, 4, 3]);
    assert_eq!(polygon.author_edges(), &[1, 0, 4, 3, 2]);
    assert_eq!(polygon.pieces(), &[PolygonPiece {
        vertex_indices: vec![0, 2, 3, 4],
        edges: vec![PolygonEdge::Boundary(vec![1, 0]), PolygonEdge::Boundary(vec![4]), PolygonEdge::Boundary(vec![3]), PolygonEdge::Boundary(vec![2])],
    }]);
    let mut opposite = outline;
    opposite.reverse();
    assert_eq!(validate_polygon(&opposite).unwrap().vertices(), polygon.vertices());
    assert_eq!(outline[0], [2., 0.]);
}

fn area_and_edges(polygon: &ValidatedPolygon, expected_area: f64) {
    let points: Vec<_> = polygon.vertices().iter().map(|v| v.map(f64::from)).collect();
    let area: f64 = polygon.pieces().iter().map(|piece| {
        let twice = area_twice(&points, &piece.vertex_indices);
        assert!(twice > 0.);
        twice * 0.5
    }).sum();
    assert_eq!(area, expected_area);
    let mut author_edges = Vec::new();
    let mut internal = BTreeMap::new();
    for piece in polygon.pieces() {
        for ((a, b), edge) in edges(&piece.vertex_indices).zip(&piece.edges) {
            match edge {
                PolygonEdge::Boundary(indices) => author_edges.extend_from_slice(indices),
                PolygonEdge::Internal => *internal.entry((a, b)).or_insert(0) += 1,
            }
        }
    }
    author_edges.sort_unstable();
    assert_eq!(author_edges, (0..points.len()).collect::<Vec<_>>());
    assert!(internal.iter().all(|(&(a, b), &count)| count == 1 && internal.get(&(b, a)) == Some(&1)));
}

#[test]
fn concave_ears_are_deterministic_and_keep_collinear_boundary_segments() {
    let polygon = validate_polygon(&U).unwrap();
    assert_eq!(polygon.pieces().len(), 6);
    assert_eq!(polygon.pieces()[0].vertex_indices, [1, 2, 3]);
    area_and_edges(&polygon, 10.);
    let mut reversed = U;
    reversed.reverse();
    reversed.rotate_left(3);
    let other = validate_polygon(&reversed).unwrap();
    assert_eq!(polygon.vertices(), other.vertices());
    assert!(polygon.pieces().iter().zip(other.pieces()).all(|(a, b)| a.vertex_indices == b.vertex_indices));
    for (i, &author) in other.author_edges().iter().enumerate() {
        assert_eq!(other.vertices()[i], reversed[(author + 1) % reversed.len()]);
        assert_eq!(other.vertices()[(i + 1) % reversed.len()], reversed[author]);
    }
    area_and_edges(&other, 10.);

    let mid = [[0., 0.], [2., 0.], [4., 0.], [4., 2.], [3., 2.], [3., 1.], [1., 1.], [1., 2.], [0., 2.]];
    let polygon = validate_polygon(&mid).unwrap();
    assert_eq!(polygon.pieces().len(), 7);
    area_and_edges(&polygon, 6.);
    assert!(polygon.pieces().iter().any(|piece| edges(&piece.vertex_indices).zip(&piece.edges)
        .any(|((a, b), edge)| matches!(edge, PolygonEdge::Internal) && [a, b].contains(&1))));
}

fn near(actual: Vec2, expected: Vec2) {
    assert!((actual - expected).length() < 1e-5, "{actual:?} != {expected:?}");
}

#[test]
fn direct_and_inherited_reflections_map_both_author_windings() {
    let mirror = LocalTransform { translation: [10., 0., 0.], scale: [-1., 1., 1.], ..LocalTransform::IDENTITY };
    let mut world = World::new();
    let parent = world.spawn(mirror).id();
    let inherited = world.spawn((LocalTransform::IDENTITY, ParentEntity(parent))).id();
    let direct = world.spawn(mirror).id();
    let mut reversed = U;
    reversed.reverse();
    for entity in [direct, inherited] {
        let (world_matrix, _) = live_physics_transform_2d(&world, entity);
        let map = PolygonMapping::from_world(world_matrix, [0., 0.]).unwrap();
        assert_eq!(map.signed_scale(), Vec2::new(1., -1.));
        near(Vec2::from_angle(map.angle()), -Vec2::X);
        for outline in [U, reversed] {
            let input = validate_polygon(&outline).unwrap();
            let solve = map.solver_polygon(&input).unwrap();
            area_and_edges(&solve, 10.);
            for (i, &vertex) in solve.vertices().iter().enumerate() {
                let author = outline[solve.author_vertices()[i]];
                assert_eq!(vertex, [author[0], -author[1]]);
                let point = map.author_to_world(author).unwrap();
                near(point, Vec2::new(10. - author[0], author[1]));
                near(Vec2::from_array(map.world_to_author(point).unwrap()), Vec2::from_array(author));
            }
        }
    }
    let world = Mat4::from_scale_rotation_translation(Vec3::new(-2., 1.5, 1.), Quat::IDENTITY, Vec3::new(10., 0., 0.));
    let map = PolygonMapping::from_world(world, [1., 0.5]).unwrap();
    assert_eq!(map.scaled_offset(), Vec2::new(2., -0.75));
    near(map.author_to_world([1.5, 1.]).unwrap(), Vec2::new(5., 2.25));
    near(Vec2::from_array(map.world_to_author(Vec2::new(5., 2.25)).unwrap()), Vec2::new(1.5, 1.));
    area_and_edges(&map.solver_polygon(&validate_polygon(&U).unwrap()).unwrap(), 30.);

    let rotated = Mat4::from_rotation_z(0.73) * world;
    let map = PolygonMapping::from_world(rotated, [1., 0.5]).unwrap();
    let point = map.author_to_world([1.5, 1.]).unwrap();
    near(point, rotated.transform_point3(Vec3::new(2.5, 1.5, 0.)).truncate());
    near(Vec2::from_array(map.world_to_author(point).unwrap()), Vec2::new(1.5, 1.));
}

#[test]
fn degenerate_and_sheared_transforms_and_solver_rounding() {
    assert!(PolygonMapping::from_world(Mat4::from_scale(Vec3::new(0., 1., 1.)), [0.; 2]).is_none());
    assert!(PolygonMapping::from_world(Mat4::from_scale(Vec3::new(1e-5, 1., 1.)), [0.; 2]).is_none());
    assert!(PolygonMapping::from_world(Mat4::IDENTITY, [0., f32::NAN]).is_none());
    let mut world = Mat4::IDENTITY;
    world.w_axis.z = f32::INFINITY;
    assert!(PolygonMapping::from_world(world, [0.; 2]).is_none());
    world = Mat4::IDENTITY;
    world.y_axis.x = 1.;
    world.y_axis.y = 5e-5;
    assert!(PolygonMapping::from_world(world, [0.; 2]).is_none());
    world.y_axis.y = 1.;
    let map = PolygonMapping::from_world(world, [0.; 2]).unwrap();
    near(map.author_to_world([0., 1.]).unwrap(), Vec2::new(0., 2f32.sqrt()));
    near(Vec2::from_array(map.world_to_author(Vec2::new(0., 2f32.sqrt())).unwrap()), Vec2::Y);
    assert!(map.author_to_world([f32::NAN, 0.]).is_none());
    assert!(map.world_to_author(Vec2::splat(f32::INFINITY)).is_none());

    // These adjacent f32 coordinates become identical after scaling by 0.7.
    let a = f32::from_bits(1069547522);
    let b = f32::from_bits(a.to_bits() + 1);
    let polygon = validate_polygon(&[[a, 0.], [b, 1.], [a, 2.]]).unwrap();
    let map = PolygonMapping::from_world(Mat4::from_scale(Vec3::new(0.7, 1., 1.)), [0.; 2]).unwrap();
    assert!(map.solver_polygon(&polygon).is_err());
}

#[test]
fn multi_polygon_validation_decomposition_and_shape_helpers() {
    let left = vec![[0., 0.], [2., 0.], [2., 2.], [0., 2.]];
    let right = vec![[5., 0.], [7., 0.], [7., 2.], [5., 2.]];
    let concave = U.to_vec();

    // Path count bounds.
    assert_eq!(validate_multi_polygon(&[]), Err(PolygonError::PathCount { count: 0 }));
    assert_eq!(PolygonError::PathCount { count: 0 }.code(), "path_count");
    let too_many: Vec<_> = (0..=MAX_MULTIPOLYGON_PATHS).map(|_| left.clone()).collect();
    assert_eq!(validate_multi_polygon(&too_many), Err(PolygonError::PathCount { count: MAX_MULTIPOLYGON_PATHS + 1 }));
    assert!(validate_multi_polygon(&too_many[..MAX_MULTIPOLYGON_PATHS]).is_ok());
    assert!(!ColliderShape2D::MultiPolygon { paths: Vec::new() }.is_valid());

    // Invalid member path fails validation.
    let bad = vec![left.clone(), vec![[0., 0.], [1., 0.]]];
    assert_eq!(validate_multi_polygon(&bad), Err(PolygonError::VertexCount { count: 2 }));

    // Decomposition combines pieces across disjoint paths with offset vertex indices.
    let paths = vec![left.clone(), right.clone(), concave];
    assert!(validate_multi_polygon(&paths).is_ok());
    let pieces = decompose_multi_polygon(&paths).unwrap();
    assert_eq!(pieces.len(), 1 + 1 + 6);
    assert_eq!(pieces[0].vertex_indices, [0, 1, 2, 3]);
    assert_eq!(pieces[1].vertex_indices, [4, 5, 6, 7]);
    assert!(pieces[2..].iter().all(|piece| piece.vertex_indices.iter().all(|&i| (8..16).contains(&i))));

    // from_polygon_paths collapse behavior and query helpers.
    let empty = ColliderShape2D::from_polygon_paths(Vec::new());
    assert_eq!(empty, ColliderShape2D::Polygon { vertices: Vec::new() });
    assert!(empty.is_polygon_like());

    let single = ColliderShape2D::from_polygon_paths(vec![left.clone()]);
    assert_eq!(single, ColliderShape2D::Polygon { vertices: left.clone() });
    assert!(single.is_polygon_like());
    assert_eq!(single.polygon_paths(), Some(vec![left.as_slice()]));

    let multi = ColliderShape2D::from_polygon_paths(vec![left.clone(), right.clone()]);
    assert_eq!(multi, ColliderShape2D::MultiPolygon { paths: vec![left.clone(), right.clone()] });
    assert!(multi.is_polygon_like());
    assert_eq!(multi.polygon_paths(), Some(vec![left.as_slice(), right.as_slice()]));
    assert!(multi.is_valid());
    assert!(multi.same_size(&multi.clone()));
    assert!(!multi.same_size(&single));

    let ball = ColliderShape2D::Ball { radius: 1.0 };
    assert!(!ball.is_polygon_like());
    assert_eq!(ball.polygon_paths(), None);
}
